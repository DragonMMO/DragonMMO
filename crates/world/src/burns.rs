//! What has burned on the island: the land in squares of half a metre, and trees.
//!
//! A square or a tree only knows when it caught fire. How high its flames are, how black it is and when
//! its last ember goes out all follow from that. So each one changes once, whoever draws it can work out
//! the rest, and a fire costs nothing while it burns.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};

use crate::island::HALF;

/// Metres from side to side of a square.
pub const SQUARE: f32 = 0.5;
/// Squares in a row of the whole world. Numbers of 32 bits just have room for all.
pub const ROW: usize = (HALF * 2.0 / SQUARE) as usize;
/// Squares in a row of a page. Only pages in which something burned exist.
pub const PAGE: usize = 64;
/// Pages in a row of the whole world.
pub const PAGES: usize = ROW / PAGE;
/// Ticks in which the time of a square goes one on.
pub const BEAT: u64 = 8;
/// So many beats, and it begins again.
pub const BEATS: u64 = 4094;
/// The beat of what burned so long ago that nothing glows any more.
pub const LONG_AGO: u16 = 4095;
/// Ticks until everything about a fire is cold.
const COLD: u64 = 120 * 60;
/// The most heat that a square can have.
pub const HOTTEST: u8 = 7;

/// A square of land by its number: rows from west to east, and those from north to south.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Square(pub u32);

impl Square {
    pub fn at(x: f64, z: f64) -> Option<Self> {
        let [x, z] = [x, z].map(|x| ((x + f64::from(HALF)) / f64::from(SQUARE)).floor());
        let inside = |x: f64| (0.0..ROW as f64).contains(&x);
        (inside(x) && inside(z)).then(|| Self(z as u32 * ROW as u32 + x as u32))
    }

    /// Its middle, as x and z.
    pub fn middle(self) -> [f64; 2] {
        let row = ROW as u32;
        [self.0 % row, self.0 / row].map(|i| (f64::from(i) + 0.5) * f64::from(SQUARE) - f64::from(HALF))
    }

    /// The one so many squares to the east and to the south.
    pub fn beside(self, east: i32, south: i32) -> Option<Self> {
        let row = ROW as i64;
        let (x, z) = (i64::from(self.0) % row + i64::from(east), i64::from(self.0) / row + i64::from(south));
        ((0..row).contains(&x) && (0..row).contains(&z)).then(|| Self((z * row + x) as u32))
    }

    /// The page that it is on, and its place there.
    fn page(self) -> (u32, usize) {
        let (x, z) = (self.0 as usize % ROW, self.0 as usize / ROW);
        ((z / PAGE * PAGES + x / PAGE) as u32, z % PAGE * PAGE + x % PAGE)
    }
}

/// What is known about a square, in 16 bits: the beat in which it caught fire, or 0 if it never did, then
/// three bits for its heat, and one if it had burned before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
#[repr(transparent)]
pub struct Mark(pub u16);

impl Mark {
    fn new(tick: u64, heat: u8, again: bool) -> Self {
        Self(((tick / BEAT % BEATS) as u16 + 1) | (u16::from(heat.min(HOTTEST)) << 12) | (u16::from(again) << 15))
    }

    pub fn burned(self) -> bool {
        self.0 != 0
    }

    pub fn heat(self) -> u8 {
        (self.0 >> 12) as u8 & HOTTEST
    }

    /// Seconds since it caught fire, or nothing if that is long ago or never was.
    pub fn age(self, tick: u64) -> Option<f32> {
        let beat = self.0 & 4095;
        if beat == 0 || beat == LONG_AGO {
            return None;
        }
        let beats = (tick / BEAT % BEATS + BEATS + 1 - u64::from(beat)) % BEATS;
        // Whoever looks a moment behind the world sees what is only about to burn.
        let beats = if beats > BEATS - 4 { 0 } else { beats };
        Some((beats * BEAT) as f32 / 60.0)
    }
}

/// Says when something last changed. Two of them are never the same, whatever they belong to.
#[derive(Clone, Copy, Debug)]
pub struct Stamp(pub u64);

impl Stamp {
    fn new() -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        Self(LAST.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

impl PartialEq for Stamp {
    /// It is no part of what is true about the world.
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// A part of the land with [`PAGE`] by [`PAGE`] squares.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub marks: Vec<Mark>,
    /// The tick in which something here caught fire for the last time, or nothing if all of it is cold.
    pub last: Option<u64>,
    pub changed: Stamp,
}

/// A tree that burns or did. The fire goes out from one place in its crown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tree {
    /// The tick in which it caught fire, or nothing if it is cold by now.
    pub lit: Option<u64>,
    /// Where, in metres from the foot of the trunk.
    pub at: Vec3,
    /// How far from there it burns, in metres.
    pub reach: f32,
    /// How far from there it had burned before.
    pub gone: f32,
}

/// Metres in a second that fire goes through a crown. The shaders get it from here.
pub const PACE: f32 = 2.6;

impl Tree {
    /// How far the fire has to go to a place. It climbs fast, and hardly goes down.
    pub fn far(&self, p: Vec3) -> f32 {
        let way = p - self.at;
        Vec3::new(way.x, way.y * if way.y > 0.0 { 0.6 } else { 1.5 }, way.z).length()
    }

    /// The tree after something burning touched it at a place, or nothing if that changes nothing.
    pub fn lit(old: Option<&Self>, at: Vec3, height: f32, tick: u64) -> Option<Self> {
        let Some(old) = old else { return Some(Self { lit: Some(tick), at, reach: 5.0 + 0.35 * height, gone: 0.0 }) };
        let reach = (old.far(at) + 4.0).min(height * 1.2);
        if reach < old.reach + 1.5 {
            return None;
        }
        // If the fire had stopped, it goes on from there.
        let burned = |lit: u64| tick.saturating_sub(lit) as f32 / 60.0 * PACE;
        if old.lit.is_some_and(|lit| burned(lit) < old.reach) {
            return Some(Self { reach, ..old.clone() });
        }
        Some(Self { lit: Some(tick.saturating_sub((old.reach / PACE * 60.0) as u64)), reach, gone: old.reach, ..old.clone() })
    }
}

/// What caught fire in a tick.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lit {
    /// Squares of land, and how hot they burn, from 1 to [`HOTTEST`].
    pub land: Vec<(Square, u8)>,
    /// Trees by their number, see [`crate::island::Island::object`].
    pub trees: Vec<(u32, Tree)>,
}

/// Everything that has burned.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Written", into = "Written")]
pub struct Burns {
    pages: BTreeMap<u32, Page>,
    trees: BTreeMap<u32, Tree>,
    trees_changed: Option<Stamp>,
}

impl Burns {
    /// Adds what caught fire in a tick. Call it for every tick, because old fires get cold with time.
    pub fn follow(&mut self, lit: &Lit, tick: u64) {
        for &(square, heat) in &lit.land {
            self.light(square, heat, tick);
        }
        for (number, tree) in &lit.trees {
            self.light_tree(*number, tree.clone());
        }
        self.cool(tick);
    }

    pub fn light(&mut self, square: Square, heat: u8, tick: u64) {
        let (page, at) = square.page();
        let new = || Page { marks: vec![Mark::default(); PAGE * PAGE], last: None, changed: Stamp::new() };
        let page = self.pages.entry(page).or_insert_with(new);
        // What is black stays as black.
        let old = page.marks[at];
        page.marks[at] = Mark::new(tick, heat.max(old.heat()), old.burned());
        page.last = Some(tick);
        page.changed = Stamp::new();
    }

    pub fn light_tree(&mut self, number: u32, tree: Tree) {
        self.trees.insert(number, tree);
        self.trees_changed = Some(Stamp::new());
    }

    /// Lets old fires get cold.
    pub fn cool(&mut self, tick: u64) {
        if !tick.is_multiple_of(60) {
            return;
        }
        let cold = |last: &Option<u64>| last.is_some_and(|last| tick.saturating_sub(last) > COLD);
        // Each page once in a minute, also if it still burns elsewhere. Its beats must not begin again.
        let turn = |number: &u32| (tick / 60 + u64::from(*number)).is_multiple_of(60);
        for (_, page) in self.pages.iter_mut().filter(|(number, page)| page.last.is_some() && turn(number)) {
            for mark in page.marks.iter_mut().filter(|mark| mark.age(tick).is_some_and(|age| age > COLD as f32 / 60.0)) {
                mark.0 |= LONG_AGO;
            }
            page.last = page.last.filter(|last| !cold(&Some(*last)));
            page.changed = Stamp::new();
        }
        for tree in self.trees.values_mut().filter(|tree| cold(&tree.lit)) {
            tree.lit = None;
            self.trees_changed = Some(Stamp::new());
        }
    }

    pub fn mark(&self, square: Square) -> Mark {
        let (page, at) = square.page();
        self.pages.get(&page).map_or(Mark::default(), |page| page.marks[at])
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.trees.is_empty()
    }

    /// All pages by their number: rows from west to east, and those from north to south.
    pub fn pages(&self) -> impl Iterator<Item = (u32, &Page)> {
        self.pages.iter().map(|(number, page)| (*number, page))
    }

    pub fn page(&self, number: u32) -> Option<&Page> {
        self.pages.get(&number)
    }

    pub fn tree(&self, number: u32) -> Option<&Tree> {
        self.trees.get(&number)
    }

    /// Trees by their number, and when one of them changed for the last time.
    pub fn trees(&self) -> (&BTreeMap<u32, Tree>, Option<Stamp>) {
        (&self.trees, self.trees_changed)
    }

    /// Whether something burns within some metres of a place, for whoever wants to warm themself or run.
    pub fn burning(&self, p: DVec3, reach: f32, tick: u64) -> bool {
        let steps = (reach / SQUARE).ceil() as i32;
        let Some(middle) = Square::at(p.x, p.z) else { return false };
        let inside = |x: i32, z: i32| (x * x + z * z) as f32 * SQUARE * SQUARE <= reach * reach;
        let hot = |square: Square| self.mark(square).age(tick).is_some_and(|age| age < 5.0);
        (-steps..=steps).any(|z| (-steps..=steps).any(|x| inside(x, z) && middle.beside(x, z).is_some_and(hot)))
    }
}

/// Marks in a row that are equal: how many, and what they are.
type Runs = Vec<(u16, u16)>;

/// How [`Burns`] are written down: equal squares in a row are counted, and pages that are cold need little.
#[derive(Serialize, Deserialize)]
struct Written {
    pages: Vec<(u32, Option<u64>, Runs)>,
    trees: BTreeMap<u32, Tree>,
}

impl From<Burns> for Written {
    fn from(burns: Burns) -> Self {
        let runs = |page: &Page| page.marks.chunk_by(|a, b| a == b).map(|run| (run.len() as u16, run[0].0)).collect();
        let pages = burns.pages.iter().map(|(number, page)| (*number, page.last, runs(page))).collect();
        Self { pages, trees: burns.trees }
    }
}

impl From<Written> for Burns {
    fn from(written: Written) -> Self {
        let page = |(number, last, runs): (u32, Option<u64>, Vec<(u16, u16)>)| {
            let mut marks: Vec<Mark> = runs.into_iter().flat_map(|(count, mark)| std::iter::repeat_n(Mark(mark), count.into())).collect();
            marks.resize(PAGE * PAGE, Mark::default());
            (number, Page { marks, last, changed: Stamp::new() })
        };
        let trees_changed = (!written.trees.is_empty()).then(Stamp::new);
        Self { pages: written.pages.into_iter().map(page).collect(), trees: written.trees, trees_changed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_is_where_it_says() {
        for (x, z) in [(0.0, 0.0), (980.3, -860.7), (-4095.9, 4095.9), (-16_383.9, 16_383.9)] {
            let square = Square::at(x, z).unwrap();
            let [i, j] = square.middle();
            assert!((i - x).abs() <= 0.25 && (j - z).abs() <= 0.25, "{x} {z} is not {i} {j}");
            assert_eq!(Square::at(i, j), Some(square));
        }
        assert_eq!(Square::at(16_384.5, 0.0), None);
        let [first, last] = [-16_383.9, 16_383.9].map(|x| Square::at(x, x).unwrap());
        assert_eq!((first.beside(-1, 0), first.beside(1, 1)), (None, Square::at(-16_383.4, -16_383.4)));
        assert_eq!((last.beside(0, 1), last.beside(-1, -1)), (None, Square::at(16_383.4, 16_383.4)));
    }

    #[test]
    fn a_mark_knows_its_age_also_when_the_beats_begin_again() {
        for tick in [0, 100, BEAT * BEATS - 3, BEAT * BEATS * 5 + 77] {
            let mark = Mark::new(tick, 5, false);
            assert!(mark.burned() && mark.heat() == 5);
            for later in [0, 60, 600, COLD] {
                let age = mark.age(tick + later).unwrap();
                assert!((age - later as f32 / 60.0).abs() <= BEAT as f32 / 60.0, "{age} after {later} ticks");
            }
        }
        assert_eq!(Mark::default().age(99), None);
    }

    fn some(tick: u64) -> Burns {
        let mut burns = Burns::default();
        let middle = Square::at(980.0, 860.0).unwrap();
        let land = (0..300).filter_map(|i| Some((middle.beside(i % 80, i / 3)?, (i % 7 + 1) as u8))).collect();
        let tree = Tree { lit: Some(tick), at: Vec3::new(1.0, 9.0, -2.0), reach: 8.0, gone: 0.0 };
        burns.follow(&Lit { land, trees: vec![(77, tree)] }, tick);
        burns
    }

    #[test]
    fn burns_survive_as_bytes_and_stay_small() {
        let burns = some(5000);
        let bytes = postcard::to_stdvec(&burns).unwrap();
        assert!(bytes.len() < 4000, "{} bytes", bytes.len());
        assert_eq!(postcard::from_bytes::<Burns>(&bytes).unwrap(), burns);
    }

    #[test]
    fn a_fire_gets_cold_and_leaves_its_mark() {
        let mut burns = some(0);
        let square = Square::at(980.0, 860.0).unwrap();
        assert!(burns.burning(DVec3::new(978.0, 7.0, 860.0), 3.0, 60));
        for tick in 1..COLD + 3660 {
            burns.follow(&Lit::default(), tick);
        }
        assert!(burns.mark(square).burned() && burns.mark(square).age(COLD + 3660).is_none());
        assert!(!burns.burning(DVec3::new(978.0, 7.0, 860.0), 3.0, COLD + 3660));
        assert_eq!(burns.tree(77).unwrap().lit, None);
        // What burned before is known to have done so.
        burns.follow(&Lit { land: vec![(square, 3)], trees: Vec::new() }, 99_000);
        assert_eq!(burns.mark(square).0 >> 15, 1);
    }
}
