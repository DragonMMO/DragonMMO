//! What burned on the land and on trees, and the flames on what burns now.
//!
//! The card gets a mark for each square of land that caught fire, and all shaders work out from its age
//! whether it burns, glows or is black. Marks lie in pages of 32 by 32 m, and only those exist in which
//! something burned. So the work only grows with what catches fire and with the flames in the picture.
//!
//! Flames, smoke and the breath of dragons are boxes that the card looks through. Only those in the
//! picture are drawn, and far away one box holds what several do nearby.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use world::burns::{BEAT, BEATS, Burns, HOTTEST, Mark, PACE, PAGE, PAGES, Page, SQUARE, Stamp, Tree};
use world::island::{HALF, Island};
use world::nature::{Nature, Sort, crown};

use crate::crowds::{Crowds, ROOM};
use crate::frame::{Frame, View};
use crate::gpu::{Gpu, HDR, Texture};
use crate::jets::{Breath, Jets, SPARK_NUMBERS};
use crate::shader::{Bound, Builder, Compute, Draw, Look, Steps};

/// Pages in a row of the texture, and squares in a row of a page with those around it.
const SHELF: usize = 32;
const WITH_EDGE: usize = PAGE + 2;
/// The most trees that can have burned.
const MOST_TREES: usize = 16384;
/// Pages with flames that one picture can show, and how many are in a row of their map, as in `boxes.wgsl`.
const MOST_PAGES: usize = 256;
const MAP_ROW: usize = 16;
/// Blocks of 4 m in a row of a page. Each one with flames is a box.
const BLOCKS: usize = 8;
/// Metres from which on two blocks in a row share a box, and then four.
const WIDER: [f32; 2] = [90.0, 200.0];
const MOST_BOXES: usize = 8192;
const TREE: u32 = u32::MAX;
const SMOKE: u32 = u32::MAX - 1;
/// A piece of the breath of a dragon, see `jets.rs`.
pub(crate) const JET: u32 = u32::MAX - 2;
/// A puff of smoke that such a breath leaves behind, see `fumes.rs`.
pub(crate) const SOOT: u32 = u32::MAX - 3;
/// A ball of fire, a piece of its trail, and where one bursts, see `balls.rs`.
pub(crate) const BALL: u32 = u32::MAX - 4;
pub(crate) const TRAIL: u32 = u32::MAX - 5;
pub(crate) const BLAST: u32 = u32::MAX - 6;
/// Flames on a piece of a dragon, and where breath lands on one, see `blaze.rs`.
pub(crate) const BODY: u32 = u32::MAX - 7;
pub(crate) const SPLASH: u32 = u32::MAX - 8;
/// Sparks of each tree, of each box of land, of each ball of fire and of each jet, and the metres from which nobody sees
/// them.
const SPARKS: [u32; 4] = [40, 9, 128, 130];
const SPARKLE: f32 = 220.0;
/// Metres that flames can stand above what burns: on land, and on trees.
const TALL: f32 = 3.4;
const ABOVE: f32 = 4.0;
/// Seconds that a leaf has flames.
const LEAF: f32 = 2.8;
/// So many times the card changes between flames and balls of fire. After that, all balls that are farther away come
/// before the flames there.
const CHANGES: usize = 96;
/// Flames are drawn from near to far in parts, and the first one covers at least so many drawn pixels. In between, the card
/// learns where nothing behind would show. That takes a moment in which it does little else, so each part is as large as
/// all before it: there are few of them, and the early ones, which shut the most, come soon.
const FIRST_PART: f32 = 1.5e6;
const LAMPS: usize = 16;
/// Cells along each side of the noise, and how many smaller versions of it there are for what is far away.
const NOISE: u32 = 128;
const NOISES: u32 = 4;
/// Metres of the squares whose flames are one lamp, and whose smoke is one column.
const CLUSTER: f32 = 10.0;
/// Metres from which on four columns become one, and then four of those. For a while both are there.
const MERGE: [f32; 2] = [130.0, 300.0];
const FADE: f32 = 1.25;
/// A page that changed is handed to the card in one of so many frames. Its marks count in steps of 8 ticks, so
/// nobody sees that.
const TURNS: u32 = 4;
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
pub(crate) struct Flames {
    pub low: Vec3,
    pub page: u32,
    pub high: Vec3,
    pub grows: f32,
    pub a: Vec4,
    pub b: Vec4,
    pub c: Vec4,
    pub d: Vec4,
    pub e: Vec4,
}

impl Flames {
    /// Whether some of it is in the picture.
    fn seen(&self, sides: &[Vec4; 5], eye: Vec3) -> bool {
        let (middle, half) = ((self.low + self.high) / 2.0 - eye, (self.high - self.low) / 2.0);
        sides.iter().all(|side| side.dot(middle.extend(1.0)) + side.truncate().abs().dot(half) > 0.0)
    }

    /// About how many pixels it covers, if `pixels` show a metre from 1 m away.
    fn covers(&self, eye: Vec3, pixels: f32) -> f32 {
        let (off, size) = ((self.low + self.high) / 2.0 - eye, self.high - self.low);
        // Nobody sees more of a box than the picture holds, however near it is.
        let far = off.length().max(size.length() * 0.5);
        let faces = Vec3::new(size.y * size.z, size.x * size.z, size.x * size.y);
        (off / far).abs().dot(faces) * (pixels / far).powi(2)
    }
}

/// Metres from side to side of a block.
const BLOCK: f32 = PAGE as f32 * SQUARE / BLOCKS as f32;

/// 4 m of land.
#[derive(Clone, Copy, Debug)]
struct Block {
    /// When its last flames go out, and the mean time in which those that count now were lit.
    until: f64,
    lit: f64,
    /// The share of it that burns, times its heat.
    much: f32,
    /// Its lowest and highest ground, and where its flames are. All of it is only there once something burned.
    ground: [f32; 2],
    middle: Vec3,
}

impl Block {
    /// The lowest ground is above the highest one.
    const COLD: Self = Self { until: f64::MIN, lit: 0.0, much: 0.0, ground: [f32::MAX, f32::MIN], middle: Vec3::ZERO };
}

struct Slot {
    place: usize,
    changed: u64,
    /// The marks of its first and last rows and columns, which the pages around it also have.
    rim: [u64; 4],
    blocks: Vec<Block>,
    /// When its last flames go out.
    until: f64,
}

pub(crate) struct Programs {
    noise: Compute,
    map: Compute,
    flames: Draw,
    blasts: Draw,
    /// Shuts pixels in which nothing behind would show.
    pub shut: Draw,
    sparks: Draw,
    /// Lays all flames over the picture.
    pub over: Draw,
    pub hot_air: Compute,
}

impl Programs {
    pub fn new(build: &Builder, under: wgpu::BlendState, over: wgpu::BlendState) -> Self {
        let open = Some((wgpu::CompareFunction::GreaterEqual, false));
        let look = || Look { targets: &[HDR, HDR], blend: Some(under), depth: open, cull: Some(wgpu::Face::Back), ..Default::default() };
        let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, ..under.color };
        let bright = Look { targets: &[HDR], blend: Some(wgpu::BlendState { color: add, alpha: add }), strip: true, ..Default::default() };
        Self {
            noise: build.compute("fire_noise", "main"),
            map: build.compute("flame_map", "main"),
            flames: build.draw("flames", look()),
            blasts: build.draw("blasts", look()),
            shut: build.draw("fire_shut", Look { depth: Some((wgpu::CompareFunction::Always, true)), ..Default::default() }),
            sparks: build.draw("sparks", bright),
            over: build.draw("fire_over", Look { targets: &[HDR], blend: Some(over), ..Default::default() }),
            hot_air: build.compute("hot_air", "main"),
        }
    }
}

pub(crate) struct Burning {
    /// The place of each page of the map in `marks`, counted from 1. 0 where nothing burned.
    pub pages: Texture,
    pub marks: Texture,
    /// The same for each tree and rock and its place in `trees`.
    pub tree_places: wgpu::Buffer,
    pub trees: wgpu::Buffer,
    slots: BTreeMap<u32, Slot>,
    turn: u32,
    free: Vec<usize>,
    /// What is known about trees, and the place of each one.
    known: BTreeMap<u32, (usize, Tree)>,
    /// Kind and luck of the trees that caught fire since someone asked for them.
    fresh: Vec<[u16; 2]>,
    trees_changed: Option<Stamp>,
    page_list: wgpu::Buffer,
    page_count: u32,
    map: Texture,
    noise: Texture,
    noisy: bool,
    /// See `lamps.wgsl`.
    pub lamps: wgpu::Buffer,
    boxes: wgpu::Buffer,
    box_count: u32,
    /// Which boxes come after each other, and whether they are balls of fire. After each part, pixels are shut.
    parts: Vec<Vec<(bool, Range<u32>)>>,
    /// The places of boxes with sparks: first trees, then land, and then balls of fire. After them come jets, each with
    /// [`SPARK_NUMBERS`].
    sparks: wgpu::Buffer,
    spark_boxes: [u32; 4],
    /// How many pages with flames and how many boxes are in the picture, also those without room.
    wanted: [usize; 2],
    /// Pixels that all boxes cover, one behind the other, and how many pixels share one of the flames.
    covers: f32,
    step: u32,
    /// How tall and wide trees of each kind are, and how pointed.
    kinds: Vec<Option<[f32; 3]>>,
}

impl Burning {
    pub fn new(gpu: &Gpu, nature: &Nature) -> Self {
        use wgpu::{BufferUsages as B, TextureFormat as F, TextureUsages as U};
        let side = (SHELF * WITH_EDGE) as u32;
        let kinds = nature.objects.iter().map(|kind| {
            let pointed = if kind.sort == Sort::Pine { 1.0 } else { 0.0 };
            Some([kind.height, crown(kind.sort)? * kind.height, pointed])
        });
        Self {
            pages: gpu.texture("burned pages", [PAGES as u32; 2], F::R16Uint, U::COPY_DST),
            marks: gpu.texture("burned squares", [side; 2], F::R16Uint, U::COPY_DST),
            tree_places: gpu.buffer("burned trees", u64::from(ROOM) * 4, B::STORAGE),
            trees: gpu.buffer("burned trees", (MOST_TREES * size_of::<Burnt>()) as u64, B::STORAGE),
            slots: BTreeMap::new(),
            turn: 0,
            free: (0..SHELF * SHELF).rev().collect(),
            known: BTreeMap::new(),
            fresh: Vec::new(),
            trees_changed: None,
            page_list: gpu.buffer("flame pages", MOST_PAGES as u64 * 16, B::STORAGE),
            page_count: 0,
            map: gpu.texture("flame map", [(MAP_ROW * WITH_EDGE) as u32; 2], HDR, U::STORAGE_BINDING),
            boxes: gpu.buffer("flames", (MOST_BOXES * size_of::<Flames>()) as u64, B::STORAGE),
            box_count: 0,
            parts: Vec::new(),
            noise: gpu.texture_with("fire noise", [NOISE; 3], NOISES, wgpu::TextureDimension::D3, F::Rgba8Unorm, U::STORAGE_BINDING),
            noisy: false,
            lamps: gpu.buffer("lamps", size_of::<[Vec4; 2 + 2 * LAMPS]>() as u64, B::STORAGE),
            sparks: gpu.buffer("sparks", MOST_BOXES as u64 * 4, B::STORAGE),
            spark_boxes: [0; 4],
            wanted: [0; 2],
            covers: 0.0,
            step: 1,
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

    /// Kind and luck of the trees that caught fire since the last time.
    pub fn fresh(&mut self) -> impl Iterator<Item = [u16; 2]> + '_ {
        self.fresh.drain(..)
    }

    /// Pages of land with flames, and boxes of flames and smoke: how many are in the picture, and how many are drawn.
    pub fn room(&self) -> [[usize; 2]; 2] {
        [[self.wanted[0], self.page_count as usize], [self.wanted[1], self.box_count as usize]]
    }

    /// How many pixels share one of the flames, along each side. It depends on how much there was to draw in the last frame.
    /// `most` is how many pixels flames may cover at full size.
    pub fn step(&mut self, most: f32) -> u32 {
        // What is just at the edge must not go to and fro.
        let most = if self.step == 1 { most } else { most * 0.6 };
        self.step = if self.covers > most { 2 } else { 1 };
        self.step
    }

    /// Hands what burned until this frame to the card.
    pub fn keep(&mut self, gpu: &Gpu, frame: &Frame, island: &Island, crowds: &Crowds) {
        let nothing = Burns::default();
        let burns = frame.burns.unwrap_or(&nothing);
        self.keep_pages(gpu, burns, frame, island);
        self.keep_trees(gpu, burns, island, crowds);
    }

    /// Finds out which flames and which smoke the picture shows. Breath lies between the flames. `breath` is what
    /// [`Jets::show`] says of that.
    pub fn show(&mut self, gpu: &Gpu, frame: &Frame, (jets, breath): (&Jets, Breath), island: &Island, view: &View) {
        let (time, eye) = (frame.time, frame.camera.eye.as_vec3());
        let (breath, glow) = breath;
        let (mut lights, mut smoke) = (Lights::default(), Lights::default());
        let mut boxes: Vec<(f32, Flames)> = breath.into_iter().filter(|(_, one)| one.seen(&view.sides, eye)).collect();
        let mut pages: Vec<Vec4> = Vec::new();
        let mut wanted_pages = 0;
        for (number, slot) in &self.slots {
            if slot.until + GLOWS < time {
                continue;
            }
            for block in slot.blocks.iter().filter(|block| block.until + GLOWS > time) {
                let (middle, age, lasts) = (block.middle, (time - block.lit) as f32, (block.until - block.lit) as f32);
                let wide = BLOCK * BLOCK;
                let flames = (age / 0.7).clamp(0.0, 1.0) * (1.0 - smoothstep(0.35 * lasts, lasts, age));
                lights.add(middle, wide * 0.8 * block.much * flames);
                // It smokes for a while after its flames.
                let smokes = smoothstep(0.4, 3.0, age) * (1.0 - smoothstep(lasts, lasts + 10.0, age));
                smoke.add(middle.with_y(block.ground[1]), wide * block.much.max(0.35) * smokes);
            }
            if slot.until <= time {
                continue;
            }
            let corner = [*number as usize % PAGES * PAGE, *number as usize / PAGES * PAGE];
            let at = corner.map(|i| i as f32 * SQUARE - HALF);
            let base = slot.base();
            let far = Vec3::new(at[0], base, at[1]).distance(eye) - PAGE as f32 * SQUARE;
            let step = 1 << WIDER.iter().filter(|&&from| far > from).count();
            let before = boxes.len();
            for i in (0..BLOCKS * BLOCKS).filter(|i| (i % BLOCKS).is_multiple_of(step) && (i / BLOCKS).is_multiple_of(step)) {
                let own = (0..step * step).map(|k| &slot.blocks[i + k % step + k / step * BLOCKS]);
                let ground = own.filter(|block| block.until > time).map(|block| block.ground);
                let Some([low, high]) = ground.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]) else { continue };
                let (x, z) = (at[0] + (i % BLOCKS) as f32 * BLOCK, at[1] + (i / BLOCKS) as f32 * BLOCK);
                let wide = BLOCK * step as f32;
                let flames = Flames {
                    low: Vec3::new(x, low - 0.3, z),
                    page: pages.len() as u32,
                    high: Vec3::new(x + wide, high + TALL, z + wide),
                    a: Vec4::new(corner[0] as f32, corner[1] as f32, 0.0, base),
                    ..Zeroable::zeroed()
                };
                if flames.seen(&view.sides, eye) {
                    boxes.push(((flames.low + flames.high).distance(eye * 2.0) / 2.0, flames));
                }
            }
            if boxes.len() == before {
                continue;
            }
            wanted_pages += 1;
            if pages.len() < MOST_PAGES {
                pages.push(Vec4::new(corner[0] as f32, corner[1] as f32, slot.place as f32, base));
            } else {
                boxes.truncate(before);
            }
        }
        for (number, (_, tree)) in &self.known {
            let Some(lit) = tree.lit else { continue };
            let age = (time - lit as f64 / 60.0) as f32;
            let ends = tree.reach / PACE + LEAF;
            if age >= ends + 8.0 {
                continue;
            }
            let Some(object) = island.object(*number) else { continue };
            let Some([height, radius, pointed]) = self.kinds[usize::from(object.kind)] else { continue };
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
                    grows: 0.0,
                    a: foot.extend(height),
                    b: at.extend(age),
                    c: Vec4::new(tree.reach, tree.gone, radius, pointed),
                    d: Vec4::new(lean.x, lean.z, 0.0, 0.0),
                    e: Vec4::ZERO,
                };
                if flames.seen(&view.sides, eye) {
                    boxes.push((middle.distance(eye), flames));
                }
            }
        }
        let wind = world::wind::blowing(frame.weather);
        for column in columns(&smoke, &lights, eye) {
            let flames = rising(&column, wind);
            if flames.seen(&view.sides, eye) {
                boxes.push((column.at.distance(eye), flames));
            }
        }
        // Smoke only shows the light of what burns below it.
        glow.into_iter().for_each(|(at, size, wide)| lights.follow(at, size, wide));
        // The nearest ones first, and each one adds to what is still open behind them.
        let mut order: Vec<(f32, u32)> = boxes.iter().zip(0..).map(|(one, place)| (one.0, place)).collect();
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut boxes: Vec<(f32, Flames)> = order.into_iter().map(|(_, place)| boxes[place as usize]).collect();
        self.wanted = [wanted_pages, boxes.len()];
        self.covers = boxes.iter().map(|(_, one)| one.covers(eye, view.pixels)).sum();
        boxes.truncate(MOST_BOXES);
        let runs = runs(&mut boxes);
        let pixels = view.pixels / self.step as f32;
        self.parts = parts(runs, |i| boxes[i as usize].1.covers(eye, pixels), FIRST_PART);
        self.box_count = boxes.len() as u32;
        self.page_count = pages.len() as u32;
        let near = || boxes.iter().zip(0u32..).take_while(|(one, _)| one.0 < SPARKLE + 20.0);
        let mut sparks: Vec<u32> = near().filter(|(one, _)| one.1.page == TREE).map(|(_, place)| place).collect();
        self.spark_boxes[0] = sparks.len() as u32;
        sparks.extend(near().filter(|(one, _)| one.1.page < MOST_PAGES as u32).map(|(_, place)| place));
        self.spark_boxes[1] = sparks.len() as u32 - self.spark_boxes[0];
        sparks.extend(near().filter(|(one, _)| sheds(&one.1)).map(|(_, place)| place));
        self.spark_boxes[2] = sparks.len() as u32 - self.spark_boxes[0] - self.spark_boxes[1];
        let close = jets.begin.iter().filter(|(far, _)| *far < SPARKLE);
        let close: Vec<u32> = close.flat_map(|(_, jet)| *jet).take(MOST_BOXES - sparks.len()).collect();
        self.spark_boxes[3] = (close.len() / SPARK_NUMBERS) as u32;
        sparks.extend(close);
        gpu.write(&self.sparks, &sparks);
        gpu.write(&self.page_list, &pages);
        gpu.write(&self.boxes, &boxes.iter().map(|one| one.1).collect::<Vec<_>>());
        gpu.write(&self.lamps, &lights.lamps(eye, time));
    }

    /// Hands the pages that changed to the card.
    fn keep_pages(&mut self, gpu: &Gpu, burns: &Burns, frame: &Frame, island: &Island) {
        let mut fresh = BTreeSet::new();
        let mut count = 0;
        self.turn = self.turn.wrapping_add(1);
        for (number, page) in burns.pages() {
            count += 1;
            let slot = self.slots.get_mut(&number);
            let waits = |slot: &&mut Slot| !self.turn.wrapping_add(number).is_multiple_of(TURNS) || slot.changed == page.changed.0;
            if slot.as_ref().is_some_and(waits) {
                continue;
            }
            // Each page also has the first squares of those around it.
            let rim = rim(page);
            let old = slot.map_or([0; 4], |slot| std::mem::replace(&mut slot.rim, rim));
            let [north, south, west, east] = std::array::from_fn(|i| old[i] != rim[i]);
            for (x, z) in (-1..=1).flat_map(|z| (-1..=1).map(move |x| (x, z))) {
                if x < 0 && !west || x > 0 && !east || z < 0 && !north || z > 0 && !south {
                    continue;
                }
                let (x, z) = (number as i32 % PAGES as i32 + x, number as i32 / PAGES as i32 + z);
                if (0..PAGES as i32).contains(&x) && (0..PAGES as i32).contains(&z) {
                    fresh.insert((z * PAGES as i32 + x) as u32);
                }
            }
        }
        if fresh.is_empty() && count == self.slots.len() {
            return;
        }
        // Another world has begun.
        let lost: Vec<u32> = self.slots.keys().copied().filter(|number| burns.page(*number).is_none()).collect();
        lost.into_iter().for_each(|number| self.drop_page(gpu, number));
        for &number in &fresh {
            let Some(page) = burns.page(number) else { continue };
            if !self.slots.contains_key(&number) {
                if self.free.is_empty() {
                    let far = |number: &u32| (middle(*number) - frame.camera.eye.with_y(0.0)).length();
                    let farthest = self.slots.keys().copied().max_by(|a, b| far(a).total_cmp(&far(b)));
                    farthest.into_iter().for_each(|number| self.drop_page(gpu, number));
                }
                let Some(place) = self.free.pop() else { continue };
                let blocks = vec![Block::COLD; BLOCKS * BLOCKS];
                self.slots.insert(number, Slot { place, changed: 0, rim: rim(page), blocks, until: 0.0 });
                self.point(gpu, number, place as u16 + 1);
            }
        }
        // With many fires this is a lot to look through, so all threads share it.
        let changed = self.slots.par_iter_mut().filter_map(|(number, slot)| {
            let page = burns.page(*number).filter(|_| fresh.contains(number))?;
            // Those that only have a new neighbour wait for their turn.
            if slot.changed != page.changed.0 && slot.rim == rim(page) {
                slot.changed = page.changed.0;
                slot.look(*number, page, frame.time, island);
            }
            Some((slot.place, with_edge(burns, *number, page)))
        });
        for (place, marks) in changed.collect::<Vec<_>>() {
            let at = [place % SHELF * WITH_EDGE, place / SHELF * WITH_EDGE].map(|x| x as u32);
            gpu.upload_part(&self.marks.texture, 0, at, [WITH_EDGE as u32; 2], bytemuck::cast_slice(&marks));
        }
    }

    fn drop_page(&mut self, gpu: &Gpu, number: u32) {
        if let Some(slot) = self.slots.remove(&number) {
            self.free.push(slot.place);
            self.point(gpu, number, 0);
        }
    }

    fn point(&self, gpu: &Gpu, number: u32, place: u16) {
        let at = [number % PAGES as u32, number / PAGES as u32];
        gpu.upload_part(&self.pages.texture, 0, at, [1; 2], bytemuck::bytes_of(&place));
    }

    /// Trees and rocks have come to the card, from this place in its list on.
    pub fn stand(&self, gpu: &Gpu, first: u32, numbers: &[u32]) {
        let place = |number: &u32| self.known.get(number).map_or(0, |(place, _)| *place as u32 + 1);
        gpu.write_at(&self.tree_places, u64::from(first) * 4, &numbers.iter().map(place).collect::<Vec<_>>());
    }

    /// Hands the trees that changed to the card.
    fn keep_trees(&mut self, gpu: &Gpu, burns: &Burns, island: &Island, crowds: &Crowds) {
        let (trees, changed) = burns.trees();
        if changed.map(|stamp| stamp.0) == self.trees_changed.map(|stamp| stamp.0) {
            return;
        }
        self.trees_changed = changed;
        if self.known.keys().any(|number| !trees.contains_key(number)) {
            // Another world has begun.
            gpu.write(&self.tree_places, &vec![0u32; ROOM as usize]);
            self.known.clear();
        }
        for (number, tree) in trees {
            let old = self.known.get(number);
            let place = old.map_or(self.known.len(), |old| old.0);
            if old.is_some_and(|old| old.1 == *tree) || place >= MOST_TREES {
                continue;
            }
            let Some(object) = island.object(*number) else { continue };
            let burnt = Burnt {
                at: Vec3::from(object.position) + tree.at,
                lit: tree.lit.map_or(-1.0, |tick| beat(tick as f64 / 60.0)),
                reach: tree.reach,
                gone: tree.gone,
                unused: [0.0; 2],
            };
            gpu.write_at(&self.trees, (place * size_of::<Burnt>()) as u64, &[burnt]);
            if old.is_none() {
                self.fresh.push([object.kind, object.luck]);
            }
            if old.is_none()
                && let Some(at) = crowds.place(*number)
            {
                gpu.write_at(&self.tree_places, u64::from(at) * 4, &[place as u32 + 1]);
            }
            self.known.insert(*number, (place, tree.clone()));
        }
    }

    /// Works out how high the flames stand.
    pub fn burn(&mut self, steps: &mut Steps, programs: &Programs) {
        if !self.noisy {
            for i in 0..NOISES {
                steps.run(&programs.noise, &[&self.noise.mip(i)], &[], [(NOISE >> i) / 4; 3]);
            }
            self.noisy = true;
        }
        if self.page_count > 0 {
            let groups = WITH_EDGE.div_ceil(8) as u32;
            steps.run(&programs.map, &[&self.page_list, &self.map], &[], [groups, groups, self.page_count]);
        }
    }

    /// The programs that draw flames and balls of fire, and what both of them need.
    pub fn flames<'a>(&'a self, jets: &'a Jets, programs: &'a Programs) -> ([&'a Draw; 2], [&'a dyn Bound; 4]) {
        ([&programs.flames, &programs.blasts], [&self.boxes, jets.ends(), &self.map, &self.noise])
    }

    /// The boxes to draw one after the other, and whether they are balls of fire. Each one has 36 corners. After each part,
    /// pixels are shut where nothing behind would show.
    pub fn parts(&self) -> &[Vec<(bool, Range<u32>)>] {
        &self.parts
    }

    /// The same for sparks.
    pub fn sparks<'a>(&'a self, jets: &'a Jets, programs: &'a Programs) -> (&'a Draw, [&'a dyn Bound; 4], [u32; 2]) {
        let count = self.spark_boxes.iter().zip(SPARKS).map(|(boxes, each)| boxes * each).sum();
        (&programs.sparks, [&self.boxes, &self.map, &self.sparks, jets.ends()], [4, count])
    }

    /// How many of the boxes with sparks are trees, land, and balls of fire.
    pub fn sparkling(&self) -> [u32; 3] {
        [0, 1, 2].map(|i| self.spark_boxes[i])
    }
}

impl Slot {
    /// The height that others on the page count from.
    fn base(&self) -> f32 {
        self.blocks.iter().map(|block| block.ground[0]).find(|low| *low < f32::MAX).unwrap_or(0.0)
    }

    /// Finds out where on a page flames are, and until when.
    fn look(&mut self, number: u32, page: &Page, time: f64, island: &Island) {
        let tick = (time * 60.0).round() as u64;
        self.until = 0.0;
        for (i, block) in self.blocks.iter_mut().enumerate() {
            let side = PAGE / BLOCKS;
            let corner = i / BLOCKS * side * PAGE + i % BLOCKS * side;
            let marks = (0..side).flat_map(|z| &page.marks[corner + z * PAGE..][..side]);
            let (mut until, mut sum, mut lit) = (0.0f64, 0.0f32, 0.0f64);
            for mark in marks.filter(|mark| mark.burned()) {
                let Some(age) = mark.age(tick).filter(|age| *age < 30.0) else { continue };
                let (heat, born) = (f32::from(mark.heat()) / f32::from(HOTTEST), time - f64::from(age));
                let ends = born + f64::from(flame_seconds(heat));
                until = until.max(ends);
                if ends > time {
                    sum += heat;
                    lit += born * f64::from(heat);
                }
            }
            if until > 0.0 && block.ground[0] > block.ground[1] {
                block.ground = ground(number, i, island);
                let [low, high] = block.ground;
                let at = |i: usize, all: usize| all as f32 * PAGE as f32 * SQUARE - HALF + (i as f32 + 0.5) * BLOCK;
                let (x, z) = (at(i % BLOCKS, number as usize % PAGES), at(i / BLOCKS, number as usize / PAGES));
                block.middle = Vec3::new(x, (low + high) / 2.0 + 0.9, z);
            }
            block.until = if until > 0.0 { until } else { f64::MIN };
            block.much = sum / (side * side) as f32;
            if sum > 0.0 {
                block.lit = lit / f64::from(sum);
            }
            self.until = self.until.max(until);
        }
    }
}

/// The lowest and the highest ground of a block.
fn ground(number: u32, block: usize, island: &Island) -> [f32; 2] {
    let wide = f64::from(SQUARE) * (PAGE / BLOCKS) as f64;
    let corner = middle(number) - DVec3::new(1.0, 0.0, 1.0) * f64::from(SQUARE) * PAGE as f64 / 2.0;
    let (x, z) = (corner.x + (block % BLOCKS) as f64 * wide, corner.z + (block / BLOCKS) as f64 * wide);
    let points = (0..25).map(|i| island.height(x + f64::from(i % 5) * wide / 4.0, z + f64::from(i / 5) * wide / 4.0));
    points.fold([f32::MAX, f32::MIN], |[low, high], height| [low.min(height), high.max(height)])
}

/// The middle of a page.
fn middle(number: u32) -> DVec3 {
    let at = |i: usize| (i as f64 + 0.5) * PAGE as f64 * f64::from(SQUARE) - f64::from(HALF);
    DVec3::new(at(number as usize % PAGES), 0.0, at(number as usize / PAGES))
}

/// Numbers that change with the first and the last row and with the first and the last column of a page.
fn rim(page: &Page) -> [u64; 4] {
    let mix = |old: u64, mark: &Mark| (old ^ u64::from(mark.0)).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(23);
    let (last, marks) = (PAGE - 1, &page.marks);
    let rows = [0, last].map(|z| marks[z * PAGE..][..PAGE].iter().fold(1, mix));
    let columns = [0, last].map(|x| marks[x..].iter().step_by(PAGE).fold(1, mix));
    [rows[0], rows[1], columns[0], columns[1]]
}

/// The squares of a page and one more on each side.
fn with_edge(burns: &Burns, number: u32, page: &Page) -> Vec<Mark> {
    let mut all = vec![Mark::default(); WITH_EDGE * WITH_EDGE];
    for (row, own) in all.chunks_mut(WITH_EDGE).skip(1).zip(page.marks.chunks(PAGE)) {
        row[1..=PAGE].copy_from_slice(own);
    }
    let (x, z) = (number as usize % PAGES, number as usize / PAGES);
    for (east, south) in (0..3).flat_map(|south| (0..3).map(move |east| (east, south))).filter(|side| *side != (1, 1)) {
        // Counted from the page to the north-west.
        let (x, z) = (x + east, z + south);
        if x == 0 || z == 0 || x > PAGES || z > PAGES {
            continue;
        }
        let Some(page) = burns.page(((z - 1) * PAGES + x - 1) as u32) else { continue };
        // The squares of the edge that lie on it, and where they are there.
        let side = |i: usize| [(0..1, PAGE - 1), (1..PAGE + 1, 0), (PAGE + 1..PAGE + 2, 0)][i].clone();
        let ((columns, first_x), (rows, first_z)) = (side(east), side(south));
        for (i, z) in rows.enumerate() {
            let from = (first_z + i) * PAGE + first_x;
            all[z * WITH_EDGE..][columns.clone()].copy_from_slice(&page.marks[from..from + columns.len()]);
        }
    }
    all
}

/// Whether sparks fly from it as from a ball of fire.
fn sheds(one: &Flames) -> bool {
    matches!(one.page, BALL | BLAST | SPLASH) || one.page == BODY && one.e.w > 0.0
}

/// Which boxes come after each other, and whether they are balls of fire or burn on dragons. The order only changes far away.
fn runs(boxes: &mut [(f32, Flames)]) -> Vec<(bool, Range<u32>)> {
    let ball = |one: &(f32, Flames)| matches!(one.1.page, BALL | TRAIL | BLAST | BODY | SPLASH);
    let changes = (1..boxes.len()).filter(|&i| ball(&boxes[i]) != ball(&boxes[i - 1]));
    if let Some(from) = changes.take(CHANGES).nth(CHANGES - 1) {
        boxes[from..].sort_by_key(|one| !ball(one));
    }
    let mut runs: Vec<(bool, Range<u32>)> = Vec::new();
    for (one, i) in boxes.iter().zip(0..) {
        match runs.last_mut() {
            Some((kind, range)) if *kind == ball(one) => range.end = i + 1,
            _ => runs.push((ball(one), i..i + 1)),
        }
    }
    runs
}

/// Cuts runs of boxes into parts. The first one covers at least `first` pixels, and each next one as many as all before it.
fn parts(runs: Vec<(bool, Range<u32>)>, covers: impl Fn(u32) -> f32, first: f32) -> Vec<Vec<(bool, Range<u32>)>> {
    let (mut parts, mut sum, mut full) = (vec![Vec::new()], 0.0, first);
    for (ball, boxes) in runs {
        let mut from = boxes.start;
        for i in boxes.clone() {
            sum += covers(i);
            let ends = sum >= full;
            if ends || i + 1 == boxes.end {
                parts.last_mut().expect("there is always one").push((ball, from..i + 1));
                from = i + 1;
            }
            if ends {
                parts.push(Vec::new());
                full = sum * 2.0;
            }
        }
    }
    parts.retain(|part| !part.is_empty());
    parts
}

/// Squares of the map need no better hash than this.
#[derive(Default)]
struct Mixed(u64);

impl Hasher for Mixed {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|byte| self.write_i32((*byte).into()));
    }

    fn write_i32(&mut self, x: i32) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(x as u32)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

/// By squares of the map: the sum of places times light or smoke, and of the light or smoke.
type Sums = HashMap<(i32, i32), (Vec3, f32), BuildHasherDefault<Mixed>>;

/// The flames of many squares and trees as a few lamps, and their smoke as a few columns.
#[derive(Default)]
pub(crate) struct Lights {
    all: Sums,
    /// Those that move are not put together, or they would jump from one cluster to the next.
    moving: Vec<(Vec3, f32, f32)>,
    low: Option<Vec3>,
    high: Vec3,
}

impl Lights {
    /// `size` is how many square metres the flames look like.
    pub fn add(&mut self, at: Vec3, size: f32) {
        if size <= 0.0 {
            return;
        }
        self.reach(at);
        let one = self.all.entry(((at.x / CLUSTER).floor() as i32, (at.z / CLUSTER).floor() as i32)).or_default();
        one.0 += at * size;
        one.1 += size;
    }

    /// `wide` is how far the flames reach around it.
    fn follow(&mut self, at: Vec3, size: f32, wide: f32) {
        self.reach(at);
        self.moving.push((at, size, wide));
    }

    fn reach(&mut self, at: Vec3) {
        self.high = self.low.map_or(at, |_| self.high.max(at));
        self.low = Some(self.low.map_or(at, |low| low.min(at)));
    }

    /// The middle of all that glows and how far its light reaches, how many lamps there are, and those.
    fn lamps(self, eye: Vec3, time: f64) -> [Vec4; 2 + 2 * LAMPS] {
        let mut lamps = [Vec4::ZERO; 2 + 2 * LAMPS];
        let Some(low) = self.low else { return lamps };
        // How much of it the eye sees.
        let seen = |at: Vec3, size: f32| size / (at.distance_squared(eye) + 400.0);
        let mut all: Vec<(f32, Vec3, f32, f32)> = (self.all.into_iter().filter(|(_, one)| one.1 > 0.05))
            .map(|(place, (sum, size))| {
                let at = sum / size;
                // Flames are never still.
                let own = f64::from(place.0 * 7 + place.1 * 13);
                let flicker = [5.3, 8.9, 13.7].map(|pace| ((time + own) * pace).sin() as f32).iter().sum::<f32>();
                (seen(at, size), at, size * (1.0 + 0.07 * flicker), 0.0)
            })
            .collect();
        all.extend(self.moving.into_iter().map(|(at, size, wide)| (seen(at, size), at, size, wide)));
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        // A lamp that has to go fades before it does.
        let first_out = all.get(LAMPS).map_or(0.0, |one| one.0);
        all.truncate(LAMPS);
        all.iter_mut().for_each(|one| one.2 *= smoothstep(first_out, first_out * 1.6 + 1e-9, one.0));
        let middle = (low + self.high) / 2.0;
        lamps[0] = middle.extend(middle.distance(low) + 90.0);
        lamps[1].x = all.len() as f32;
        for (to, (_, at, size, wide)) in lamps[2..].chunks_mut(2).zip(all) {
            to[0] = at.extend(wide * wide);
            to[1] = (Vec3::new(1.0, 0.32, 0.075) * size * BRIGHT).extend(0.0);
        }
        lamps
    }
}

/// A column of smoke.
struct Column {
    at: Vec3,
    /// How many square metres smoke, and the light of the flames below.
    much: f32,
    flames: f32,
    /// How many of the smallest columns fit next to each other in it, and how much of it shows.
    wide: f32,
    share: f32,
}

/// The smoke of each square as a column. Far away four squares are one, and four of those again. In between, both
/// show in part.
fn columns(smoke: &Lights, flames: &Lights, eye: Vec3) -> Vec<Column> {
    let merged = |(x, z): (i32, i32), step: usize| {
        let side = CLUSTER * (1 << step) as f32;
        let far = (Vec2::new(x as f32 + 0.5, z as f32 + 0.5) * side).distance(Vec2::new(eye.x, eye.z));
        smoothstep(MERGE[step - 1], MERGE[step - 1] * FADE, far)
    };
    let light = |place| flames.all.get(place).map_or(0.0, |one| one.1);
    let mut squares: Vec<_> = smoke.all.iter().map(|(place, one)| (*place, (one.0, one.1, light(place)))).collect();
    let mut all = Vec::new();
    for step in 0..=MERGE.len() {
        let mut next: HashMap<_, (Vec3, f32, f32), BuildHasherDefault<Mixed>> = HashMap::default();
        for (place, (sum, much, flames)) in squares {
            let larger = (place.0 >> 1, place.1 >> 1);
            let gone = if step < MERGE.len() { merged(larger, step + 1) } else { 0.0 };
            let share = (1.0 - gone) * if step > 0 { merged(place, step) } else { 1.0 };
            if much > 0.5 && share > 0.01 {
                all.push(Column { at: sum / much, much, flames, wide: (1 << step) as f32, share });
            }
            if gone > 0.0 {
                let one = next.entry(larger).or_default();
                *one = (one.0 + sum, one.1 + much, one.2 + flames);
            }
        }
        squares = next.into_iter().collect();
    }
    all
}

/// The box of a column.
fn rising(column: &Column, wind: Vec2) -> Flames {
    let &Column { at, wide, share, .. } = column;
    let [much, flames] = [column.much, column.flames].map(|x| x / (wide * wide));
    let full = (much / 60.0).min(1.5);
    let height = 9.0 + 17.0 * full.min(1.0).sqrt();
    let foot = (1.8 + 2.6 * full.min(1.0).sqrt()) * wide;
    // See `in_smoke` in the shader.
    let drift = wind * height / 3.2 * 0.6;
    let out = Vec3::new(1.0, 0.0, 1.0) * (foot + height * 0.27) * 1.3;
    let top = at + Vec3::new(drift.x, height, drift.y);
    Flames {
        low: at.min(top) - out,
        page: SMOKE,
        high: at.max(top) + out,
        grows: 0.0,
        a: at.extend(height),
        // Smoke is dark over flames, and white where only embers are left.
        b: Vec4::new(full.sqrt() * share, foot, (flames / 40.0).min(1.0) * 0.5, 1.0 - smoothstep(0.05, 0.5, flames / much)),
        c: Vec4::ZERO,
        d: Vec4::ZERO,
        e: Vec4::ZERO,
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
    use world::burns::{Lit, Square};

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
    fn balls_and_flames_take_turns_only_so_often() {
        let of = |page| (0.0, Flames { page, ..Zeroable::zeroed() });
        let mut few = [of(JET), of(JET), of(BALL), of(TRAIL), of(TREE)];
        assert_eq!(runs(&mut few), [(false, 0..2), (true, 2..4), (false, 4..5)]);
        assert!(runs(&mut []).is_empty());
        let mut many: Vec<_> = (0..2000).map(|i| of(if i % 2 == 0 { JET } else { TRAIL })).collect();
        let all = runs(&mut many);
        assert!(all.len() <= CHANGES + 2, "{}", all.len());
        assert_eq!((all[0].1.start, all.last().unwrap().1.end), (0, 2000));
        assert_eq!(many.iter().filter(|one| one.1.page == JET).count(), 1000);
    }

    #[test]
    fn parts_have_all_boxes_in_order() {
        let all = parts(vec![(false, 0..3), (true, 3..4), (false, 4..20)], |_| 1.0, 2.0);
        let whole: Vec<Vec<_>> =
            vec![vec![(false, 0..2)], vec![(false, 2..3), (true, 3..4)], vec![(false, 4..8)], vec![(false, 8..16)], vec![(false, 16..20)]];
        assert_eq!(all, whole);
        assert_eq!(parts(vec![(false, 0..3)], |_| 1.0, 50.0), [[(false, 0..3)]]);
        assert!(parts(Vec::new(), |_| 1.0, 2.0).is_empty());
    }

    #[test]
    fn numbers_for_the_card_fit_the_shaders() {
        assert_eq!((size_of::<Flames>(), size_of::<Burnt>()), (112, 32));
    }
}
