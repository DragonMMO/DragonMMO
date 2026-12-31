//! The whole island in memory, put together from its tiles.

use std::io;
use std::path::Path;

use glam::{DVec3, Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::cave::Cave;
use crate::crag::Crag;
use crate::tile::{DRY, GROUNDS, Ground, HEIGHTS, LEVELS, Object, TILE, Tile};

/// Tiles from west to east, and from north to south.
pub const TILES: usize = 32;
/// Metres from one edge of the map to the other.
pub const SIZE: usize = TILES * TILE;
/// The map reaches from minus this to this. The middle of the map is the origin.
pub const HALF: f32 = SIZE as f32 / 2.0;
/// Heights in a row of the whole map, 1 m apart.
pub const SIDE: usize = SIZE + 1;
/// Squares of ground in a row, 2 m wide.
pub const GROUND_SIDE: usize = SIZE / 2;
/// Water levels in a row, 2 m apart.
pub const LEVEL_SIDE: usize = SIZE / 2 + 1;
/// Metres between the heights that a rock can have above the ground.
const ROCK_STEP: f32 = 1.0 / 500.0;
/// The sea floor beyond the map.
pub const SEABED: f32 = -60.0;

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

pub struct Island {
    pub info: Info,
    /// The bare ground.
    pub heights: Vec<f32>,
    /// How far cliffs and boulders stand above it, in steps of [`ROCK_STEP`].
    rocks: Vec<u16>,
    pub ground: Vec<Ground>,
    pub water: Vec<f32>,
    pub objects: Vec<Object>,
    /// The bounds of each crag and of all of them, and how far the cave reaches from its mouth, squared.
    crag_bounds: Vec<[DVec3; 2]>,
    all_crags: [DVec3; 2],
    cave_reach: f64,
}

impl Island {
    pub fn load(folder: &Path) -> io::Result<Self> {
        let info = crate::read_text(folder.join("island.ron"))?;
        let tiles: Vec<Tile> = (0..TILES * TILES)
            .into_par_iter()
            .map(|i| Tile::load(&Tile::path(&folder.join("tiles"), i % TILES, i / TILES)))
            .collect::<io::Result<_>>()?;
        Ok(Self::join(info, &tiles))
    }

    /// Tiles in rows from west to east, starting in the north.
    pub fn join(info: Info, tiles: &[Tile]) -> Self {
        assert_eq!(tiles.len(), TILES * TILES);
        let gather = |side: usize, step: usize, of: fn(&Tile) -> (&[f32], usize)| {
            let mut all = vec![0.0; side * side];
            all.par_chunks_mut(side).enumerate().for_each(|(z, row)| {
                let line = (z / step).min(TILES - 1);
                for (column, part) in row.chunks_mut(step).enumerate() {
                    // The last sample of a row belongs to the edge of the last tile.
                    let tile = &tiles[line * TILES + column.min(TILES - 1)];
                    let (values, width) = of(tile);
                    let from = (z - line * step) * width + if column == TILES { step } else { 0 };
                    part.copy_from_slice(&values[from..from + part.len()]);
                }
            });
            all
        };
        let heights = gather(SIDE, TILE, |tile| (&tile.heights, HEIGHTS));
        let water = gather(LEVEL_SIDE, TILE / 2, |tile| (&tile.water, LEVELS));
        let mut rocks = vec![0; SIDE * SIDE];
        rocks.par_chunks_mut(SIDE).enumerate().for_each(|(z, row)| {
            let line = (z / TILE).min(TILES - 1);
            for (x, rock) in row.iter_mut().enumerate() {
                let column = (x / TILE).min(TILES - 1);
                let above = tiles[line * TILES + column].rocks[(z - line * TILE) * HEIGHTS + x - column * TILE];
                *rock = (above / ROCK_STEP).round() as u16;
            }
        });
        let mut ground = vec![[0; 8]; GROUND_SIDE * GROUND_SIDE];
        ground.par_chunks_mut(GROUND_SIDE).enumerate().for_each(|(z, row)| {
            for (column, part) in row.chunks_mut(GROUNDS).enumerate() {
                let from = (z % GROUNDS) * GROUNDS;
                let tile = &tiles[z / GROUNDS * TILES + column];
                part.copy_from_slice(&tile.ground[from..from + GROUNDS]);
            }
        });
        let objects = tiles.iter().flat_map(|tile| &tile.objects).copied().collect();
        let crag_bounds: Vec<_> = info.crags.iter().map(Crag::bounds).collect();
        let all_crags = [
            crag_bounds.iter().fold(DVec3::MAX, |low, one| low.min(one[0])),
            crag_bounds.iter().fold(DVec3::MIN, |high, one| high.max(one[1])),
        ];
        let cave_reach = info.cave.reach().powi(2);
        Self { info, heights, rocks, ground, water, objects, crag_bounds, all_crags, cave_reach }
    }

    /// Whether a position is on the map.
    pub fn covers(x: f64, z: f64) -> bool {
        x.abs() <= f64::from(HALF) && z.abs() <= f64::from(HALF)
    }

    /// Height of what one can stand on: the ground, or the rock on it.
    pub fn height(&self, x: f64, z: f64) -> f32 {
        self.height_and_rise(x, z).0
    }

    /// Height of the ground without rocks, on the same triangles that are drawn close to the camera.
    pub fn bare_height(&self, x: f64, z: f64) -> f32 {
        Self::between(x, z, |i| self.heights[i]).0
    }

    /// Height, and the metres it rises per metre east and south.
    pub fn height_and_rise(&self, x: f64, z: f64) -> (f32, [f32; 2]) {
        Self::between(x, z, |i| self.heights[i] + f32::from(self.rocks[i]) * ROCK_STEP)
    }

    /// The height between four points of the map, and how it rises there.
    fn between(x: f64, z: f64, h: impl Fn(usize) -> f32) -> (f32, [f32; 2]) {
        if !Self::covers(x, z) {
            return (SEABED, [0.0; 2]);
        }
        let last = (SIDE - 2) as f64;
        let (gx, gz) = (x + f64::from(HALF), z + f64::from(HALF));
        let (cx, cz) = (gx.floor().clamp(0.0, last), gz.floor().clamp(0.0, last));
        let (u, v) = ((gx - cx) as f32, (gz - cz) as f32);
        let i = cz as usize * SIDE + cx as usize;
        let (east, south) = (h(i + 1), h(i + SIDE));
        // Squares are cut from their south-west to their north-east corner.
        if u + v <= 1.0 {
            let first = h(i);
            let rise = [east - first, south - first];
            (first + rise[0] * u + rise[1] * v, rise)
        } else {
            let corner = h(i + SIDE + 1);
            let rise = [corner - south, corner - east];
            (corner - rise[0] * (1.0 - u) - rise[1] * (1.0 - v), rise)
        }
    }

    pub fn normal(&self, x: f64, z: f64) -> Vec3 {
        let (_, [east, south]) = self.height_and_rise(x, z);
        Vec3::new(-east, 1.0, -south).normalize()
    }

    /// What the ground is made of. Off the map it is sand.
    pub fn ground(&self, x: f64, z: f64) -> Ground {
        if !Self::covers(x, z) {
            return [0, 0, 0, 0, 0, 255, 0, 0];
        }
        let at = |x: f64| (((x + f64::from(HALF)) / 2.0) as usize).min(GROUND_SIDE - 1);
        self.ground[at(z) * GROUND_SIDE + at(x)]
    }

    /// The level of still water at a position, if there is water above the ground.
    pub fn water(&self, x: f64, z: f64) -> Option<f32> {
        self.water_above(x, z, || self.height(x, z))
    }

    /// [`Self::height`] and [`Self::water`] at once.
    pub fn height_and_water(&self, x: f64, z: f64) -> (f32, Option<f32>) {
        let height = self.height(x, z);
        (height, self.water_above(x, z, || height))
    }

    fn water_above(&self, x: f64, z: f64, height: impl FnOnce() -> f32) -> Option<f32> {
        if !Self::covers(x, z) {
            return Some(0.0);
        }
        let at = |x: f64| (((x + f64::from(HALF)) / 2.0).round() as usize).min(LEVEL_SIDE - 1);
        let level = self.water[at(z) * LEVEL_SIDE + at(x)];
        (level > DRY && level > height()).then_some(level)
    }

    /// The crags whose bounds reach over or under a point, and those bounds.
    pub fn crags_at(&self, x: f64, z: f64) -> impl Iterator<Item = (&Crag, &[DVec3; 2])> {
        let over = move |[low, high]: &[DVec3; 2]| x >= low.x && z >= low.z && x <= high.x && z <= high.z;
        // Hardly any place has one.
        let count = if over(&self.all_crags) { self.crag_bounds.len() } else { 0 };
        self.info.crags[..count].iter().zip(&self.crag_bounds).filter(move |(_, bounds)| over(bounds))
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
