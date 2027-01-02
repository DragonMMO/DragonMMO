//! The land of the whole world: what is where, and how high it is.

use std::io;
use std::path::Path;

use glam::{DVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::cave::Cave;
use crate::crag::Crag;
use crate::tile::{At, DRY, GROUNDS, Ground, HEIGHTS, LEVELS, Object, ROCK_STEP, TILE, Tile};
use crate::tiles::{self, Known, TILES, Tiles};

/// The world reaches from minus this to this. Its middle is the origin.
pub const HALF: f32 = tiles::HALF as f32;
/// The sea floor where there are no tiles.
pub const SEABED: f32 = -60.0;
/// Room for the numbers of the trees and rocks in a tile.
pub const MOST_OBJECTS: u32 = 4096;

/// What `island.ron` says about the island besides its tiles.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Info {
    pub name: String,
    pub seed: u32,
    pub cave: Cave,
    pub crags: Vec<Crag>,
    pub lookout: Lookout,
    pub lake: Lake,
    pub rivers: Vec<River>,
    pub places: Vec<Place>,
    /// Regions with red rock instead of grey.
    #[serde(default)]
    pub warm: Vec<Warm>,
}

/// A region as an ellipse, whose rock turns from grey to red towards its middle.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Warm {
    pub middle: [f32; 2],
    pub size: [f32; 2],
}

impl Warm {
    /// From 0 outside to 1 inside, with a wavy edge.
    pub fn at(&self, p: Vec2) -> f32 {
        let wave = |seed| crate::noise::layered(p.as_dvec2() / 700.0, 3, seed) * 260.0;
        let q = (p + Vec2::new(wave(17), wave(67)) - Vec2::from(self.middle)) / Vec2::from(self.size);
        dragon_core::smoothstep(1.12, 0.62, q.length())
    }
}

/// A place from which the land looks like one certain picture.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lookout {
    pub eye: DVec3,
    /// In radians: 0 looks north, and more turns to the right.
    pub yaw: f32,
    /// In radians. Less than 0 looks down.
    pub pitch: f32,
    /// The hour when the light is right.
    pub hour: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lake {
    pub middle: [f32; 2],
    /// Half its size from west to east and from north to south, with some room.
    pub size: [f32; 2],
    pub level: f32,
}

/// A river or stream from its spring down to where it ends.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct River {
    /// East, water level, south, and width.
    pub line: Vec<[f32; 4]>,
}

/// Somewhere worth a name.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub at: [f32; 3],
}

/// The parts of rivers that could be at a place, by tile: which river, and which part of its line.
type Near = std::collections::HashMap<(i32, i32), Vec<(u32, u32)>>;

pub struct Island {
    pub info: Info,
    pub tiles: Tiles,
    /// The bounds of each crag and of all of them, and how far the cave reaches from its mouth, squared.
    crag_bounds: Vec<[DVec3; 2]>,
    all_crags: [DVec3; 2],
    cave_reach: f64,
    pub(crate) river_parts: Near,
}

/// The tile that so many samples from the middle of the world are in, of which one has `side` in a row, and the
/// place there.
fn part(sample: i32, side: usize) -> (i32, usize) {
    (sample.div_euclid(side as i32), sample.rem_euclid(side as i32) as usize)
}

impl Island {
    pub fn load(folder: &Path) -> io::Result<Self> {
        Ok(Self::with(crate::read_text(folder.join("island.ron"))?, Tiles::open(&folder.join("tiles"))?))
    }

    pub fn with(info: Info, tiles: Tiles) -> Self {
        let crag_bounds: Vec<_> = info.crags.iter().map(Crag::bounds).collect();
        let all_crags = [
            crag_bounds.iter().fold(DVec3::MAX, |low, one| low.min(one[0])),
            crag_bounds.iter().fold(DVec3::MIN, |high, one| high.max(one[1])),
        ];
        let cave_reach = info.cave.reach().powi(2);
        let river_parts = river_parts(&info.rivers);
        Self { info, tiles, crag_bounds, all_crags, cave_reach, river_parts }
    }

    /// Whether there is land at a position, or sea floor that is more than the usual one.
    pub fn covers(&self, x: f64, z: f64) -> bool {
        let at = |x: f64| (x / TILE as f64).floor() as i32;
        self.tiles.about(At::new(0, at(x), at(z))).is_some()
    }

    /// Height of what one can stand on: the ground, or the rock on it.
    pub fn height(&self, x: f64, z: f64) -> f32 {
        self.height_and_rise(x, z).0
    }

    /// Height of the ground without rocks, on the same triangles that are drawn close to the camera.
    pub fn bare_height(&self, x: f64, z: f64) -> f32 {
        between(self, x, z, |tile, i| tile.heights.get(i)).0
    }

    /// Height, and the metres it rises per metre east and south.
    pub fn height_and_rise(&self, x: f64, z: f64) -> (f32, [f32; 2]) {
        height_and_rise(self, x, z)
    }

    pub fn normal(&self, x: f64, z: f64) -> Vec3 {
        upright(self.height_and_rise(x, z).1)
    }

    /// What the ground is made of. Where there are no tiles it is sand.
    pub fn ground(&self, x: f64, z: f64) -> Ground {
        let at = |x: f64| part((x / 2.0).floor() as i32, GROUNDS);
        let ((column, i), (row, j)) = (at(x), at(z));
        self.see(column, row, |tile| tile.map_or([0, 0, 0, 0, 0, 255, 0, 0], |tile| tile.ground[j * GROUNDS + i]))
    }

    /// The level of still water at a position, if there is water above the ground.
    pub fn water(&self, x: f64, z: f64) -> Option<f32> {
        covers(self.level(x, z), || self.height(x, z))
    }

    /// [`Self::height`] and [`Self::water`] at once.
    pub fn height_and_water(&self, x: f64, z: f64) -> (f32, Option<f32>) {
        let height = self.height(x, z);
        (height, covers(self.level(x, z), || height))
    }

    /// The level of the water at the nearest sample of the map, or [`DRY`].
    pub fn level(&self, x: f64, z: f64) -> f32 {
        level(self, x, z)
    }

    /// The number of a tree or rock: its tile, and its place there.
    pub fn number(at: At, place: usize) -> u32 {
        let [column, row] = [at.column, at.row].map(|i| (i32::from(i) + TILES as i32 / 2) as u32);
        (row * TILES as u32 + column) * MOST_OBJECTS + place as u32
    }

    /// The tile that has a tree or rock, and its place there.
    pub fn holder(number: u32) -> (At, usize) {
        let tile = number / MOST_OBJECTS;
        let at = |i: u32| i as i32 - TILES as i32 / 2;
        (At::new(0, at(tile % TILES as u32), at(tile / TILES as u32)), (number % MOST_OBJECTS) as usize)
    }

    /// A tree or rock by its number.
    pub fn object(&self, number: u32) -> Option<Object> {
        let (at, place) = Self::holder(number);
        self.tiles.look(at)?.as_ref()?.objects.get(place).copied()
    }

    /// All trees and rocks of the world with their numbers. This reads every tile, so it is for tools and tests.
    pub fn objects(&self) -> impl Iterator<Item = (u32, Object)> {
        let tiles = self.tiles.known().iter().filter(|known| known.at.scale == 0 && known.objects > 0);
        tiles.flat_map(|known| {
            let objects = self.tiles.get(known.at).map_or(Vec::new(), |tile| tile.objects.clone());
            objects.into_iter().enumerate().map(|(i, object)| (Self::number(known.at, i), object))
        })
    }

    /// The lowest and the highest ground in a square of 64 m, counted from the middle of the world, if it has land.
    pub fn range(&self, x: i32, z: i32) -> Option<[f32; 2]> {
        let side = crate::tile::RANGES;
        let ((column, i), (row, j)) = (part(x, side), part(z, side));
        let known: &Known = self.tiles.about(At::new(0, column, row))?;
        known.ranges.get(j * side + i).copied()
    }

    /// The crags whose bounds reach over or under a point, and those bounds.
    pub fn crags_at(&self, x: f64, z: f64) -> impl Iterator<Item = (&Crag, &[DVec3; 2])> {
        let over = move |[low, high]: &[DVec3; 2]| x >= low.x && z >= low.z && x <= high.x && z <= high.z;
        // Hardly any place has one.
        let count = if over(&self.all_crags) { self.crag_bounds.len() } else { 0 };
        self.info.crags[..count].iter().zip(&self.crag_bounds).filter(move |(_, bounds)| over(bounds))
    }

    /// Whether the bounds of any crag reach over or under a box.
    pub fn has_crags(&self, [low, high]: [DVec3; 2]) -> bool {
        let over = |[from, to]: &[DVec3; 2]| high.x >= from.x && high.z >= from.z && low.x <= to.x && low.z <= to.z;
        over(&self.all_crags) && self.crag_bounds.iter().any(over)
    }

    /// Whether a point is in the air of the cave.
    pub fn in_cave(&self, p: DVec3) -> bool {
        let cave = &self.info.cave;
        p.distance_squared(cave.mouth) < self.cave_reach && cave.air(p) < 0.0
    }

    /// The height of what one would land on below a point, which is the floor of the cave there.
    pub fn floor(&self, p: DVec3) -> f64 {
        if self.in_cave(p) {
            return self.info.cave.floor(p);
        }
        self.floor_above(p, self.height(p.x, p.z))
    }

    /// The same outside of the cave, for whoever knows the [`Self::height`] there.
    pub fn floor_above(&self, p: DVec3, height: f32) -> f64 {
        let crags = self.crags_at(p.x, p.z).filter_map(|(crag, _)| crag.floor(p));
        crags.fold(f64::from(height), f64::max)
    }

    /// Whether the ground is between two points. Crags and trees don't count.
    pub fn hides(&self, from: DVec3, to: DVec3) -> bool {
        let steps = (from.distance(to) / 12.0).ceil().clamp(2.0, 96.0) as u32;
        let mut between = (1..steps).map(|i| from.lerp(to, f64::from(i) / f64::from(steps)));
        between.any(|p| p.y < f64::from(self.height(p.x, p.z)) && !self.in_cave(p))
    }

    pub fn place(&self, name: &str) -> Option<DVec3> {
        let place = self.info.places.iter().find(|place| place.name == name)?;
        Some(Vec3::from(place.at).as_dvec3())
    }
}

/// Somebody who can look at the tiles of scale 0.
pub(crate) trait Sees {
    /// Asks the tile at a place, or nothing where there is only the sea. This waits for it.
    fn see<R>(&self, column: i32, row: i32, what: impl FnOnce(Option<&Tile>) -> R) -> R;
}

impl Sees for Island {
    #[inline]
    fn see<R>(&self, column: i32, row: i32, what: impl FnOnce(Option<&Tile>) -> R) -> R {
        let look = self.tiles.look(At::new(0, column, row));
        what(look.as_ref().and_then(|look| look.as_deref()))
    }
}

/// See [`Island::height_and_rise`].
#[inline]
pub(crate) fn height_and_rise(tiles: &impl Sees, x: f64, z: f64) -> (f32, [f32; 2]) {
    between(tiles, x, z, |tile, i| {
        let ground = tile.heights.get(i);
        tile.rocks.get(i).map_or(ground, |rock| ground + f32::from(*rock) * ROCK_STEP)
    })
}

/// The height between four points of the map, and how it rises there.
#[inline]
fn between(tiles: &impl Sees, x: f64, z: f64, h: impl Fn(&Tile, usize) -> f32) -> (f32, [f32; 2]) {
    const AROUND: [(usize, usize); 4] = [(0, 0), (1, 0), (0, 1), (1, 1)];
    let (cx, cz) = (x.floor(), z.floor());
    let ((column, i), (row, j)) = (part(cx as i32, TILE), part(cz as i32, TILE));
    let here = |tile: Option<&Tile>| tile.map(|tile| AROUND.map(|(east, south)| h(tile, (j + south) * HEIGHTS + i + east)));
    let Some(mut four) = tiles.see(column, row, here) else { return (SEABED, [0.0; 2]) };
    if i + 1 == TILE || j + 1 == TILE {
        // Each tile rounds its heights in its own way, so those on an edge come from the tile that begins there.
        for (height, (east, south)) in four.iter_mut().zip(AROUND) {
            let (over, under) = ((i + east) / TILE, (j + south) / TILE);
            if over + under > 0 {
                let there = (j + south) % TILE * HEIGHTS + (i + east) % TILE;
                *height = tiles.see(column + over as i32, row + under as i32, |next| next.map_or(*height, |next| h(next, there)));
            }
        }
    }
    let [first, east, south, corner] = four;
    let (u, v) = ((x - cx) as f32, (z - cz) as f32);
    // Squares are cut from their south-west to their north-east corner.
    if u + v <= 1.0 {
        let rise = [east - first, south - first];
        (first + rise[0] * u + rise[1] * v, rise)
    } else {
        let rise = [corner - south, corner - east];
        (corner - rise[0] * (1.0 - u) - rise[1] * (1.0 - v), rise)
    }
}

/// The normal of land that rises so many metres per metre east and south.
pub fn upright([east, south]: [f32; 2]) -> Vec3 {
    Vec3::new(-east, 1.0, -south).normalize()
}

/// See [`Island::level`].
#[inline]
pub(crate) fn level(tiles: &impl Sees, x: f64, z: f64) -> f32 {
    let at = |x: f64| part((x / 2.0 + 0.5).floor() as i32, TILE / 2);
    let ((column, i), (row, j)) = (at(x), at(z));
    tiles.see(column, row, |tile| tile.map_or(0.0, |tile| tile.water.get(j * LEVELS + i).copied().unwrap_or(DRY)))
}

/// A level of water, if it is above the ground.
#[inline]
pub(crate) fn covers(level: f32, height: impl FnOnce() -> f32) -> Option<f32> {
    (level > DRY && level > height()).then_some(level)
}

/// Sorts the parts of rivers by the tiles where somebody could be in their water.
fn river_parts(rivers: &[River]) -> Near {
    // As far as the widest one reaches, or a wide one farther away could be taken for the nearest.
    let widest = rivers.iter().flat_map(|river| &river.line).map(|point| point[3]).fold(0.0, f32::max);
    let room = widest / 2.0 + crate::fresh::BEYOND + 1.0;
    let mut near = Near::new();
    for (river, which) in rivers.iter().zip(0..) {
        for (part, i) in river.line.windows(2).zip(0..) {
            let around = |k: usize| {
                let [a, b] = [part[0][k], part[1][k]];
                let at = |x: f32| (x / TILE as f32).floor() as i32;
                at(a.min(b) - room)..=at(a.max(b) + room)
            };
            for row in around(2) {
                for column in around(0) {
                    near.entry((column, row)).or_default().push((which, i));
                }
            }
        }
    }
    near
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_lead_back_to_their_tile() {
        for (column, row, place) in [(0, 0, 0), (-16, 15, 1856), (63, -64, 4095)] {
            let at = At::new(0, column, row);
            assert_eq!(Island::holder(Island::number(at, place)), (at, place));
        }
    }

    /// Two tiles beside each other, whose heights on the edge are rounded differently, and nothing around them.
    #[test]
    fn there_are_no_steps_between_tiles() {
        let land = |x: f64, z: f64| ((x * 0.07).sin() * 20.0 + (z * 0.05).cos() * 14.0) as f32 + if x > 0.0 { x as f32 * 3.0 } else { 0.0 };
        let tile = |column: i32| {
            let at = At::new(0, column, 0);
            let height = |i: usize| land(f64::from(at.corner()[0]) + (i % HEIGHTS) as f64, (i / HEIGHTS) as f64);
            let heights: Vec<f32> = (0..HEIGHTS * HEIGHTS).map(height).collect();
            let known = Known { at, objects: 0, ranges: vec![[0.0; 2]; 16] };
            (known, Tile { heights: crate::tile::Levels::new(&heights), ..Tile::default() })
        };
        let cave = Cave { mouth: DVec3::new(1e4, 0.0, 0.0), out: Vec3::X, seed: 0, rooms: Vec::new() };
        let lookout = Lookout { eye: DVec3::ZERO, yaw: 0.0, pitch: 0.0, hour: 0.0 };
        let info = Info {
            name: String::new(),
            seed: 0,
            cave,
            crags: Vec::new(),
            lookout,
            lake: Lake { middle: [0.0; 2], size: [0.0; 2], level: 0.0 },
            rivers: Vec::new(),
            places: Vec::new(),
            warm: Vec::new(),
        };
        let island = Island::with(info, Tiles::held(vec![tile(-1), tile(0)]));
        for i in 0..2000 {
            let (x, z) = (f64::from(i % 40) * 0.05 - 1.0, 3.0 + f64::from(i) * 0.11);
            let there = island.height(x, z);
            assert!((there - land(x, z)).abs() < 0.6, "{there} at {x} {z}");
            assert!((island.height(x + 1e-7, z) - there).abs() < 1e-3, "a step at {x} {z}");
        }
        assert_eq!((island.height(400.0, 10.0), island.water(400.0, 10.0)), (SEABED, Some(0.0)));
    }
}
