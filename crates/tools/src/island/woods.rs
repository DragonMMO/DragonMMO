//! What leaves, hollows and the kind of rock do to the light and the colour of the land, on a map of 4 m squares.

use glam::Vec2;
use rayon::prelude::*;
use world::island::Info;
use world::nature::{Nature, Sort, crown};
use world::tile::{Object, Woods};

use super::grid::{HALF, SIDE};

/// Metres from side to side of a square.
const CELL: usize = 4;
/// Squares in a row.
pub const ROW: usize = (SIDE - 1) / CELL;

/// `heights` are those of the bare ground, 1 m apart.
pub fn woods(info: &Info, heights: &[f32], objects: &[Object], nature: &Nature) -> Vec<Woods> {
    let mut open = vec![1.0f32; ROW * ROW];
    let mut high = vec![0.0f32; ROW * ROW];
    let cell = CELL as f32;
    for object in objects {
        let kind = &nature.objects[usize::from(object.kind)];
        let Some(wide) = crown(kind.sort) else { continue };
        let share = match kind.sort {
            Sort::Grand => 0.75,
            Sort::Pine => 0.62,
            Sort::Young => 0.35,
            _ => 0.72,
        };
        let height = kind.height * object.scale;
        let radius = height * wide + cell * 0.6;
        let at = [0, 2].map(|i| (object.position[i] + HALF) / cell - 0.5);
        let around = |c: f32| {
            let low = (c - radius / cell).ceil().max(0.0) as usize;
            low..=((c + radius / cell).floor().max(0.0) as usize).min(ROW - 1)
        };
        for z in around(at[1]) {
            for x in around(at[0]) {
                let far = (x as f32 - at[0]).hypot(z as f32 - at[1]) * cell / radius;
                if far < 1.0 {
                    let i = z * ROW + x;
                    open[i] *= 1.0 - share * (1.0 - far * far);
                    high[i] = high[i].max(height * 0.8);
                }
            }
        }
    }
    let hollow = hollows(heights);
    (0..ROW * ROW)
        .into_par_iter()
        .map(|i| {
            let p = Vec2::new((i % ROW) as f32 + 0.5, (i / ROW) as f32 + 0.5) * cell - HALF;
            // The rock around the lookout is grey.
            let eye = info.lookout.eye;
            let grey = 1.0 - ((p.distance(Vec2::new(eye.x as f32, eye.z as f32)) - 120.0) / 120.0).clamp(0.0, 1.0);
            let warm = info.warm.iter().map(|warm| warm.at(p)).fold(0.0, f32::max) * (1.0 - grey);
            let hollow = (hollow[i] / 24.0 * 127.0 + 128.0).clamp(0.0, 255.0);
            [((1.0 - open[i]) * 255.0) as u8, (high[i] * 4.0).min(255.0) as u8, (warm * 255.0) as u8, hollow as u8]
        })
        .collect()
}

/// Metres that the land around stands above each place, at two distances.
fn hollows(heights: &[f32]) -> Vec<f32> {
    let mut land: Vec<f32> =
        (0..ROW * ROW).into_par_iter().map(|i| heights[(i / ROW * CELL + CELL / 2) * SIDE + i % ROW * CELL + CELL / 2]).collect();
    let blur = |from: &[f32], reach: isize| {
        let pass = |from: &[f32]| {
            let mut to = vec![0.0; from.len()];
            to.par_chunks_mut(ROW).enumerate().for_each(|(x, column)| {
                let get = |z: isize| from[z.clamp(0, ROW as isize - 1) as usize * ROW + x];
                let mut sum: f32 = (-reach..=reach).map(get).sum();
                for (z, value) in column.iter_mut().enumerate() {
                    *value = sum / (2 * reach + 1) as f32;
                    sum += get(z as isize + reach + 1) - get(z as isize - reach);
                }
            });
            to
        };
        pass(&pass(from))
    };
    let (near, wide) = (blur(&land, 4), blur(&blur(&land, 16), 16));
    for (i, h) in land.iter_mut().enumerate() {
        *h = (near[i] - *h) + (wide[i] - near[i]) * 0.35;
    }
    land
}
