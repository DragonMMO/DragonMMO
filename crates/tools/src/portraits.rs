//! Pictures of trees from many sides, which the game shows far away.

use std::error::Error;
use std::fs;
use std::path::Path;

use dragon_core::smoothstep;
use glam::Vec2;
use rayon::prelude::*;
use render::{Quality, Renderer};
use world::texture::Format;

use crate::blocks::Picture;
use crate::shots::scene;

/// Each picture is taken this much larger.
const OVER: usize = 4;
const FACES: usize = 8;

pub fn make() -> Result<(), Box<dyn Error>> {
    let mut renderer = Renderer::for_pictures([64, 64], Path::new("assets"), &scene()?, Quality::Low.into())?;
    let mut result = Ok(());
    renderer.portraits(OVER as u32, |name, side, pixels| {
        println!("{name}");
        let [color, shape] = develop(side, &pixels);
        let mut save = |picture: Picture, format, ending: &str| {
            let path = Path::new("assets/textures").join(format!("{name}_{ending}.tex"));
            let folder = path.parent().expect("a folder");
            result = fs::create_dir_all(folder).and_then(|()| fs::write(&path, picture.pack(format).to_bytes()));
        };
        save(color, Format::Color, "color");
        save(shape, Format::Data, "shape");
    });
    Ok(result?)
}

/// Makes them smaller, and spreads colours into what is empty, so no dark edges show.
fn develop(large: usize, pixels: &[[f32; 8]]) -> [Picture; 2] {
    let side = large / OVER;
    // Sums, and how much is covered.
    let mut levels = vec![
        (0..side * side)
            .into_par_iter()
            .map(|i| {
                let mut sum = [0.0f32; 8];
                for j in 0..OVER * OVER {
                    let from = pixels[(i / side * OVER + j / OVER) * large + i % side * OVER + j % OVER];
                    if from[3] > 0.5 {
                        for k in 0..8 {
                            sum[k] += from[k] / (OVER * OVER) as f32;
                        }
                    }
                }
                sum
            })
            .collect::<Vec<_>>(),
    ];
    // Down to 3 pixels for each picture.
    let mut wide = side;
    while wide > FACES * 3 {
        let from = levels.last().expect("at least one level");
        let next = (0..wide * wide / 4).into_par_iter().map(|i| {
            let (x, y) = (i % (wide / 2) * 2, i / (wide / 2) * 2);
            let mut sum = [0.0f32; 8];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                for k in 0..8 {
                    sum[k] += from[(y + dy) * wide + x + dx][k] / 4.0;
                }
            }
            sum
        });
        levels.push(next.collect());
        wide /= 2;
    }
    let look = |i: usize| {
        let (x, y) = (i % side, i / side);
        for (level, sums) in levels.iter().enumerate() {
            let sum = sums[(y >> level) * (side >> level) + (x >> level)];
            if sum[3] > 0.02 {
                return sum.map(|value| value / sum[3]);
            }
        }
        [0.05, 0.06, 0.02, 1.0, 0.0, 0.0, 0.0, 1.0]
    };
    let filled: Vec<[f32; 8]> = (0..side * side).into_par_iter().map(look).collect();
    // Between clumps of leaves it is dark. Such gaps lie deeper than what is around them.
    let depths: Vec<[f32; 2]> = filled.iter().zip(&levels[0]).map(|(all, own)| [all[6] * own[3], own[3]]).collect();
    let (near, wide) = (blur(&depths, side, 3), blur(&depths, side, 10));
    let light: Vec<f32> = (0..side * side)
        .into_par_iter()
        .map(|i| {
            let gap = |around: &[f32]| around[i] - filled[i][6];
            let dark = 0.68 * smoothstep(-0.03, 0.09, gap(&near)) + 0.58 * smoothstep(-0.03, 0.22, gap(&wide));
            1.08 * (1.0 - dark.min(0.9))
        })
        .collect();
    let color = |i: usize| {
        let all = filled[i];
        let light = light[i].powf(0.75) * 255.0;
        [all[0] * light, all[1] * light, all[2] * light, levels[0][i][3] * 255.0]
    };
    let shape = |i: usize| {
        let all = filled[i];
        // The slope of the clumps themselves.
        let at = |x: usize, y: usize| near[y * side + x];
        let (x, y, face) = (i % side, i / side, side / FACES);
        let keep =
            |v: usize, step: isize| (v as isize + step).clamp((v / face * face) as isize, (v / face * face + face - 1) as isize) as usize;
        let slope = Vec2::new(at(keep(x, -2), y) - at(keep(x, 2), y), at(x, keep(y, 2)) - at(x, keep(y, -2)));
        let mut n = Vec2::new(all[4], all[5]) + slope * 5.0 / (1.0 + slope.length() * 7.0);
        n *= 0.96 / n.length().max(0.96);
        let half = |x: f32| (x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0;
        let leaf = if all[7] > 0.5 { 0.5 } else { 0.0 };
        let open = ((all[7] - leaf) * light[i]).clamp(0.02, 0.48);
        [half(n.x), half(n.y), half(all[6]), (open + leaf) * 255.0]
    };
    let picture = |pixels| Picture { width: side, height: side, pixels };
    [picture((0..side * side).into_par_iter().map(color).collect()), picture((0..side * side).into_par_iter().map(shape).collect())]
}

/// The mean of the pixels around each one in the same picture. Every value comes with its weight.
fn blur(values: &[[f32; 2]], side: usize, reach: isize) -> Vec<f32> {
    let face = (side / FACES) as isize;
    let pass = |values: &[[f32; 2]], step: [isize; 2]| -> Vec<[f32; 2]> {
        let mean = |i: usize| {
            let (x, y) = ((i % side) as isize, (i / side) as isize);
            let (left, top) = (x / face * face, y / face * face);
            let mut sum = [0.0; 2];
            for t in -reach..=reach {
                let (x, y) = (x + step[0] * t, y + step[1] * t);
                if x >= left && x < left + face && y >= top && y < top + face {
                    let value = values[y as usize * side + x as usize];
                    sum = [sum[0] + value[0], sum[1] + value[1]];
                }
            }
            sum
        };
        (0..side * side).into_par_iter().map(mean).collect()
    };
    pass(&pass(values, [1, 0]), [0, 1]).iter().map(|[sum, weight]| sum / weight.max(1e-3)).collect()
}
