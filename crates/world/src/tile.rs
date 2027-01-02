//! The land is cut into square tiles, which load one by one. A tile holds a height map, ground materials, water and
//! placed objects.
//!
//! There are tiles at several scales. Those of scale 0 have a height for each metre, and all that the simulation
//! needs. Each scale above has half as many in the same distance, for the land far away, and tiles that are twice
//! as wide.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use bytemuck::{Pod, Zeroable};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use serde::{Deserialize, Serialize};

use crate::trunks::Grove;

/// Metres from side to side at scale 0.
pub const TILE: usize = 256;
pub const SCALES: usize = 5;
/// Heights in a row, 1 m apart. Neighbours share their edges.
pub const HEIGHTS: usize = TILE + 1;
/// Squares of ground in a row, 2 m wide.
pub const GROUNDS: usize = TILE / 2;
/// Water levels in a row, 2 m apart. Neighbours share their edges.
pub const LEVELS: usize = TILE / 2 + 1;
/// Squares in a row of [`Tile::woods`], 4 m wide.
pub const WOODS: usize = TILE / 4;
/// Squares in a row whose lowest and highest ground is in the list of tiles, 64 m wide.
pub const RANGES: usize = 4;
/// The level where there is no water.
pub const DRY: f32 = -1000.0;
/// Metres between the heights that a rock can have above the ground.
pub const ROCK_STEP: f32 = 1.0 / 500.0;
/// The scale whose tiles list the trees and rocks that one still sees from far away, and the one whose tiles list
/// the rest.
pub const LARGE: u8 = 2;
pub const SMALL: u8 = 1;

const SIGNATURE: [u8; 8] = *b"DRGTILE\x03";

/// Which tile it is. The one at 0, 0 begins in the middle of the world, and goes to the east and to the south.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct At {
    pub scale: u8,
    pub row: i16,
    pub column: i16,
}

impl At {
    pub fn new(scale: u8, column: i32, row: i32) -> Self {
        Self { scale, row: row as i16, column: column as i16 }
    }

    /// Metres from side to side.
    pub fn side(self) -> i32 {
        (TILE as i32) << self.scale
    }

    /// Its north-western corner, in metres to the east and south.
    pub fn corner(self) -> [i32; 2] {
        [self.column, self.row].map(|i| i32::from(i) * self.side())
    }

    pub fn path(self, folder: &Path) -> PathBuf {
        folder.join(self.scale.to_string()).join(format!("{:+04}_{:+04}.tile", self.column, self.row))
    }
}

/// What the ground is made of. The order is that of the shares in [`Ground`].
pub use defs::GroundKind as Material;

pub const MATERIALS: usize = Material::ALL.len();

/// Shares of each [`Material`]. They add up to about 255.
pub type Ground = [u8; MATERIALS];

/// A tree or a rock.
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Object {
    /// Metres from the middle of the world.
    pub position: [f32; 3],
    /// Turn around the upright axis, in radians.
    pub yaw: f32,
    pub scale: f32,
    /// How far it leans, as x and z of its upright axis.
    pub lean: [f32; 2],
    /// Its place in the list of [`crate::nature::Nature::objects`].
    pub kind: u16,
    /// Picks one of the model's variants.
    pub luck: u16,
}

/// Many heights: the lowest one, metres in a step, and the steps of each.
#[derive(Clone, Debug, PartialEq)]
pub struct Levels {
    low: f32,
    step: f32,
    steps: Vec<u16>,
}

impl Levels {
    pub fn new(levels: &[f32]) -> Self {
        Self::rough(levels, 1e-6)
    }

    /// The same with steps that are at least so many metres, which takes less room in files.
    pub fn rough(levels: &[f32], step: f32) -> Self {
        let low = levels.iter().copied().fold(f32::MAX, f32::min);
        let high = levels.iter().copied().fold(f32::MIN, f32::max);
        let step = ((high - low) / 65535.0).max(step);
        Self { low, step, steps: levels.iter().map(|&level| ((level - low) / step).round() as u16).collect() }
    }

    pub fn get(&self, i: usize) -> f32 {
        self.low + f32::from(self.steps[i]) * self.step
    }

    pub fn iter(&self) -> impl Iterator<Item = f32> {
        self.steps.iter().map(|&steps| self.low + f32::from(steps) * self.step)
    }
}

/// How much leaves cover the sky, their height in steps of 64 m / 255, how warm the rock is, and how much a place is
/// a hollow, where 128 is even.
pub type Woods = [u8; 4];

#[derive(Debug, Default)]
pub struct Tile {
    /// The bare ground.
    pub heights: Levels,
    /// How far cliffs and boulders stand above it, in steps of [`ROCK_STEP`]. Nothing if there are none.
    pub rocks: Vec<u16>,
    pub ground: Vec<Ground>,
    /// Nothing if it is all dry. Only at scale 0.
    pub water: Vec<f32>,
    /// x and z of the normal of each square of the height map, in steps of 1 / 127. At scale 0 they follow from the
    /// heights, and there are none here.
    pub slopes: Vec<[i8; 2]>,
    pub woods: Vec<Woods>,
    /// At scale 0 all trees and rocks, and at [`FAR`] those that one sees from far away.
    pub objects: Vec<Object>,
    /// Their numbers, see [`crate::island::Island::object`]. Only at the scales [`LARGE`] and [`SMALL`].
    pub numbers: Vec<u32>,
    /// The trees sorted for whoever flies there.
    pub(crate) grove: OnceLock<Grove>,
}

impl Default for Levels {
    fn default() -> Self {
        Self { low: 0.0, step: 1.0, steps: Vec::new() }
    }
}

impl Tile {
    /// Bytes in memory, about.
    pub fn size(&self) -> usize {
        let small = self.heights.steps.len() * 2 + self.rocks.len() * 2 + self.water.len() * 4 + self.slopes.len() * 2;
        small + size_of_val(&self.ground[..]) + self.woods.len() * 4 + size_of_val(&self.objects[..]) + self.numbers.len() * 4
    }

    /// The highest ground, rock or water in each square that is so many metres wide. Only at scale 0.
    pub(crate) fn tops(&self, side: usize) -> Vec<f32> {
        let row = TILE / side;
        let mut tops = vec![f32::MIN; row * row];
        // Squares share the points on their edges. The level of water is that of the nearest point.
        let mut raise = |x: usize, z: usize, high: f32| {
            let squares = |x: usize| x.saturating_sub(2) / side..=((x + 2) / side).min(row - 1);
            for top in squares(z).flat_map(|z| squares(x).map(move |x| z * row + x)) {
                tops[top] = tops[top].max(high);
            }
        };
        for i in 0..HEIGHTS * HEIGHTS {
            let rock = self.rocks.get(i).map_or(0.0, |rock| f32::from(*rock) * ROCK_STEP);
            raise(i % HEIGHTS, i / HEIGHTS, self.heights.get(i) + rock);
        }
        for (i, level) in self.water.iter().enumerate() {
            raise(i % LEVELS * 2, i / LEVELS * 2, *level);
        }
        tops
    }

    /// x and z of the normal of a square of the height map at scale 0, between its four heights.
    pub fn slope(&self, x: usize, z: usize) -> [i8; 2] {
        let i = z * HEIGHTS + x;
        slope([i, i + 1, i + HEIGHTS, i + HEIGHTS + 1].map(|i| self.heights.get(i)))
    }

    /// `rocks` are the metres that rocks stand above each height.
    pub fn save(&self, path: &Path, rocks: &[f32]) -> io::Result<()> {
        let mut raw = Vec::with_capacity(400_000);
        put_levels(&mut raw, &self.heights);
        put(&mut raw, rocks.iter().any(|&rock| rock > 0.0), |raw| put_levels(raw, &Levels::new(rocks)));
        put_bytes(&mut raw, &self.ground);
        put(&mut raw, !self.water.is_empty(), |raw| {
            raw.extend(self.water.iter().map(|&level| u8::from(level > DRY)));
            // Where there is none, the last one goes on, which packs well.
            let mut last = 0.0;
            let filled: Vec<f32> = (self.water.iter())
                .map(|&level| {
                    if level > DRY {
                        last = level;
                    }
                    last
                })
                .collect();
            put_levels(raw, &Levels::new(&filled));
        });
        // The next one is often close to the last one, and small differences pack better.
        put(&mut raw, !self.slopes.is_empty(), |raw| {
            for k in 0..2 {
                let mut last = 0;
                raw.extend(self.slopes.iter().map(|slope| slope[k].wrapping_sub(std::mem::replace(&mut last, slope[k])) as u8));
            }
        });
        put_bytes(&mut raw, &self.woods);
        raw.extend((self.objects.len() as u32).to_le_bytes());
        raw.extend(bytemuck::cast_slice::<Object, u8>(&self.objects));
        put(&mut raw, !self.numbers.is_empty(), |raw| raw.extend(bytemuck::cast_slice::<u32, u8>(&self.numbers)));
        let mut file = DeflateEncoder::new(SIGNATURE.to_vec(), Compression::new(6));
        file.write_all(&raw)?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, file.finish()?)
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let named = |error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", path.display()));
        Self::read(&fs::read(path).map_err(named)?).map_err(named)
    }

    fn read(file: &[u8]) -> io::Result<Self> {
        let packed = file.strip_prefix(&SIGNATURE).ok_or_else(damaged)?;
        let mut raw = Vec::with_capacity(400_000);
        // A tile never gets near this size, so a damaged one can't fill the memory.
        DeflateDecoder::new(packed).take(64 << 20).read_to_end(&mut raw)?;
        let mut rest = raw.as_slice();
        let heights = get_levels(&mut rest, HEIGHTS * HEIGHTS)?;
        let rocks = get(&mut rest, |rest| get_levels(rest, HEIGHTS * HEIGHTS))?;
        let rocks = rocks.map_or(Vec::new(), |rocks| rocks.iter().map(|above| (above / ROCK_STEP).round() as u16).collect());
        let ground = get_bytes(&mut rest, GROUNDS * GROUNDS)?;
        let water = get(&mut rest, |rest| {
            let wet = cut(rest, LEVELS * LEVELS)?;
            let levels = get_levels(rest, LEVELS * LEVELS)?;
            Ok(levels.iter().zip(wet).map(|(level, &wet)| if wet == 0 { DRY } else { level }).collect())
        })?;
        let slopes = get(&mut rest, |rest| {
            let (mut last, mut slopes) = ([0i8; 2], get_bytes::<2>(rest, TILE * TILE)?);
            for slope in &mut slopes {
                last = [0, 1].map(|k| last[k].wrapping_add(slope[k] as i8));
                *slope = last.map(|part| part as u8);
            }
            Ok(bytemuck::allocation::cast_vec(slopes))
        })?;
        let woods = get_bytes(&mut rest, WOODS * WOODS)?;
        let count = number(cut(&mut rest, 4)?) as usize;
        let size = count.checked_mul(size_of::<Object>()).ok_or_else(damaged)?;
        let objects = bytemuck::pod_collect_to_vec(cut(&mut rest, size)?);
        let numbers = get(&mut rest, |rest| Ok(bytemuck::pod_collect_to_vec(cut(rest, count * 4)?)))?;
        if !rest.is_empty() {
            return Err(damaged());
        }
        let water = water.unwrap_or_default();
        let (slopes, numbers) = (slopes.unwrap_or_default(), numbers.unwrap_or_default());
        Ok(Self { heights, rocks, ground, water, slopes, woods, objects, numbers, grove: OnceLock::new() })
    }
}

/// x and z of the normal between four heights that are 1 m apart: north-west, north-east, south-west, south-east.
pub fn slope([a, b, c, d]: [f32; 4]) -> [i8; 2] {
    let n = glam::Vec3::new((a + c - b - d) / 2.0, 1.0, (a + b - c - d) / 2.0).normalize();
    [(n.x * 127.0).round() as i8, (n.z * 127.0).round() as i8]
}

/// A part of a file that isn't always there.
fn put(raw: &mut Vec<u8>, there: bool, part: impl FnOnce(&mut Vec<u8>)) {
    raw.push(u8::from(there));
    if there {
        part(raw);
    }
}

fn get<T>(rest: &mut &[u8], part: impl FnOnce(&mut &[u8]) -> io::Result<T>) -> io::Result<Option<T>> {
    if cut(rest, 1)?[0] == 0 { Ok(None) } else { part(rest).map(Some) }
}

/// All first bytes, then all second ones and so on, which packs better.
fn put_bytes<const N: usize>(raw: &mut Vec<u8>, values: &[[u8; N]]) {
    for k in 0..N {
        raw.extend(values.iter().map(|value| value[k]));
    }
}

fn get_bytes<const N: usize>(rest: &mut &[u8], count: usize) -> io::Result<Vec<[u8; N]>> {
    let bytes = cut(rest, count * N)?;
    Ok((0..count).map(|i| std::array::from_fn(|k| bytes[k * count + i])).collect())
}

/// Writes heights as the lowest one, the size of a step, and 16-bit differences between neighbours.
fn put_levels(raw: &mut Vec<u8>, levels: &Levels) {
    raw.extend(levels.low.to_le_bytes());
    raw.extend(levels.step.to_le_bytes());
    let mut last = 0u16;
    let differences: Vec<u16> = (levels.steps.iter())
        .map(|&value| {
            let difference = value.wrapping_sub(last);
            last = value;
            difference
        })
        .collect();
    // High and low bytes apart, because the high ones hardly change.
    raw.extend(differences.iter().map(|&d| (d >> 8) as u8));
    raw.extend(differences.iter().map(|&d| d as u8));
}

fn get_levels(rest: &mut &[u8], count: usize) -> io::Result<Levels> {
    let low = f32::from_bits(number(cut(rest, 4)?));
    let step = f32::from_bits(number(cut(rest, 4)?));
    let high_bytes = cut(rest, count)?;
    let low_bytes = cut(rest, count)?;
    let mut last = 0u16;
    let steps = (high_bytes.iter().zip(low_bytes)).map(|(&high, &byte)| {
        last = last.wrapping_add(u16::from(high) << 8 | u16::from(byte));
        last
    });
    Ok(Levels { low, step, steps: steps.collect() })
}

fn cut<'a>(rest: &mut &'a [u8], count: usize) -> io::Result<&'a [u8]> {
    let (first, left) = rest.split_at_checked(count).ok_or_else(damaged)?;
    *rest = left;
    Ok(first)
}

fn number(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn damaged() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "damaged tile")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_gives_back_the_same_tile() {
        let heights: Vec<f32> = (0..HEIGHTS * HEIGHTS).map(|i| (i as f32 * 0.01).sin() * 90.0).collect();
        let rocks: Vec<f32> = (0..HEIGHTS * HEIGHTS).map(|i| (i % 7 / 6) as f32 * 3.0).collect();
        let tile = Tile {
            heights: Levels::new(&heights),
            ground: (0..GROUNDS * GROUNDS).map(|i| [i as u8, 0, 3, 0, 0, 9, 0, 255]).collect(),
            water: (0..LEVELS * LEVELS).map(|i| if i % 3 == 0 { DRY } else { 12.5 }).collect(),
            slopes: (0..TILE * TILE).map(|i| [i as i8, -3]).collect(),
            woods: (0..WOODS * WOODS).map(|i| [1, i as u8, 3, 4]).collect(),
            objects: vec![Object { position: [1.0, 2.0, 3.0], kind: 4, ..Object::zeroed() }; 3],
            numbers: vec![5, 6, 7],
            ..Tile::default()
        };
        let path = std::env::temp_dir().join(format!("{}.tile", std::process::id()));
        tile.save(&path, &rocks).unwrap();
        let bytes = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let back = Tile::read(&bytes).unwrap();
        assert_eq!((&back.ground, &back.objects, &back.numbers), (&tile.ground, &tile.objects, &tile.numbers));
        assert_eq!((&back.heights, &back.slopes, &back.woods), (&tile.heights, &tile.slopes, &tile.woods));
        for (i, (height, rock)) in heights.iter().zip(&rocks).enumerate() {
            assert!((back.heights.get(i) - height).abs() < 0.002);
            assert!((f32::from(back.rocks[i]) * ROCK_STEP - rock).abs() < 0.002);
        }
        for (a, b) in back.water.iter().zip(&tile.water) {
            assert!((a - b).abs() < 0.002);
        }
        assert!(Tile::read(&bytes[..bytes.len() / 2]).is_err());
        assert!(Tile::read(b"something else").is_err());
    }

    #[test]
    fn a_tile_knows_where_it_lies() {
        let at = At::new(2, -1, 3);
        assert_eq!((at.side(), at.corner()), (1024, [-1024, 3072]));
        assert!(at.path(Path::new("tiles")).ends_with("2/-001_+003.tile"));
    }
}
