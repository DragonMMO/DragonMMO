//! The land around the camera as textures. There is one sheet for each scale of the tiles, and each covers twice as
//! many metres as the one before it with the same number of points. The last one covers the whole world.
//!
//! A sheet has room for 8 × 8 tiles. When the camera moves on, new tiles take the places of those that are left
//! behind, and nothing else moves: a place on the land always has the same place in the texture. See the functions
//! about the land in `shared.wgsl`, which choose the sheet.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use glam::{DVec3, Vec4};
use rayon::prelude::*;
use wgpu::TextureFormat as F;
use world::island::{Island, SEABED};
use world::tile::{At, GROUNDS, HEIGHTS, SCALES, TILE, Tile, WOODS};

use crate::gpu::{Gpu, Texture};

/// Tiles in a row of a sheet.
const ROW: usize = 8;
/// How far a sheet reaches from the camera, in its tiles. A new row only comes when the camera is so far past the
/// middle that this much is there on all sides, also while the new row still loads.
const REACH: f32 = 3.4;
/// Where a sheet begins to blend into the next one, as a share of its reach.
const BEGIN: f32 = 0.8;
/// How far past the middle the camera goes before the next row comes, in tiles.
const PAST: f64 = 0.55;
/// Tiles that go to the card in one frame while the camera flies.
const EACH_FRAME: usize = 2;

pub struct Mosaic {
    /// Metres of the bare ground, one layer for each sheet.
    pub heights: Texture,
    pub normals: Texture,
    /// Two layers for each sheet.
    pub ground: Texture,
    pub woods: Texture,
    sheets: Vec<Sheet>,
    /// Tiles that are getting ready for the card in the background, and those that are.
    begun: Vec<At>,
    send: Sender<Job>,
    /// Only so that other threads may look at all the rest meanwhile.
    done: Mutex<Receiver<Job>>,
}

/// A tile, the sheet that it is for, and its place there.
type Job = (usize, usize, At, Packed);

struct Sheet {
    scale: u8,
    /// The first tile of its north-western corner.
    corner: [i32; 2],
    /// The tile that each place has.
    places: Vec<Option<At>>,
}

/// A tile as the card wants it.
struct Packed {
    heights: Vec<f32>,
    normals: Vec<[i8; 2]>,
    ground: [Vec<[u8; 4]>; 2],
    woods: Vec<[u8; 4]>,
}

impl Packed {
    /// Without a tile there is only the floor of the sea.
    fn new(at: At, tile: Option<Arc<Tile>>) -> Self {
        let Some(tile) = tile else {
            return Self {
                heights: vec![SEABED; TILE * TILE],
                normals: vec![[0; 2]; TILE * TILE],
                ground: [vec![[0; 4]; GROUNDS * GROUNDS], vec![[0, 255, 0, 0]; GROUNDS * GROUNDS]],
                woods: vec![[0, 0, 0, 128]; WOODS * WOODS],
            };
        };
        let squares = || (0..TILE * TILE).map(|i| (i % TILE, i / TILE));
        let normals = if at.scale == 0 { squares().map(|(x, z)| tile.slope(x, z)).collect() } else { tile.slopes.clone() };
        Self {
            heights: squares().map(|(x, z)| tile.heights.get(z * HEIGHTS + x)).collect(),
            normals,
            ground: [0, 4].map(|first| tile.ground.iter().map(|shares| std::array::from_fn(|i| shares[first + i])).collect()),
            woods: tile.woods.clone(),
        }
    }
}

impl Sheet {
    fn new(scale: usize) -> Self {
        Self { scale: scale as u8, corner: [i32::MIN; 2], places: vec![None; ROW * ROW] }
    }

    /// Metres from side to side of its tiles.
    fn side(&self) -> f64 {
        (TILE << self.scale) as f64
    }

    /// Moves on with the camera.
    fn follow(&mut self, eye: DVec3) {
        // The last one has the whole world and never moves.
        if usize::from(self.scale) == SCALES - 1 {
            self.corner = [-(ROW as i32) / 2; 2];
            return;
        }
        let side = self.side();
        for (corner, at) in self.corner.iter_mut().zip([eye.x / side, eye.z / side]) {
            let middle = f64::from(corner.saturating_add(ROW as i32 / 2));
            if (at - middle).abs() > PAST {
                *corner = at.round() as i32 - ROW as i32 / 2;
            }
        }
    }

    /// The tile that belongs to a place.
    fn wanted(&self, place: usize) -> At {
        let tile = |i: usize, corner: i32| corner + (i as i32 - corner).rem_euclid(ROW as i32);
        At::new(self.scale, tile(place % ROW, self.corner[0]), tile(place / ROW, self.corner[1]))
    }

    /// Places that don't have their tile yet, the nearest to the camera first.
    fn missing(&self, eye: DVec3) -> Vec<usize> {
        let mut all: Vec<usize> = (0..ROW * ROW).filter(|&place| self.places[place] != Some(self.wanted(place))).collect();
        all.sort_by(|&a, &b| self.far(self.wanted(a), eye).total_cmp(&self.far(self.wanted(b), eye)));
        all
    }

    /// Metres from the camera to a tile, to the east or to the south, whichever is more.
    fn far(&self, at: At, eye: DVec3) -> f64 {
        let past = |corner: i32, eye: f64| (f64::from(corner) - eye).max(eye - f64::from(corner) - self.side()).max(0.0);
        let [x, z] = at.corner();
        past(x, eye.x).max(past(z, eye.z))
    }

    /// Metres around the camera in which everything is there.
    fn reach(&self, eye: DVec3) -> f32 {
        if usize::from(self.scale) == SCALES - 1 {
            return f32::MAX;
        }
        let missing = self.missing(eye).first().map_or(f64::MAX, |&place| self.far(self.wanted(place), eye));
        // Shaders also read a few points around a place.
        (missing.min(self.side() * f64::from(REACH)) - f64::from(8 << self.scale)).max(0.0) as f32
    }
}

impl Mosaic {
    pub fn new(gpu: &Gpu) -> Self {
        let make = |label, side: usize, layers: usize, format| {
            let size = [(side * ROW) as u32, (side * ROW) as u32, layers as u32];
            gpu.texture_with(label, size, 1, wgpu::TextureDimension::D2, format, wgpu::TextureUsages::COPY_DST)
        };
        let (send, done) = channel();
        Self {
            begun: Vec::new(),
            send,
            done: Mutex::new(done),
            heights: make("heights", TILE, SCALES, F::R32Float),
            normals: make("normals", TILE, SCALES, F::Rg8Snorm),
            ground: make("ground", GROUNDS, SCALES * 2, F::Rgba8Unorm),
            woods: make("woods", WOODS, SCALES, F::Rgba8Unorm),
            sheets: (0..SCALES).map(Sheet::new).collect(),
        }
    }

    /// Brings the land around the camera to the card: a little of it at a time, or all at once if somebody waits.
    pub fn follow(&mut self, gpu: &Gpu, island: &Island, eye: DVec3, wait: bool) {
        self.sheets.iter_mut().for_each(|sheet| sheet.follow(eye));
        // Coarse land comes first, because fine land only shows where the coarser one is there as well.
        let missing = self.sheets.iter().enumerate().rev();
        let missing = missing.flat_map(|(i, sheet)| sheet.missing(eye).into_iter().map(move |place| (i, place, sheet.wanted(place))));
        let missing: Vec<(usize, usize, At)> = missing.collect();
        let jobs: Vec<Job> = if wait {
            missing.into_par_iter().map(|(i, place, at)| (i, place, at, Packed::new(at, island.tiles.get(at)))).collect()
        } else {
            for (i, place, at) in missing {
                // This also asks for those that aren't in memory yet.
                let tile = island.tiles.ready(at);
                if (tile.is_some() || island.tiles.about(at).is_none()) && !self.begun.contains(&at) {
                    self.begun.push(at);
                    let send = self.send.clone();
                    // Nobody listens any more once the game ends.
                    rayon::spawn(move || drop(send.send((i, place, at, Packed::new(at, tile)))));
                }
            }
            self.done.get_mut().expect("nobody stops while looking").try_iter().take(EACH_FRAME).collect()
        };
        for (i, place, at, tile) in jobs {
            self.begun.retain(|begun| *begun != at);
            // The camera may have gone on meanwhile, or somebody waited for it.
            let sheet = &self.sheets[i];
            if sheet.wanted(place) == at && sheet.places[place] != Some(at) {
                self.put(gpu, i, place, &tile);
                self.sheets[i].places[place] = Some(at);
            }
        }
    }

    fn put(&self, gpu: &Gpu, sheet: usize, place: usize, tile: &Packed) {
        let layer = sheet as u32;
        let put = |to: &Texture, layer: u32, side: usize, bytes: &[u8]| {
            let corner = [place % ROW * side, place / ROW * side].map(|i| i as u32);
            gpu.upload_part(&to.texture, layer, corner, [side as u32; 2], bytes);
        };
        put(&self.heights, layer, TILE, bytemuck::cast_slice(&tile.heights));
        put(&self.normals, layer, TILE, bytemuck::cast_slice(&tile.normals));
        for (half, shares) in (0..).zip(&tile.ground) {
            put(&self.ground, layer * 2 + half, GROUNDS, bytemuck::cast_slice(shares));
        }
        put(&self.woods, layer, WOODS, bytemuck::cast_slice(&tile.woods));
    }

    /// Where each sheet but the last one begins to blend into the next one, and where it ends, in metres from the
    /// camera.
    pub fn blends(&self, eye: DVec3) -> [Vec4; 2] {
        let mut ends = [0.0; SCALES - 1];
        let mut most = f32::MAX;
        for (end, sheet) in ends.iter_mut().zip(&self.sheets).rev() {
            // It has to be over before the next one begins to blend.
            *end = sheet.reach(eye).min(most);
            most = *end * BEGIN;
        }
        // Without any reach a sheet is over everywhere.
        let begin = ends.map(|end| if end > 0.0 { end * BEGIN } else { -2.0 });
        let end = ends.map(|end| if end > 0.0 { end } else { -1.0 });
        [begin, end].map(Vec4::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_tile_keeps_its_place_and_the_camera_stays_in_the_middle() {
        let mut sheet = Sheet::new(1);
        for i in 0..400 {
            let eye = DVec3::new(f64::from(i) * 37.0 - 5000.0, 0.0, 900.0 - f64::from(i) * 11.0);
            sheet.follow(eye);
            for place in 0..ROW * ROW {
                let at = sheet.wanted(place);
                let [x, z] = [at.column, at.row].map(|i| i32::from(i).rem_euclid(ROW as i32) as usize);
                assert_eq!(z * ROW + x, place);
                sheet.places[place] = Some(at);
            }
            let reach = f64::from(sheet.reach(eye));
            assert!(reach > sheet.side() * 3.3, "{reach} at {eye}");
            // And what it says is there really is.
            for (x, z) in [(-1.0, -1.0), (1.0, 0.3), (0.2, 1.0)] {
                let at = [eye.x + x * reach, eye.z + z * reach].map(|x| (x / sheet.side()).floor() as i32);
                assert!(sheet.places.contains(&Some(At::new(1, at[0], at[1]))));
            }
        }
    }

    #[test]
    fn land_that_is_still_missing_is_not_shown() {
        let mut sheet = Sheet::new(0);
        let eye = DVec3::new(100.0, 0.0, 100.0);
        sheet.follow(eye);
        assert_eq!(sheet.reach(eye), 0.0);
        for place in 0..ROW * ROW {
            sheet.places[place] = Some(sheet.wanted(place));
        }
        let all = sheet.reach(eye);
        // The next row takes the places of the one behind, and until it is there the reach is hardly less.
        let eye = DVec3::new(141.0, 0.0, 100.0);
        sheet.follow(eye);
        assert_eq!(sheet.missing(eye).len(), ROW);
        assert!(sheet.reach(eye) > all - 1.0, "{} {all}", sheet.reach(eye));
    }
}
