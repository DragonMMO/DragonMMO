//! Fire that dragons breathe. Around the breath lies a block of cells, in which the card moves hot gas
//! and burns it: it flows around things, rises, whirls and cools. The drops of burning liquid come from
//! outside, and they decide where the fire goes. All of this costs nothing while nobody breathes.
//!
//! There is one block, for the nearest dragon that breathes. All others have the simpler fire of `jets.rs`.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat3, Mat4, Vec3, Vec4};
use world::island::Island;

use crate::frame::Frame;
use crate::gpu::{Gpu, HDR, Texture};
use crate::shader::{Bound, Builder, Compute, Draw, Look, Steps};

/// Fire of one dragon.
#[derive(Clone, Debug)]
pub struct Fire {
    /// Stays the same from frame to frame.
    pub id: u64,
    /// How large the dragon is next to an adult.
    pub size: f32,
    pub mouth: DVec3,
    /// Metres per second of the dragon.
    pub velocity: Vec3,
    /// Whether it breathes now. If not, old drops still burn.
    pub on: bool,
    pub drops: Vec<Drop>,
    /// What gas has to flow around, besides land and water.
    pub solids: Vec<Solid>,
}

/// A drop of burning liquid.
#[derive(Clone, Copy, Debug)]
pub struct Drop {
    pub at: DVec3,
    pub velocity: Vec3,
    /// From 0 in the mouth to 1 when it has burned up.
    pub age: f32,
}

/// A trunk or a part of a body: two balls, and all between them.
#[derive(Clone, Copy, Debug)]
pub struct Solid {
    pub ends: [DVec3; 2],
    pub radii: [f32; 2],
}

/// Metres of the block along the jet of an adult.
const LONG: f32 = 56.0;
/// Metres per second of the jet of an adult.
pub(crate) const SPEED: f32 = 46.0;
/// Seconds that a drop of an adult burns.
pub(crate) const BURNS: f32 = 1.5;
/// Seconds that it takes until the last smoke is gone.
const FADES: f32 = 3.0;
/// The block goes to another dragon in the middle of its breath if that one is so much nearer, but not within
/// these seconds.
const NEARER: f64 = 0.6;
const KEEPS: f32 = 1.0;
const MOST_DROPS: usize = 512;
const MOST_SOLIDS: usize = 24;
/// Side of the map of the ground in metres. It is larger than the block, so it lasts for a while.
const RELIEF: usize = 96;
/// How often the pressure is made better in each step.
const ROUNDS: u32 = 8;
const LAMPS: u32 = 16;
const NOISE: u32 = 64;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct About {
    to_world: Mat4,
    to_old: Mat4,
    turn_old: Mat4,
    turn: Mat4,
    cells: Vec3,
    cell: f32,
    eye: Vec3,
    scale: f32,
    mouth: Vec3,
    dt: f32,
    relief: [f32; 4],
    time: f32,
    late: f32,
    passed: f32,
    fresh: f32,
    solid_count: u32,
    still: f32,
    unused3: [f32; 2],
    ahead: Vec3,
    unused: f32,
    stream: [f32; 2],
    unused2: [f32; 2],
    solids: [[Vec4; 2]; MOST_SOLIDS],
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Fuel {
    at: Vec3,
    radius: f32,
    velocity: Vec3,
    fuel: f32,
    heat: f32,
    soot: f32,
    unused: [f32; 2],
}

/// Where the block is: its first corner, and its axes. The first axis runs along the jet.
#[derive(Clone, Copy, Debug)]
struct Block {
    corner: DVec3,
    turn: Mat3,
    scale: f32,
}

impl Block {
    fn to_world(self) -> Mat4 {
        Mat4::from_translation(self.corner.as_vec3()) * Mat4::from_mat3(self.turn * self.scale)
    }

    fn place(&self, p: DVec3) -> Vec3 {
        self.turn.transpose() * (p - self.corner).as_vec3() / self.scale
    }

    /// From this block into another one.
    fn to(&self, other: &Block) -> Mat4 {
        let back = other.turn.transpose();
        Mat4::from_translation(back * (self.corner - other.corner).as_vec3() / other.scale)
            * Mat4::from_mat3(back * self.turn * (self.scale / other.scale))
    }
}

pub(crate) struct Programs {
    noise: Compute,
    solid: Compute,
    curl: Compute,
    flow: Compute,
    split: Compute,
    press: Compute,
    push: Compute,
    gather: Compute,
    lamps: Compute,
    fill: Compute,
    march: Compute,
    /// Lays all flames over the picture.
    pub over: Draw,
}

impl Programs {
    pub fn new(build: &Builder, over: wgpu::BlendState) -> Self {
        let compute = |name| build.compute(name, "main");
        Self {
            noise: compute("fire_noise"),
            solid: compute("fire_solid"),
            curl: compute("fire_curl"),
            flow: compute("fire_move"),
            split: compute("fire_split"),
            press: compute("fire_press"),
            push: compute("fire_push"),
            gather: compute("fire_gather"),
            lamps: compute("fire_lamps"),
            fill: compute("fire_fill"),
            march: compute("fire_march"),
            over: build.draw("fire_over", Look { targets: &[HDR], blend: Some(over), ..Default::default() }),
        }
    }
}

/// The block and everything in it.
struct Cells {
    count: [u32; 3],
    velocity: [Texture; 2],
    moved: Texture,
    state: [Texture; 2],
    solid: Texture,
    whirls: Texture,
    split: Texture,
    pressure: Texture,
    coarse: Texture,
    filled: Texture,
}

impl Cells {
    /// So many cells along the jet, and fewer across.
    fn new(gpu: &Gpu, long: u32) -> Self {
        use wgpu::TextureFormat as F;
        let wide = (long * 2 / 5).next_multiple_of(4);
        let count = [long.next_multiple_of(4), wide, wide];
        let volume = |label, size, format| {
            gpu.texture_with(label, size, 1, wgpu::TextureDimension::D3, format, wgpu::TextureUsages::STORAGE_BINDING)
        };
        let quarter = count.map(|n| n / 4);
        Self {
            count,
            velocity: [0, 1].map(|_| volume("fire velocity", count, HDR)),
            moved: volume("fire velocity", count, HDR),
            state: [0, 1].map(|_| volume("fire", count, HDR)),
            solid: volume("fire solid", count, F::Rg16Float),
            whirls: volume("fire whirls", count, HDR),
            split: volume("fire split", count, F::Rg16Float),
            pressure: volume("fire pressure", count, F::R32Float),
            coarse: volume("fire light", quarter, HDR),
            filled: volume("fire light", quarter, HDR),
        }
    }

    fn cell(&self) -> f32 {
        LONG / self.count[0] as f32
    }
}

pub(crate) struct Fires {
    cells: Cells,
    pub noise: Texture,
    noisy: bool,
    about: wgpu::Buffer,
    drops: wgpu::Buffer,
    slices: wgpu::Buffer,
    /// See `lamps.wgsl`.
    pub lamps: wgpu::Buffer,
    relief: Texture,
    /// The first corner of the map of the ground, if it is there, and whether it is that of the cave.
    relief_at: Option<([i32; 2], bool)>,
    /// Whose fire it is.
    id: Option<u64>,
    /// Seconds since it got the block, and whether it had breathed for a while before.
    taken: f32,
    late: bool,
    block: Block,
    /// The middle of the jet as the block follows it: where it begins, its way, and how far it is moved back.
    begin: DVec3,
    ahead: Vec3,
    back: f32,
    /// 1 if the dragon stands, and less the faster it is.
    still: f32,
    /// Where the jet goes when it leaves the mouth, and from where to where it is, in metres from there.
    jet: Vec3,
    stream: [f32; 2],
    /// Which of the two sets of cells is the newer one.
    newer: usize,
    /// Seconds of the fire since the last step, and until it is out.
    waited: f32,
    rest: f32,
    time: f32,
    fresh: bool,
    /// Whether this frame has a step, and whether there is a fire at all.
    steps: bool,
    pub burns: bool,
    /// How many fires there were to draw in this frame.
    pub wanted: usize,
}

impl Fires {
    pub fn new(gpu: &Gpu, long: u32) -> Self {
        use wgpu::{BufferUsages as B, TextureUsages as U};
        let cells = Cells::new(gpu, long);
        Self {
            noise: gpu.texture_with(
                "fire noise",
                [NOISE; 3],
                1,
                wgpu::TextureDimension::D3,
                wgpu::TextureFormat::Rgba8Unorm,
                U::STORAGE_BINDING,
            ),
            noisy: false,
            about: gpu.buffer("fire", size_of::<About>() as u64, B::UNIFORM),
            drops: gpu.buffer("fire drops", (MOST_DROPS * size_of::<Fuel>()) as u64, B::STORAGE),
            slices: gpu.buffer("fire slices", 512 * 8, B::STORAGE),
            lamps: gpu.buffer("lamps", 2 * 16 * u64::from(2 + 2 * LAMPS), B::STORAGE),
            relief: gpu.texture("fire ground", [RELIEF as u32; 2], wgpu::TextureFormat::R32Float, U::COPY_DST),
            relief_at: None,
            id: None,
            taken: 0.0,
            late: false,
            block: Block { corner: DVec3::ZERO, turn: Mat3::IDENTITY, scale: 1.0 },
            begin: DVec3::ZERO,
            ahead: Vec3::X,
            back: 0.0,
            still: 1.0,
            jet: Vec3::X,
            stream: [0.0; 2],
            newer: 0,
            waited: 0.0,
            rest: 0.0,
            time: 0.0,
            fresh: true,
            steps: false,
            burns: false,
            wanted: 0,
            cells,
        }
    }

    pub fn resize(&mut self, gpu: &Gpu, long: u32) {
        if self.cells.count[0] != long.next_multiple_of(4) {
            self.cells = Cells::new(gpu, long);
            self.fresh = true;
        }
    }

    /// Takes the fires of this frame, which is some seconds after the last one.
    pub fn show(&mut self, gpu: &Gpu, frame: &Frame, island: &Island, seconds: f32) {
        self.steps = false;
        let alive = |fire: &&Fire| !fire.drops.is_empty();
        self.wanted = frame.fires.iter().filter(alive).count();
        let far = |fire: &&Fire| fire.mouth.distance_squared(frame.camera.eye);
        let own = frame.fires.iter().filter(alive).find(|fire| Some(fire.id) == self.id);
        let nearest = frame.fires.iter().filter(alive).min_by(|a, b| far(a).total_cmp(&far(b)));
        // A fire that is almost out makes room for a new one.
        let fire = match (own, nearest) {
            (Some(own), Some(new)) if self.taken > KEEPS && far(&new) < far(&own) * NEARER * NEARER => Some(new),
            (None, new) if self.rest <= FADES * 0.5 => new,
            _ => own,
        };
        self.taken += seconds;
        if let Some(fire) = fire {
            if self.id != Some(fire.id) || self.rest <= 0.0 {
                self.id = Some(fire.id);
                self.taken = 0.0;
                self.late = fire.drops[0].age > 0.2;
                self.fresh = true;
                self.waited = 0.0;
                self.block.scale = fire.size;
                self.begin = fire.mouth;
                self.back = 0.0;
                self.ahead = direction(fire).unwrap_or(self.ahead);
                (self.jet, self.stream) = (self.ahead, [0.0, if self.late { 100.0 } else { 0.0 }]);
            }
            self.rest = FADES;
        }
        let scale = self.block.scale;
        let passed = seconds / scale.sqrt();
        if fire.is_none() {
            self.rest -= passed;
        }
        let burnt = self.burns;
        self.burns = self.rest > 0.0;
        if !self.burns {
            self.id = None;
            if burnt {
                gpu.write(&self.lamps, &[Vec4::ZERO]);
            }
            return;
        }

        // The jet runs out of the mouth, and off when the breath ends.
        let on = fire.is_some_and(|fire| fire.on);
        if on && self.stream[0] > 0.0 {
            self.stream = [0.0; 2];
        }
        self.stream[usize::from(on)] = (self.stream[usize::from(on)] + SPEED * passed).min(100.0);
        if let Some(way) = fire.filter(|_| on).and_then(leaves) {
            self.jet = self.jet.lerp(way, 1.0 - (-25.0 * passed).exp()).normalize_or(way);
        }

        self.waited += passed;
        self.time = (self.time + passed) % 1000.0;
        let old = self.block;
        // Many small steps would only cost time. What is between them is drawn from the last one.
        self.steps = self.waited >= 0.01 || self.fresh;
        let dt = self.waited.clamp(1.0 / 240.0, 1.0 / 24.0);
        if self.steps {
            self.waited = 0.0;
            if let Some(fire) = fire {
                self.follow(fire, if self.fresh { 1.0 } else { 1.0 - (-6.0 * dt).exp() });
            }
            self.map(gpu, island, fire);
        }
        let block = self.block;
        let cell = self.cells.cell();
        let mut solids = [[Vec4::ZERO; 2]; MOST_SOLIDS];
        let mut solid_count = 0;
        if let Some(fire) = fire {
            for (to, solid) in solids.iter_mut().zip(&fire.solids) {
                *to = [0, 1].map(|i| solid.ends[i].as_vec3().extend(solid.radii[i]));
                solid_count += 1;
            }
        }
        if self.steps {
            self.feed(gpu, fire.map_or(&[], |fire| &fire.drops), dt);
        }
        let ([x, z], caved) = self.relief_at.unwrap_or_default();
        let about = About {
            to_world: block.to_world(),
            to_old: block.to(&old),
            turn_old: Mat4::from_mat3(block.turn.transpose() * old.turn),
            turn: Mat4::from_mat3(block.turn),
            cells: Vec3::from(self.cells.count.map(|n| n as f32)),
            cell,
            eye: block.place(frame.camera.eye),
            scale,
            mouth: block.place(fire.map_or(self.begin, |fire| fire.mouth)),
            dt,
            relief: [x as f32, z as f32, RELIEF as f32, f32::from(u8::from(caved))],
            time: self.time,
            late: self.waited,
            passed,
            fresh: f32::from(u8::from(self.fresh)),
            solid_count,
            still: self.still,
            unused3: [0.0; 2],
            ahead: block.turn.transpose() * self.jet,
            unused: 0.0,
            stream: self.stream,
            unused2: [0.0; 2],
            solids,
        };
        gpu.write(&self.about, &[about]);
        let middle = block.to_world().transform_point3(self.size() / 2.0);
        gpu.write(&self.lamps, &[middle.extend(260.0 * scale)]);
    }

    /// The dragon whose fire is in the block, and how much of it `jets.rs` still has to draw until the gas is there.
    pub fn owner(&self) -> Option<(u64, f32)> {
        let left = if self.late { 1.0 - smoothstep(0.1, 0.5, self.taken) } else { 0.0 };
        self.id.map(|id| (id, left))
    }

    /// Metres of the block, before it is scaled.
    fn size(&self) -> Vec3 {
        Vec3::from(self.cells.count.map(|n| n as f32)) * self.cells.cell()
    }

    /// Moves the block with the jet. `ease` is the share of the way that it goes at once.
    fn follow(&mut self, fire: &Fire, ease: f32) {
        let (scale, size) = (fire.size, self.size());
        self.block.scale = scale;
        if fire.on {
            // What burned a moment ago is where the mouth was then.
            self.begin = fire.mouth - (fire.velocity * 0.35 * scale.sqrt()).as_dvec3();
        }
        let wanted = direction(&Fire { mouth: self.begin, ..fire.clone() }).unwrap_or(self.ahead);
        self.ahead = self.ahead.lerp(wanted, ease).normalize_or(wanted);
        // If the jet ends early, there is more room behind the mouth.
        let reach = fire.drops.iter().map(|drop| (drop.at - self.begin).as_vec3().dot(self.ahead)).fold(0.0, f32::max) / scale;
        let still = (1.0 - fire.velocity.length() / (14.0 * scale.sqrt())).clamp(0.12, 1.0);
        self.still += (still - self.still) * ease;
        self.back += ((size.x - reach - 7.0).clamp(0.0, 40.0) * 0.25 - self.back) * ease;

        let up = [Vec3::Y, self.block.turn.y_axis, self.block.turn.z_axis];
        let up = up.into_iter().map(|up| up.reject_from(self.ahead)).find(|up| up.length() > 0.3).unwrap_or(Vec3::X);
        let before = self.block.turn.y_axis.reject_from(self.ahead).normalize_or(up);
        let up = before.lerp(up.normalize(), ease).reject_from(self.ahead).normalize_or(before);
        self.block.turn = Mat3::from_cols(self.ahead, up, self.ahead.cross(up));
        // It looks a little up, because fire rises.
        let corner = self.block.turn * Vec3::new(-3.5 - self.back, -size.y / 2.0, -size.z / 2.0) + Vec3::Y * 0.14 * size.y;
        self.block.corner = self.begin + (corner * scale).as_dvec3();
    }

    /// Heights of the ground, of rocks and of water below the block.
    fn map(&mut self, gpu: &Gpu, island: &Island, fire: Option<&Fire>) {
        let middle = self.block.corner + (self.block.turn * self.size() * 0.5 * self.block.scale).as_dvec3();
        let caved = fire.map_or(self.relief_at.is_some_and(|(_, caved)| caved), |fire| island.in_cave(fire.mouth));
        let half = RELIEF as f64 / 2.0;
        let fits = |&([x, z], old): &([i32; 2], bool)| {
            // The block can stand on a corner, so it reaches farther than half its length.
            let room = half - f64::from(0.54 * LONG * self.block.scale);
            let far = (middle.x - f64::from(x) - half).abs().max((middle.z - f64::from(z) - half).abs());
            old == caved && !caved && far < room.max(2.0)
        };
        if self.relief_at.as_ref().is_some_and(fits) {
            return;
        }
        let at = [middle.x, middle.z].map(|x| (x - half).round() as i32);
        let heights: Vec<f32> = if caved {
            // Its walls are left out. The land above it would be one big rock.
            vec![fire.map_or(-1e4, |fire| island.floor(fire.mouth)) as f32; RELIEF * RELIEF]
        } else {
            let height = |i: usize| {
                let (x, z) = (f64::from(at[0]) + (i % RELIEF) as f64, f64::from(at[1]) + (i / RELIEF) as f64);
                island.height(x, z).max(island.water(x, z).unwrap_or(f32::MIN))
            };
            (0..RELIEF * RELIEF).map(height).collect()
        };
        gpu.upload(&self.relief.texture, 0, 0, [RELIEF as u32; 2], bytemuck::cast_slice(&heights));
        self.relief_at = Some((at, caved));
    }

    /// Hands the drops to the card, sorted along the block.
    fn feed(&self, gpu: &Gpu, drops: &[Drop], dt: f32) {
        let (block, cell) = (&self.block, self.cells.cell());
        let slow = block.scale.sqrt();
        let mut all: Vec<Fuel> = (drops.iter())
            .map(|drop| {
                let age = drop.age * BURNS;
                // Metres from the mouth, if nothing was in the way.
                let far = 45.0 * age;
                Fuel {
                    at: block.place(drop.at),
                    radius: (0.30 + age * 1.55).max(cell * 1.1),
                    velocity: block.turn.transpose() * drop.velocity / slow,
                    fuel: (1.05 - drop.age).max(0.0).powf(0.6),
                    heat: 1.0 - 0.45 * smoothstep(4.0, 18.0, far),
                    soot: 1.1 * (1.0 - smoothstep(0.5, 9.0, far)),
                    unused: [0.0; 2],
                }
            })
            .collect();
        all.sort_by(|a, b| a.at.x.total_cmp(&b.at.x));
        all.truncate(MOST_DROPS);
        let slices: Vec<[u32; 2]> = (0..self.cells.count[0])
            .map(|x| {
                let x = (x as f32 + 0.5) * cell;
                let near = |drop: &Fuel| {
                    let way = drop.velocity.x * dt;
                    x > drop.at.x.min(drop.at.x - way) - drop.radius && x < drop.at.x.max(drop.at.x - way) + drop.radius
                };
                let ends = all.iter().position(near).zip(all.iter().rposition(near));
                ends.map_or([0, 0], |(first, last)| [first as u32, last as u32 + 1])
            })
            .collect();
        gpu.write(&self.drops, &all);
        gpu.write(&self.slices, &slices);
    }

    /// Lets the fire burn, if it is time for a step.
    pub fn burn(&mut self, steps: &mut Steps, programs: &Programs) {
        if !self.noisy {
            steps.run(&programs.noise, &[&self.noise], &[], [NOISE / 4; 3]);
            self.noisy = true;
        }
        if !self.steps {
            return;
        }
        let Self { cells, about, drops, slices, noise, lamps, relief, .. } = &*self;
        let old = self.newer;
        let new = 1 - old;
        let all = cells.count.map(|n| n / 4);
        let few = all.map(|n| n.div_ceil(4));
        let run = |steps: &mut Steps, program: &Compute, own: &[&dyn Bound], immediates: &[u8], groups: [u32; 3]| {
            let mut bound: Vec<&dyn Bound> = vec![about, drops, slices];
            bound.extend(own);
            steps.run(program, &bound, immediates, groups);
        };
        run(steps, &programs.solid, &[relief, &cells.solid], &[], all);
        run(steps, &programs.curl, &[&cells.velocity[old], &cells.whirls], &[], all);
        let bound: [&dyn Bound; 7] =
            [&cells.velocity[old], &cells.state[old], &cells.whirls, &cells.solid, noise, &cells.moved, &cells.state[new]];
        run(steps, &programs.flow, &bound, &[], all);
        let bound: [&dyn Bound; 5] = [&cells.moved, &cells.state[new], &cells.solid, &cells.split, &cells.pressure];
        run(steps, &programs.split, &bound, &[], all);
        let half = [all[0].div_ceil(2), all[1], all[2]];
        run(steps, &programs.press, &[&cells.split, &cells.pressure], bytemuck::bytes_of(&0u32), half);
        for i in 1..ROUNDS * 2 {
            steps.again(bytemuck::bytes_of(&(i % 2)), half);
        }
        run(steps, &programs.push, &[&cells.moved, &cells.split, &cells.pressure, &cells.velocity[new]], &[], all);
        run(steps, &programs.gather, &[&cells.state[new], &cells.coarse], &[], few);
        run(steps, &programs.lamps, &[&cells.coarse, lamps], &[], [LAMPS, 1, 1]);
        run(steps, &programs.fill, &[lamps, &cells.filled], &[], few);
        self.newer = new;
        self.fresh = false;
    }

    /// Draws the fire at half the size of the picture: its light, and how it moves.
    pub fn draw(&self, steps: &mut Steps, programs: &Programs, around: &[&dyn Bound; 6], to: &[Texture; 2]) {
        let cells = &self.cells;
        let mut bound: Vec<&dyn Bound> = vec![&self.about, &self.drops, &self.slices];
        let own: [&dyn Bound; 5] = [&cells.velocity[self.newer], &cells.state[self.newer], &cells.coarse, &cells.filled, &self.noise];
        bound.extend(own);
        bound.extend(around);
        bound.extend([&to[0] as &dyn Bound, &to[1]]);
        let [width, height] = to[0].size();
        steps.run(&programs.march, &bound, &[], [width.div_ceil(8), height.div_ceil(8), 1]);
    }
}

/// Where the first metres of the jet go.
fn leaves(fire: &Fire) -> Option<Vec3> {
    let ways = fire.drops.iter().map(|drop| (drop.at - fire.mouth).as_vec3() / fire.size);
    let near: Vec3 = ways.filter(|way| (3.0..10.0).contains(&way.length())).sum();
    near.try_normalize().or_else(|| (fire.drops.last()?.velocity - fire.velocity).try_normalize())
}

/// Where most of the fire is, from the mouth.
fn direction(fire: &Fire) -> Option<Vec3> {
    let weight: f32 = fire.drops.iter().map(|drop| drop.age).sum();
    let sum: Vec3 = fire.drops.iter().map(|drop| (drop.at - fire.mouth).as_vec3() * drop.age).sum();
    let way = sum / weight.max(1e-6);
    // Drops that have just begun say it with their speed.
    let first = fire.drops.first().map(|drop| drop.velocity - fire.velocity);
    if way.length() > 2.0 * fire.size { way.try_normalize() } else { first?.try_normalize() }
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_finds_the_same_place_in_another_one() {
        let turn = Mat3::from_rotation_y(0.4) * Mat3::from_rotation_z(-0.7);
        let old = Block { corner: DVec3::new(3000.0, 80.0, -2100.0), turn, scale: 0.6 };
        let new = Block { corner: old.corner + DVec3::new(0.5, -0.2, 1.0), turn: turn * Mat3::from_rotation_x(0.1), scale: 0.6 };
        let p = Vec3::new(20.0, 7.0, 3.0);
        let world = new.corner + (new.turn * p * new.scale).as_dvec3();
        assert!(new.to(&old).transform_point3(p).distance(old.place(world)) < 1e-3);
        assert!(new.place(world).distance(p) < 1e-3);
        assert!(new.to_world().transform_point3(p).distance(world.as_vec3()) < 1e-2);
    }

    #[test]
    fn numbers_for_the_card_fit_the_shader() {
        assert_eq!(size_of::<About>(), 384 + MOST_SOLIDS * 32);
        assert_eq!(size_of::<Fuel>(), 48);
    }
}
