//! What burned on the land and on trees, and the flames on what burns now.
//!
//! The card gets a mark for each square of land that caught fire, and all shaders work out from its age
//! whether it burns, glows or is black. Marks lie in pages of 32 by 32 m, and only those exist in which
//! something burned. So the work only grows with what catches fire and with the flames in the picture.

use std::collections::{BTreeMap, BTreeSet};

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec2, Vec3, Vec4};
use world::burns::{BEAT, BEATS, Burns, HOTTEST, Mark, PACE, PAGE, PAGES, Page, ROW, SQUARE, Square, Stamp, Tree};
use world::island::{HALF, Island};
use world::nature::{Nature, Sort};

use crate::frame::Frame;
use crate::gpu::{Gpu, HDR, Texture};
use crate::shader::{Bound, Builder, Compute, Draw, Look};

/// Pages in a row of the texture, and squares in a row of a page with those around it.
const SHELF: usize = 32;
const WITH_EDGE: usize = PAGE + 2;
/// The most trees that can have burned.
const MOST_TREES: usize = 16384;
/// Pages that can have flames at the same time, and how many are in a row of their map.
const MOST_PAGES: usize = 64;
const MAP_ROW: usize = 8;
/// Blocks of 4 m in a row of a page. Each one with flames is a box.
const BLOCKS: usize = 8;
const MOST_BOXES: usize = 2048;
const TREE: u32 = u32::MAX;
const SMOKE: u32 = u32::MAX - 1;
/// Sparks of each box, as in `sparks.wgsl`.
const SPARKS: u32 = 40;
/// Metres that flames can stand above what burns: on land, and on trees.
const TALL: f32 = 3.4;
const ABOVE: f32 = 4.0;
/// Seconds that a leaf has flames.
const LEAF: f32 = 2.8;
const LAMPS: usize = 16;
/// Metres of the squares whose flames are one lamp.
const CLUSTER: f64 = 10.0;
/// Seconds that something glows after its flames.
const GLOWS: f64 = 24.0;

/// A tree as `burnt_trees` in the shaders have it.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Burnt {
    at: Vec3,
    lit: f32,
    reach: f32,
    gone: f32,
    unused: [f32; 2],
}

/// See `flames.wgsl`.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Flames {
    low: Vec3,
    page: u32,
    high: Vec3,
    unused: f32,
    a: Vec4,
    b: Vec4,
    c: Vec4,
    d: Vec4,
}

/// 4 m of land.
#[derive(Clone, Copy, Debug, Default)]
struct Block {
    /// When its last flames go out, and the mean time in which those that count now were lit.
    until: f64,
    lit: f64,
    /// The share of it that burns, times its heat.
    much: f32,
    /// Its lowest and highest ground, once something burned.
    ground: Option<[f32; 2]>,
}

struct Slot {
    place: usize,
    changed: u64,
    blocks: Vec<Block>,
    /// When its last flames go out.
    until: f64,
}

pub(crate) struct Programs {
    map: Compute,
    flames: Draw,
    sparks: Draw,
}

impl Programs {
    pub fn new(build: &Builder, under: wgpu::BlendState) -> Self {
        let look = Look { targets: &[HDR, HDR], blend: Some(under), cull: Some(wgpu::Face::Back), ..Default::default() };
        let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, ..under.color };
        let bright = Look { targets: &[HDR], blend: Some(wgpu::BlendState { color: add, alpha: add }), strip: true, ..Default::default() };
        Self { map: build.compute("flame_map", "main"), flames: build.draw("flames", look), sparks: build.draw("sparks", bright) }
    }
}

pub(crate) struct Burning {
    /// The place of each page of the map in `marks`, counted from 1. 0 where nothing burned.
    pub pages: Texture,
    pub marks: Texture,
    /// The same for each tree and rock and its place in `trees`.
    pub tree_places: wgpu::Buffer,
    pub trees: wgpu::Buffer,
    /// Where the things of the island are in the list of the card.
    order: Vec<u32>,
    slots: BTreeMap<u16, Slot>,
    free: Vec<usize>,
    /// What is known about trees, and the place of each one.
    known: BTreeMap<u32, (usize, Tree)>,
    trees_changed: Option<Stamp>,
    page_list: wgpu::Buffer,
    page_count: u32,
    map: Texture,
    boxes: wgpu::Buffer,
    box_count: u32,
    /// How many pages with flames and how many boxes there were in this frame, also those without room.
    wanted: [usize; 2],
    /// How tall and wide trees of each kind are, and how pointed.
    kinds: Vec<Option<[f32; 3]>>,
}

impl Burning {
    /// `order` says where the things of the island are in the list of the card.
    pub fn new(gpu: &Gpu, nature: &Nature, order: Vec<u32>) -> Self {
        use wgpu::{BufferUsages as B, TextureFormat as F, TextureUsages as U};
        let side = (SHELF * WITH_EDGE) as u32;
        let kinds = nature.objects.iter().map(|kind| {
            let pointed = if kind.sort == Sort::Pine { 1.0 } else { 0.0 };
            Some([kind.height, kind.sort.crown()? * kind.height, pointed])
        });
        Self {
            pages: gpu.texture("burned pages", [PAGES as u32; 2], F::R16Uint, U::COPY_DST),
            marks: gpu.texture("burned squares", [side; 2], F::R16Uint, U::COPY_DST),
            tree_places: gpu.buffer("burned trees", order.len() as u64 * 4, B::STORAGE),
            trees: gpu.buffer("burned trees", (MOST_TREES * size_of::<Burnt>()) as u64, B::STORAGE),
            order,
            slots: BTreeMap::new(),
            free: (0..SHELF * SHELF).rev().collect(),
            known: BTreeMap::new(),
            trees_changed: None,
            page_list: gpu.buffer("flame pages", MOST_PAGES as u64 * 16, B::STORAGE),
            page_count: 0,
            map: gpu.texture("flame map", [(MAP_ROW * WITH_EDGE) as u32; 2], HDR, U::STORAGE_BINDING),
            boxes: gpu.buffer("flames", (MOST_BOXES * size_of::<Flames>()) as u64, B::STORAGE),
            box_count: 0,
            wanted: [0; 2],
            kinds: kinds.collect(),
        }
    }

    /// The time in beats as marks count them, or less than 0 if nothing ever burned.
    pub fn beat(&self, time: f64) -> f32 {
        if self.slots.is_empty() && self.known.is_empty() { -1.0 } else { beat(time) }
    }

    /// Whether this frame has flames.
    pub fn burns(&self) -> bool {
        self.box_count > 0
    }

    pub fn has_trees(&self) -> bool {
        !self.known.is_empty()
    }

    /// Pages of land with flames, and boxes of flames and smoke: how many there were, and how many are drawn.
    pub fn room(&self) -> [[usize; 2]; 2] {
        [[self.wanted[0], self.page_count as usize], [self.wanted[1], self.box_count as usize]]
    }

    /// Takes what burned until this frame. The lamps go behind those of the breath, see `lamps.wgsl`.
    pub fn show(&mut self, gpu: &Gpu, frame: &Frame, island: &Island, lamps: &wgpu::Buffer) {
        let nothing = Burns::default();
        let burns = frame.burns.unwrap_or(&nothing);
        self.keep_pages(gpu, burns, frame, island);
        self.keep_trees(gpu, burns, island);

        let (time, eye) = (frame.time, frame.camera.eye);
        let (mut lights, mut smoke) = (Lights::default(), Lights::default());
        let mut boxes: Vec<(f32, Flames)> = Vec::new();
        let mut pages: Vec<Vec4> = Vec::new();
        for (number, slot) in &self.slots {
            if slot.until + GLOWS < time {
                continue;
            }
            let corner = [usize::from(*number) % PAGES * PAGE, usize::from(*number) / PAGES * PAGE];
            let at = corner.map(|i| i as f32 * SQUARE - HALF);
            let base = slot.blocks.iter().find_map(|block| block.ground).map_or(0.0, |ground| ground[0]);
            if slot.until > time && pages.len() < MOST_PAGES {
                pages.push(Vec4::new(corner[0] as f32, corner[1] as f32, slot.place as f32, base));
            }
            for (i, block) in slot.blocks.iter().enumerate() {
                let Some([low, high]) = block.ground.filter(|_| block.until + GLOWS > time) else { continue };
                let wide = PAGE as f32 * SQUARE / BLOCKS as f32;
                let (x, z) = (at[0] + (i % BLOCKS) as f32 * wide, at[1] + (i / BLOCKS) as f32 * wide);
                let middle = Vec3::new(x + wide / 2.0, (low + high) / 2.0 + 0.9, z + wide / 2.0);
                let (age, lasts) = ((time - block.lit) as f32, (block.until - block.lit) as f32);
                let flames = (age / 0.7).clamp(0.0, 1.0) * (1.0 - smoothstep(0.35 * lasts, lasts, age));
                lights.add(middle, wide * wide * 0.8 * block.much * flames);
                // It smokes for a while after its flames.
                let smokes = smoothstep(0.4, 3.0, age) * (1.0 - smoothstep(lasts, lasts + 10.0, age));
                smoke.add(middle.with_y(high), wide * wide * block.much.max(0.35) * smokes);
                if block.until > time && slot.until > time && pages.len() <= MOST_PAGES {
                    let flames = Flames {
                        low: Vec3::new(x, low - 0.3, z),
                        page: pages.len() as u32 - 1,
                        high: Vec3::new(x + wide, high + TALL, z + wide),
                        a: Vec4::new(corner[0] as f32, corner[1] as f32, 0.0, base),
                        ..Zeroable::zeroed()
                    };
                    boxes.push((middle.distance(eye.as_vec3()), flames));
                }
            }
        }
        for (number, (_, tree)) in &self.known {
            let object = &island.objects[*number as usize];
            let Some(lit) = tree.lit else { continue };
            let age = (time - lit as f64 / 60.0) as f32;
            let ends = tree.reach / PACE + LEAF;
            let Some([height, radius, pointed]) = self.kinds[usize::from(object.kind)].filter(|_| age < ends + 8.0) else { continue };
            let [height, radius] = [height, radius].map(|x| x * object.scale);
            let foot = Vec3::from(object.position);
            let lean = Vec3::new(object.lean[0], 0.0, object.lean[1]);
            // Only the part that the fire has come to.
            let (at, gone) = (foot + tree.at, (age * PACE).clamp(0.0, tree.reach) + 1.5);
            let middle = foot + lean * height * 0.6 + Vec3::Y * height * 0.6;
            let wide = Vec3::new(radius, height * 0.45, radius) * 1.2 + lean.abs() * height * 0.5;
            let low = (middle - wide).max(at - Vec3::new(gone, gone / 1.5, gone));
            let high = (middle + wide).min(at + Vec3::new(gone, gone / 0.6, gone)) + Vec3::Y * ABOVE;
            let light = smoothstep(0.0, 1.5, age) * (1.0 - smoothstep(ends - LEAF, ends, age));
            lights.add(at.lerp(middle, 0.5), radius * height * 0.35 * light);
            let smokes = smoothstep(0.8, 3.5, age) * (1.0 - smoothstep(ends - 1.0, ends + 8.0, age));
            smoke.add(foot + lean * height + Vec3::Y * height * 0.75, radius * height * 0.6 * smokes);
            if age < ends && low.cmplt(high).all() {
                let flames = Flames {
                    low,
                    page: TREE,
                    high,
                    unused: 0.0,
                    a: foot.extend(height),
                    b: at.extend(age),
                    c: Vec4::new(tree.reach, tree.gone, radius, pointed),
                    d: Vec4::new(lean.x, lean.z, 0.0, 0.0),
                };
                boxes.push((middle.distance(eye.as_vec3()), flames));
            }
        }
        for (at, much, seen) in smoke.columns(&lights) {
            let near = at.distance(eye.as_vec3());
            boxes.push((near, column(at, much, seen, frame.weather.blowing())));
        }
        // The nearest ones first, and each one adds to what is still open behind them.
        boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.wanted = [self.slots.values().filter(|slot| slot.until > time).count(), boxes.len()];
        boxes.truncate(MOST_BOXES);
        self.box_count = boxes.len() as u32;
        self.page_count = pages.len() as u32;
        gpu.write(&self.page_list, &pages);
        gpu.write(&self.boxes, &boxes.iter().map(|one| one.1).collect::<Vec<_>>());
        gpu.write_at(lamps, 34 * 16, &lights.lamps(eye, time));
    }

    /// Hands the pages that changed to the card.
    fn keep_pages(&mut self, gpu: &Gpu, burns: &Burns, frame: &Frame, island: &Island) {
        let mut fresh = BTreeSet::new();
        let mut count = 0;
        for (number, page) in burns.pages() {
            count += 1;
            if self.slots.get(&number).is_none_or(|slot| slot.changed != page.changed.0) {
                // Each page also has the first squares of those around it.
                for (x, z) in (-1..=1).flat_map(|z| (-1..=1).map(move |x| (x, z))) {
                    let (x, z) = (i32::from(number) % PAGES as i32 + x, i32::from(number) / PAGES as i32 + z);
                    if (0..PAGES as i32).contains(&x) && (0..PAGES as i32).contains(&z) {
                        fresh.insert((z * PAGES as i32 + x) as u16);
                    }
                }
            }
        }
        if fresh.is_empty() && count == self.slots.len() {
            return;
        }
        // Another world has begun.
        let lost: Vec<u16> = self.slots.keys().copied().filter(|number| burns.page(*number).is_none()).collect();
        lost.into_iter().for_each(|number| self.drop_page(gpu, number));
        for number in fresh {
            let Some(page) = burns.page(number) else { continue };
            if !self.slots.contains_key(&number) {
                if self.free.is_empty() {
                    let far = |number: &u16| (middle(*number) - frame.camera.eye.with_y(0.0)).length();
                    let farthest = self.slots.keys().copied().max_by(|a, b| far(a).total_cmp(&far(b)));
                    farthest.into_iter().for_each(|number| self.drop_page(gpu, number));
                }
                let Some(place) = self.free.pop() else { continue };
                self.slots.insert(number, Slot { place, changed: 0, blocks: vec![Block::default(); BLOCKS * BLOCKS], until: 0.0 });
                self.point(gpu, number, place as u16 + 1);
            }
            let slot = self.slots.get_mut(&number).expect("it was just made");
            gpu.upload_part(
                &self.marks.texture,
                [slot.place % SHELF * WITH_EDGE, slot.place / SHELF * WITH_EDGE].map(|x| x as u32),
                [WITH_EDGE as u32; 2],
                bytemuck::cast_slice(&with_edge(burns, number, page)),
            );
            if slot.changed != page.changed.0 {
                slot.changed = page.changed.0;
                slot.look(number, page, frame.time, island);
            }
        }
    }

    fn drop_page(&mut self, gpu: &Gpu, number: u16) {
        if let Some(slot) = self.slots.remove(&number) {
            self.free.push(slot.place);
            self.point(gpu, number, 0);
        }
    }

    fn point(&self, gpu: &Gpu, number: u16, place: u16) {
        let at = [u32::from(number) % PAGES as u32, u32::from(number) / PAGES as u32];
        gpu.upload_part(&self.pages.texture, at, [1; 2], bytemuck::bytes_of(&place));
    }

    /// Hands the trees that changed to the card.
    fn keep_trees(&mut self, gpu: &Gpu, burns: &Burns, island: &Island) {
        let (trees, changed) = burns.trees();
        if changed.map(|stamp| stamp.0) == self.trees_changed.map(|stamp| stamp.0) {
            return;
        }
        self.trees_changed = changed;
        if self.known.keys().any(|number| !trees.contains_key(number)) {
            // Another world has begun.
            gpu.write(&self.tree_places, &vec![0u32; self.order.len()]);
            self.known.clear();
        }
        for (number, tree) in trees {
            let old = self.known.get(number);
            let place = old.map_or(self.known.len(), |old| old.0);
            if old.is_some_and(|old| old.1 == *tree) || place >= MOST_TREES {
                continue;
            }
            let burnt = Burnt {
                at: Vec3::from(island.objects[*number as usize].position) + tree.at,
                lit: tree.lit.map_or(-1.0, |tick| beat(tick as f64 / 60.0)),
                reach: tree.reach,
                gone: tree.gone,
                unused: [0.0; 2],
            };
            gpu.write_at(&self.trees, (place * size_of::<Burnt>()) as u64, &[burnt]);
            gpu.write_at(&self.tree_places, u64::from(self.order[*number as usize]) * 4, &[place as u32 + 1]);
            self.known.insert(*number, (place, tree.clone()));
        }
    }

    /// Works out how high the flames stand.
    pub fn burn(&self, encoder: &mut wgpu::CommandEncoder, programs: &Programs, run: &crate::fire::Run) {
        if self.page_count > 0 {
            let groups = WITH_EDGE.div_ceil(8) as u32;
            run(encoder, &programs.map, &[&self.page_list, &self.map], &[], [groups, groups, self.page_count]);
        }
    }

    /// The program that draws the flames, what it needs, and how many corners and boxes there are.
    pub fn flames<'a>(&'a self, programs: &'a Programs) -> (&'a Draw, [&'a dyn Bound; 2], [u32; 2]) {
        (&programs.flames, [&self.boxes, &self.map], [36, self.box_count])
    }

    /// The same for sparks.
    pub fn sparks<'a>(&'a self, programs: &'a Programs) -> (&'a Draw, [&'a dyn Bound; 2], [u32; 2]) {
        (&programs.sparks, [&self.boxes, &self.map], [4, self.box_count * SPARKS])
    }
}

impl Slot {
    /// Finds out where on a page flames are, and until when.
    fn look(&mut self, number: u16, page: &Page, time: f64, island: &Island) {
        let tick = (time * 60.0).round() as u64;
        self.until = 0.0;
        for (i, block) in self.blocks.iter_mut().enumerate() {
            let side = PAGE / BLOCKS;
            let corner = i / BLOCKS * side * PAGE + i % BLOCKS * side;
            let marks = (0..side).flat_map(|z| &page.marks[corner + z * PAGE..][..side]);
            let (mut until, mut sum, mut lit) = (0.0f64, 0.0f32, 0.0f64);
            for mark in marks {
                let Some(age) = mark.age(tick).filter(|age| *age < 30.0) else { continue };
                let (heat, born) = (f32::from(mark.heat()) / f32::from(HOTTEST), time - f64::from(age));
                let ends = born + f64::from(flame_seconds(heat));
                until = until.max(ends);
                if ends > time {
                    sum += heat;
                    lit += born * f64::from(heat);
                }
            }
            let ground = block.ground.or_else(|| (until > 0.0).then(|| ground(number, i, island)));
            let lit = if sum > 0.0 { lit / f64::from(sum) } else { block.lit };
            *block = Block { until, lit, much: sum / (side * side) as f32, ground };
            self.until = self.until.max(until);
        }
    }
}

/// The lowest and the highest ground of a block.
fn ground(number: u16, block: usize, island: &Island) -> [f32; 2] {
    let wide = f64::from(SQUARE) * (PAGE / BLOCKS) as f64;
    let corner = middle(number) - DVec3::new(1.0, 0.0, 1.0) * f64::from(SQUARE) * PAGE as f64 / 2.0;
    let (x, z) = (corner.x + (block % BLOCKS) as f64 * wide, corner.z + (block / BLOCKS) as f64 * wide);
    let points = (0..25).map(|i| island.height(x + f64::from(i % 5) * wide / 4.0, z + f64::from(i / 5) * wide / 4.0));
    points.fold([f32::MAX, f32::MIN], |[low, high], height| [low.min(height), high.max(height)])
}

/// The middle of a page.
fn middle(number: u16) -> DVec3 {
    let at = |i: usize| (i as f64 + 0.5) * PAGE as f64 * f64::from(SQUARE) - f64::from(HALF);
    DVec3::new(at(usize::from(number) % PAGES), 0.0, at(usize::from(number) / PAGES))
}

/// The squares of a page and one more on each side.
fn with_edge(burns: &Burns, number: u16, page: &Page) -> Vec<Mark> {
    let first = [usize::from(number) % PAGES * PAGE, usize::from(number) / PAGES * PAGE];
    let first = Square((first[1] * ROW + first[0]) as u32);
    let mut all = Vec::with_capacity(WITH_EDGE * WITH_EDGE);
    for z in -1..=PAGE as i32 {
        for x in -1..=PAGE as i32 {
            let inside = (0..PAGE as i32).contains(&x) && (0..PAGE as i32).contains(&z);
            all.push(match first.beside(x, z) {
                _ if inside => page.marks[z as usize * PAGE + x as usize],
                Some(square) => burns.mark(square),
                None => Mark::default(),
            });
        }
    }
    all
}

/// The flames of many squares and trees as a few lamps.
#[derive(Default)]
struct Lights {
    /// By squares of the map: the sum of places times light, and of the light.
    all: BTreeMap<[i32; 2], (Vec3, f32)>,
    low: Option<Vec3>,
    high: Vec3,
}

impl Lights {
    /// `size` is how many square metres the flames look like.
    fn add(&mut self, at: Vec3, size: f32) {
        self.high = self.low.map_or(at, |_| self.high.max(at));
        self.low = Some(self.low.map_or(at, |low| low.min(at)));
        let place = [at.x, at.z].map(|x| (f64::from(x) / CLUSTER).floor() as i32);
        let one = self.all.entry(place).or_default();
        one.0 += at * size;
        one.1 += size;
    }

    /// Columns of smoke: where they rise, how much, and the light of the flames below.
    fn columns<'a>(&'a self, flames: &'a Lights) -> impl Iterator<Item = (Vec3, f32, f32)> + 'a {
        let some = self.all.iter().filter(|(_, one)| one.1 > 0.5);
        some.map(|(place, (sum, much))| (sum / much, *much, flames.all.get(place).map_or(0.0, |one| one.1)))
    }

    /// The middle of all that glows and how far its light reaches, how many lamps there are, and those.
    fn lamps(self, eye: DVec3, time: f64) -> [Vec4; 2 + 2 * LAMPS] {
        let mut lamps = [Vec4::ZERO; 2 + 2 * LAMPS];
        let Some(low) = self.low else { return lamps };
        let mut all: Vec<(f32, Vec3, f32)> = (self.all.into_iter().filter(|(_, one)| one.1 > 0.05))
            .map(|(place, (sum, size))| {
                let at = sum / size;
                // Flames are never still.
                let own = f64::from(place[0] * 7 + place[1] * 13);
                let flicker = [5.3, 8.9, 13.7].map(|pace| ((time + own) * pace).sin() as f32).iter().sum::<f32>();
                (size / (at.distance_squared(eye.as_vec3()) + 400.0), at, size * (1.0 + 0.07 * flicker))
            })
            .collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        all.truncate(LAMPS);
        let middle = (low + self.high) / 2.0;
        lamps[0] = middle.extend(middle.distance(low) + 90.0);
        lamps[1].x = all.len() as f32;
        for (to, (_, at, size)) in lamps[2..].chunks_mut(2).zip(all) {
            to[0] = at.extend(0.0);
            to[1] = (Vec3::new(1.0, 0.36, 0.10) * size * BRIGHT).extend(0.0);
        }
        lamps
    }
}

/// `much` is how many square metres smoke.
fn column(at: Vec3, much: f32, flames: f32, wind: Vec2) -> Flames {
    let full = (much / 60.0).min(1.5);
    let height = 9.0 + 17.0 * full.min(1.0).sqrt();
    let foot = 1.8 + 2.6 * full.min(1.0).sqrt();
    // See `in_smoke` in the shader.
    let drift = wind * height / 3.2 * 0.6;
    let wide = Vec3::new(1.0, 0.0, 1.0) * (foot + height * 0.27) * 1.3;
    let top = at + Vec3::new(drift.x, height, drift.y);
    Flames {
        low: at.min(top) - wide,
        page: SMOKE,
        high: at.max(top) + wide,
        unused: 0.0,
        a: at.extend(height),
        // Smoke is dark over flames, and white where only embers are left.
        b: Vec4::new(full.sqrt(), foot, (flames / 40.0).min(1.0) * 0.5, 1.0 - smoothstep(0.05, 0.5, flames / much)),
        c: Vec4::ZERO,
        d: Vec4::ZERO,
    }
}

/// Light of a square metre of flames.
const BRIGHT: f32 = 1.6;

/// Seconds that a square has flames, as in `burnt.wgsl`.
fn flame_seconds(heat: f32) -> f32 {
    1.0 + 3.85 * heat
}

fn beat(time: f64) -> f32 {
    ((time * 60.0 / BEAT as f64) % BEATS as f64 + 1.0) as f32
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use world::burns::Lit;

    use super::*;

    #[test]
    fn a_page_knows_the_squares_around_it() {
        // Two squares next to each other, on two pages.
        let [here, there] = [-0.2, 0.2].map(|x| Square::at(x, 10.2).unwrap());
        let mut burns = Burns::default();
        burns.follow(&Lit { land: vec![(here, 3), (there, 6)], trees: Vec::new() }, 80);
        let pages: Vec<_> = burns.pages().collect();
        assert_eq!(pages.len(), 2);
        let [west, east] = [0, 1].map(|i| with_edge(&burns, pages[i].0, pages[i].1));
        let row = |all: &[Mark]| all.chunks(WITH_EDGE).find(|row| row.iter().any(|mark| mark.burned())).unwrap().to_vec();
        let (west, east) = (row(&west), row(&east));
        assert_eq!([west[PAGE], west[PAGE + 1]], [burns.mark(here), burns.mark(there)]);
        assert_eq!([east[0], east[1]], [burns.mark(here), burns.mark(there)]);
        assert!((middle(pages[1].0) - DVec3::new(16.0, 0.0, 16.0)).length() < 1e-6);
    }

    #[test]
    fn beats_are_those_of_the_marks() {
        let mut burns = Burns::default();
        let square = Square::at(5.0, 5.0).unwrap();
        burns.follow(&Lit { land: vec![(square, 3)], trees: Vec::new() }, 40_000);
        assert_eq!(burns.mark(square).0 & 4095, beat(40_000.0 / 60.0) as u16);
    }

    #[test]
    fn numbers_for_the_card_fit_the_shaders() {
        assert_eq!((size_of::<Flames>(), size_of::<Burnt>()), (96, 32));
    }
}
