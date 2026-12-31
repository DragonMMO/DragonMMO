//! Cuts the finished maps into tiles of all scales, and writes them with the list of them.

use std::io;
use std::path::Path;

use rayon::prelude::*;
use render::smaller::{mean_bytes, mean_signed, smaller};
use world::island::{Info, Island};
use world::nature::{Nature, Sort};
use world::tile::{At, DRY, GROUNDS, Ground, HEIGHTS, LARGE, LEVELS, Levels, Object, RANGES, SCALES, SMALL, TILE, Tile, WOODS, slope};
use world::tiles::{Known, Tiles};

use super::grid::{GROUND_SIDE, HALF, LEVEL_SIDE, SIDE};
use super::woods;

/// Tiles of scale 0 in a row of the island.
const ROW: usize = (SIDE - 1) / TILE;

pub struct Maps<'a> {
    /// Metres of the ground, 1 m apart, and how far rocks stand above it.
    pub heights: &'a [f32],
    pub rocks: &'a [f32],
    /// 2 m wide squares of ground, and levels of water 2 m apart.
    pub ground: Vec<Ground>,
    pub water: &'a [f32],
    pub objects: Vec<Object>,
}

/// A square part of a map with `row` values in a row.
fn piece<T: Copy>(of: &[T], row: usize, [x, z]: [usize; 2], side: usize) -> Vec<T> {
    (z..z + side).flat_map(|z| &of[z * row + x..z * row + x + side]).copied().collect()
}

/// Whether it can still be seen when it is so far away that small things are gone.
fn is_large(object: &Object, nature: &Nature) -> bool {
    let kind = &nature.objects[usize::from(object.kind)];
    let (height, wide) = (kind.height * object.scale, kind.radius * object.scale);
    match kind.sort {
        Sort::Rock | Sort::Cliff => wide > 3.4,
        _ => height > 7.0,
    }
}

pub fn write(out: &Path, info: &Info, maps: Maps, nature: &Nature) -> io::Result<()> {
    // The numbers of tiles from the middle of the world, for one of the island.
    let numbered = |scale: u8, x: usize, z: usize| {
        let first = -(ROW as i32 >> scale) / 2;
        At::new(scale, first + x as i32, first + z as i32)
    };
    let mut held: Vec<Vec<Object>> = vec![Vec::new(); ROW * ROW];
    for object in maps.objects {
        let at = |x: f32| (((x + HALF) as usize) / TILE).min(ROW - 1);
        held[at(object.position[2]) * ROW + at(object.position[0])].push(object);
    }
    let fine: Vec<Levels> = (0..ROW * ROW)
        .into_par_iter()
        .map(|i| Levels::new(&piece(maps.heights, SIDE, [i % ROW * TILE, i / ROW * TILE], HEIGHTS)))
        .collect();
    // From here on all counts with the heights that the files really have.
    let height = |x: usize, z: usize| {
        let (column, row) = ((x / TILE).min(ROW - 1), (z / TILE).min(ROW - 1));
        fine[row * ROW + column].get((z - row * TILE) * HEIGHTS + x - column * TILE)
    };
    let mut heights = vec![0.0; SIDE * SIDE];
    heights.par_chunks_mut(SIDE).enumerate().for_each(|(z, line)| line.iter_mut().enumerate().for_each(|(x, h)| *h = height(x, z)));
    let mut slopes = vec![[0i8; 2]; (SIDE - 1) * (SIDE - 1)];
    slopes.par_chunks_mut(SIDE - 1).enumerate().for_each(|(z, line)| {
        for (x, value) in line.iter_mut().enumerate() {
            let i = z * SIDE + x;
            *value = slope([i, i + 1, i + SIDE, i + SIDE + 1].map(|i| heights[i]));
        }
    });
    let objects: Vec<Object> = held.iter().flatten().copied().collect();
    let woods = smaller(woods::woods(info, &heights, &objects, nature), woods::ROW, SCALES, mean_bytes);
    let slopes = smaller(slopes, SIDE - 1, SCALES, mean_signed);
    let ground = smaller(maps.ground, GROUND_SIDE, SCALES, mean_bytes);

    let folder = out.join("tiles");
    if folder.exists() {
        std::fs::remove_dir_all(&folder)?;
    }
    let places = (0..SCALES as u8).flat_map(|scale| {
        let row = ROW >> scale;
        (0..row * row).map(move |i| (scale, i % row, i / row))
    });
    let mut known: Vec<Known> = (places.collect::<Vec<_>>().into_par_iter())
        .map(|(scale, x, z)| {
            let at = numbered(scale, x, z);
            let k = usize::from(scale);
            let mut tile = Tile::default();
            tile.ground = piece(&ground[k].1, ground[k].0, [x * GROUNDS, z * GROUNDS], GROUNDS);
            tile.woods = piece(&woods[k].1, woods[k].0, [x * WOODS, z * WOODS], WOODS);
            let mut ranges = Vec::new();
            let mut rocks = Vec::new();
            if scale == 0 {
                tile.heights = fine[z * ROW + x].clone();
                rocks = piece(maps.rocks, SIDE, [x * TILE, z * TILE], HEIGHTS);
                tile.water = piece(maps.water, LEVEL_SIDE, [x * TILE / 2, z * TILE / 2], LEVELS);
                if tile.water.iter().all(|&level| level <= DRY) {
                    tile.water.clear();
                }
                tile.objects = held[z * ROW + x].clone();
                let side = TILE / RANGES;
                ranges.extend((0..RANGES * RANGES).map(|i| {
                    let part = piece(&heights, SIDE, [x * TILE + i % RANGES * side, z * TILE + i / RANGES * side], side + 1);
                    part.iter().fold([f32::MAX, f32::MIN], |[low, high], &h| [low.min(h), high.max(h)])
                }));
            } else {
                let side = TILE << k;
                let sample = |i: usize| heights[(z * side + ((i / HEIGHTS) << k)) * SIDE + x * side + ((i % HEIGHTS) << k)];
                // Steps that nobody can see from as far away as these are drawn.
                tile.heights = Levels::rough(&(0..HEIGHTS * HEIGHTS).map(sample).collect::<Vec<_>>(), 0.01 * (1 << k) as f32);
                tile.slopes = piece(&slopes[k].1, slopes[k].0, [x * TILE, z * TILE], TILE);
            }
            if scale == LARGE || scale == SMALL {
                let part = 1 << scale;
                for i in 0..part * part {
                    let (x, z) = (x * part + i % part, z * part + i / part);
                    let own = held[z * ROW + x].iter().enumerate();
                    for (place, object) in own.filter(|(_, object)| is_large(object, nature) == (scale == LARGE)) {
                        tile.objects.push(*object);
                        tile.numbers.push(Island::number(numbered(0, x, z), place));
                    }
                }
            }
            tile.save(&at.path(&folder), &rocks)?;
            Ok(Known { at, objects: tile.objects.len() as u32, ranges })
        })
        .collect::<io::Result<_>>()?;
    known.sort_by_key(|one| one.at);
    let all = |scale: u8| known.iter().filter(move |one| one.at.scale == scale).map(|one| one.objects);
    let most = all(0).max().unwrap_or(0);
    assert!(most <= world::island::MOST_OBJECTS, "{most} trees and rocks in one tile are too many");
    println!("         at most {most} trees and rocks in a tile, and {} of {} are large", all(LARGE).sum::<u32>(), all(0).sum::<u32>());
    Tiles::save_list(&folder, &known)?;
    let text = ron::ser::to_string_pretty(info, ron::ser::PrettyConfig::new().depth_limit(3).new_line("\n"));
    std::fs::write(out.join("island.ron"), text.map_err(io::Error::other)?)
}
