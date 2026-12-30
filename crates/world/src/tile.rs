//! The land is cut into square tiles. A tile holds a height map, ground materials, water and
//! placed objects, so tiles can be loaded one by one once the world gets larger.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use bytemuck::{Pod, Zeroable};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};

/// Metres from side to side.
pub const TILE: usize = 256;
/// Heights in a row, 1 m apart. Neighbours share their edges.
pub const HEIGHTS: usize = TILE + 1;
/// Squares of ground in a row, 2 m wide.
pub const GROUNDS: usize = TILE / 2;
/// Water levels in a row, 2 m apart. Neighbours share their edges.
pub const LEVELS: usize = TILE / 2 + 1;
/// The level where there is no water.
pub const DRY: f32 = -1000.0;

const SIGNATURE: [u8; 8] = *b"DRGTILE\x02";

/// What the ground is made of. The order is that of the shares in [`Ground`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Material {
    Grass,
    Moss,
    /// Forest floor with old leaves.
    Soil,
    Mud,
    Pebbles,
    Sand,
    Rock,
    /// Dry, stony earth.
    Earth,
}

pub const MATERIALS: usize = 8;

/// Shares of each [`Material`]. They add up to about 255.
pub type Ground = [u8; MATERIALS];

/// A tree or a rock.
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Object {
    /// Metres from the middle of the map.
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

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub heights: Vec<f32>,
    /// How far cliffs and boulders stand above each height.
    pub rocks: Vec<f32>,
    pub ground: Vec<Ground>,
    pub water: Vec<f32>,
    pub objects: Vec<Object>,
}

impl Tile {
    pub fn path(folder: &Path, column: usize, row: usize) -> PathBuf {
        folder.join(format!("{column:02}_{row:02}.tile"))
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut raw = Vec::with_capacity(400_000);
        put_levels(&mut raw, &self.heights);
        put_levels(&mut raw, &self.rocks);
        for material in 0..MATERIALS {
            raw.extend(self.ground.iter().map(|ground| ground[material]));
        }
        // Most tiles have no water at all, so one bit less than nothing says which have.
        let wet: Vec<u8> = self.water.iter().map(|&level| u8::from(level > DRY)).collect();
        raw.extend(&wet);
        let mut last = 0.0;
        let filled: Vec<f32> = (self.water.iter())
            .map(|&level| {
                if level > DRY {
                    last = level;
                }
                last
            })
            .collect();
        put_levels(&mut raw, &filled);
        raw.extend((self.objects.len() as u32).to_le_bytes());
        raw.extend(bytemuck::cast_slice::<Object, u8>(&self.objects));
        let mut file = DeflateEncoder::new(SIGNATURE.to_vec(), Compression::new(6));
        file.write_all(&raw)?;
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
        let rocks = get_levels(&mut rest, HEIGHTS * HEIGHTS)?;
        let shares = cut(&mut rest, GROUNDS * GROUNDS * MATERIALS)?;
        let ground = (0..GROUNDS * GROUNDS).map(|i| std::array::from_fn(|material| shares[material * GROUNDS * GROUNDS + i])).collect();
        let wet = cut(&mut rest, LEVELS * LEVELS)?;
        let mut water = get_levels(&mut rest, LEVELS * LEVELS)?;
        for (level, &wet) in water.iter_mut().zip(wet) {
            if wet == 0 {
                *level = DRY;
            }
        }
        let count = number(cut(&mut rest, 4)?) as usize;
        if rest.len() != count * size_of::<Object>() {
            return Err(damaged());
        }
        Ok(Self { heights, rocks, ground, water, objects: bytemuck::pod_collect_to_vec(rest) })
    }
}

/// Writes heights as the lowest one, the size of a step, and 16-bit differences between neighbours.
fn put_levels(raw: &mut Vec<u8>, levels: &[f32]) {
    let low = levels.iter().copied().fold(f32::MAX, f32::min);
    let high = levels.iter().copied().fold(f32::MIN, f32::max);
    let step = ((high - low) / 65535.0).max(1e-6);
    raw.extend(low.to_le_bytes());
    raw.extend(step.to_le_bytes());
    let mut last = 0u16;
    let differences: Vec<u16> = (levels.iter())
        .map(|&level| {
            let value = ((level - low) / step).round() as u16;
            let difference = value.wrapping_sub(last);
            last = value;
            difference
        })
        .collect();
    // High and low bytes apart, because the high ones hardly change.
    raw.extend(differences.iter().map(|&d| (d >> 8) as u8));
    raw.extend(differences.iter().map(|&d| d as u8));
}

fn get_levels(rest: &mut &[u8], count: usize) -> io::Result<Vec<f32>> {
    let low = f32::from_bits(number(cut(rest, 4)?));
    let step = f32::from_bits(number(cut(rest, 4)?));
    let high_bytes = cut(rest, count)?;
    let low_bytes = cut(rest, count)?;
    let mut last = 0u16;
    Ok((high_bytes.iter().zip(low_bytes))
        .map(|(&high, &byte)| {
            last = last.wrapping_add(u16::from(high) << 8 | u16::from(byte));
            low + f32::from(last) * step
        })
        .collect())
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
        let tile = Tile {
            heights: (0..HEIGHTS * HEIGHTS).map(|i| (i as f32 * 0.01).sin() * 90.0).collect(),
            rocks: (0..HEIGHTS * HEIGHTS).map(|i| (i % 7 / 6) as f32 * 3.0).collect(),
            ground: (0..GROUNDS * GROUNDS).map(|i| [i as u8, 0, 3, 0, 0, 9, 0, 255]).collect(),
            water: (0..LEVELS * LEVELS).map(|i| if i % 3 == 0 { DRY } else { 12.5 }).collect(),
            objects: vec![Object { position: [1.0, 2.0, 3.0], kind: 4, ..Object::zeroed() }; 3],
        };
        let path = std::env::temp_dir().join(format!("{}.tile", std::process::id()));
        tile.save(&path).unwrap();
        let bytes = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let back = Tile::read(&bytes).unwrap();
        assert_eq!((&back.ground, &back.objects), (&tile.ground, &tile.objects));
        for (a, b) in back.heights.iter().chain(&back.rocks).zip(tile.heights.iter().chain(&tile.rocks)) {
            assert!((a - b).abs() < 0.002);
        }
        for (a, b) in back.water.iter().zip(&tile.water) {
            assert!((a - b).abs() < 0.002);
        }
        assert!(Tile::read(&bytes[..bytes.len() / 2]).is_err());
        assert!(Tile::read(b"something else").is_err());
    }
}
