//! Makes textures of the ground that repeat without a seam. The same code always gives the same
//! files.
//!
//! Each one is a colour with the height in its alpha, and a shape: x and y of the normal,
//! roughness, and how much of the sky small dents leave open.

use std::f32::consts::TAU;
use std::io;
use std::path::Path;

use glam::{Vec2, Vec3};
use rayon::prelude::*;
use world::noise::{hash, unit};

use crate::picture;

const SIDE: usize = 1024;

fn wrap(x: i32, count: i32) -> i32 {
    x.rem_euclid(count)
}

/// Smooth noise from about -1 to 1 that repeats after `count` cells. `p` runs from 0 to 1.
fn noise(p: Vec2, count: [i32; 2], seed: u32) -> f32 {
    let q = p * Vec2::new(count[0] as f32, count[1] as f32);
    let floor = q.floor();
    let f = q - floor;
    let corner = |i: i32, j: i32| {
        let h = hash(wrap(floor.x as i32 + i, count[0]), wrap(floor.y as i32 + j, count[1]), seed);
        Vec2::from_angle(unit(h) * TAU).dot(f - Vec2::new(i as f32, j as f32))
    };
    let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v) = (fade(f.x), fade(f.y));
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * u;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * u;
    (top + (bottom - top) * v) * 1.5
}

fn layered(p: Vec2, count: [i32; 2], octaves: u32, seed: u32) -> f32 {
    (0..octaves).map(|i| noise(p, count.map(|c| c << i), seed + i * 101) * 0.5f32.powi(i as i32 + 1)).sum()
}

struct Cell {
    /// Distance to the nearest edge between two cells, in cells.
    edge: f32,
    hash: u32,
    /// From the middle of the cell.
    from: Vec2,
}

fn cells(p: Vec2, count: [i32; 2], seed: u32) -> Cell {
    let q = p * Vec2::new(count[0] as f32, count[1] as f32);
    let floor = q.floor();
    let mut best = (f32::MAX, Vec2::ZERO, 0);
    let point = |i: i32, j: i32| {
        let h = hash(wrap(floor.x as i32 + i, count[0]), wrap(floor.y as i32 + j, count[1]), seed);
        let other = hash(h as i32, 3, seed);
        (floor + Vec2::new(i as f32 + 0.1 + 0.8 * unit(h), j as f32 + 0.1 + 0.8 * unit(other)), h)
    };
    for j in -1..=1 {
        for i in -1..=1 {
            let (at, h) = point(i, j);
            let far = at.distance_squared(q);
            if far < best.0 {
                best = (far, at, h);
            }
        }
    }
    let mut edge = f32::MAX;
    for j in -2..=2 {
        for i in -2..=2 {
            let (at, _) = point(i, j);
            if at.distance_squared(best.1) > 1e-6 {
                edge = edge.min(((at + best.1) / 2.0 - q).dot((at - best.1).normalize()));
            }
        }
    }
    Cell { edge, hash: best.2, from: q - best.1 }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    dragon_core::smoothstep(a, b, x)
}

struct Cloth {
    /// Metres.
    height: Vec<f32>,
    color: Vec<Vec3>,
    roughness: Vec<f32>,
}

fn blur(from: &[f32], reach: i32) -> Vec<f32> {
    let pass = |from: &[f32]| {
        let mut to = vec![0.0; from.len()];
        to.par_chunks_mut(SIDE).enumerate().for_each(|(x, column)| {
            let get = |z: i32| from[wrap(z, SIDE as i32) as usize * SIDE + x];
            let mut sum: f32 = (-reach..=reach).map(get).sum();
            for (z, value) in column.iter_mut().enumerate() {
                *value = sum / (2 * reach + 1) as f32;
                sum += get(z as i32 + reach + 1) - get(z as i32 - reach);
            }
        });
        to
    };
    pass(&pass(from))
}

/// How much of the sky above each point of a wall is left open by the ledges over it.
fn under_ledges(h: &[f32], texel: f32) -> Vec<f32> {
    (0..SIDE * SIDE)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % SIDE, i / SIDE);
            let steepest = (1..64).map(|k| (h[(y + k) % SIDE * SIDE + x] - h[i]) / (k as f32 * texel)).fold(0.0, f32::max);
            1.0 / (1.0 + 0.8 * steepest)
        })
        .collect()
}

/// Writes a texture that covers `metres`. Those of walls are darker under ledges.
fn save(name: &str, metres: f32, cloth: &Cloth, wall: bool) -> io::Result<()> {
    let texel = metres / SIDE as f32;
    let h = &cloth.height;
    let at = |x: i32, y: i32| h[wrap(y, SIDE as i32) as usize * SIDE + wrap(x, SIDE as i32) as usize];
    let blurs: Vec<(f32, Vec<f32>)> = [3, 9, 27].map(|reach| (reach as f32 * texel, blur(&blur(h, reach), reach))).into();
    let above = if wall { under_ledges(h, texel) } else { vec![1.0; SIDE * SIDE] };
    let (low, high) = h.iter().fold((f32::MAX, f32::MIN), |(low, high), &h| (low.min(h), high.max(h)));
    let pixels: Vec<([u8; 4], [u8; 4])> = (0..SIDE * SIDE)
        .into_par_iter()
        .map(|i| {
            let (x, y) = ((i % SIDE) as i32, (i / SIDE) as i32);
            let rise = Vec2::new(at(x + 1, y) - at(x - 1, y), at(x, y + 1) - at(x, y - 1)) / (2.0 * texel);
            let n = Vec3::new(-rise.x, -rise.y, 1.0).normalize();
            let hidden: f32 = blurs.iter().map(|(reach, blurred)| ((blurred[i] - h[i]) / reach).max(0.0) * 1.1).sum();
            let open = above[i] / (1.0 + hidden);
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            let srgb = |v: f32| byte(if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 });
            let c = cloth.color[i] * (0.55 + 0.45 * open);
            (
                [srgb(c.x), srgb(c.y), srgb(c.z), byte((h[i] - low) / (high - low).max(1e-6))],
                [byte(n.x * 0.5 + 0.5), byte(n.y * 0.5 + 0.5), byte(cloth.roughness[i]), byte(open)],
            )
        })
        .collect();
    let folder = Path::new("assets/textures");
    let colors: Vec<u8> = pixels.iter().flat_map(|p| p.0).collect();
    let shapes: Vec<u8> = pixels.iter().flat_map(|p| p.1).collect();
    picture::write(&folder.join(format!("ground_{name}_color.png")), SIDE, SIDE, 4, &colors)?;
    picture::write(&folder.join(format!("ground_{name}_shape.png")), SIDE, SIDE, 4, &shapes)?;
    let open = |i: usize| f32::from(shapes[i * 4 + 3]) / 255.0;
    let mean = cloth.color.iter().enumerate().map(|(i, &c)| c * (0.55 + 0.45 * open(i))).sum::<Vec3>() / (SIDE * SIDE) as f32;
    println!("ground_{name}: {metres} m, {:.3} m deep, mean colour {mean:.3}", high - low);
    Ok(())
}

fn cloth(of: impl Fn(Vec2) -> (f32, Vec3, f32) + Sync) -> Cloth {
    let all: Vec<(f32, Vec3, f32)> =
        (0..SIDE * SIDE).into_par_iter().map(|i| of(Vec2::new((i % SIDE) as f32 + 0.5, (i / SIDE) as f32 + 0.5) / SIDE as f32)).collect();
    Cloth {
        height: all.iter().map(|v| v.0).collect(),
        color: all.iter().map(|v| v.1).collect(),
        roughness: all.iter().map(|v| v.2).collect(),
    }
}

/// A wall of layered, broken rock, 11 m wide, seen from the front. Its colour is grey and even, so
/// each region can give it its own. Every edge is hard: soft waves would look like folds in cloth.
fn cliff() -> Cloth {
    const METRES: f32 = 11.0;
    let mut beds = vec![0.0f32];
    while beds[beds.len() - 1] < METRES - 0.4 {
        let thick = unit(hash(beds.len() as i32, 0, 10));
        beds.push(beds[beds.len() - 1] + 0.18 + 1.25 * thick * thick);
    }
    let all = beds[beds.len() - 1];
    beds.iter_mut().for_each(|y| *y /= all);
    cloth(|p| {
        let ragged = Vec2::new(layered(p, [26, 26], 5, 1), layered(p, [26, 26], 5, 2));
        let bent = p + 0.022 * Vec2::new(layered(p, [3, 3], 2, 3), layered(p, [3, 3], 2, 4)) + ragged * Vec2::new(0.012, 0.008);
        // Every few metres the beds have slipped, and they get thicker and thinner on their way.
        let slip = unit(hash(cells(p + ragged * Vec2::new(0.02, 0.0), [4, 2], 22).hash as i32, 1, 22)) - 0.5;
        let y = (bent.y + 0.05 * slip + 0.016 * noise(bent, [5, 9], 23)).rem_euclid(1.0);
        let b = beds.iter().rposition(|&start| start <= y).unwrap_or(0).min(beds.len() - 2) as i32;
        let (from, to) = ((y - beds[b as usize]) * METRES, (beds[b as usize + 1] - y) * METRES);
        let out = unit(hash(b, 1, 10)) - 0.5 + 0.8 * noise(p, [4, 3], 30 + b as u32);
        // Flat faces that lean in different ways, and meet in edges.
        let faces = |at: Vec2, count: [i32; 2], seed: u32, lean: f32| {
            let c = cells(at, count, seed);
            let h = |k: i32| unit(hash(c.hash as i32, k, seed)) - 0.5;
            (c.edge, h(1) + (c.from.x * h(2) + c.from.y * h(3)) * lean, h(4))
        };
        // Blocks belong to their bed, so joints end at the next one.
        let own = bent + Vec2::new(unit(hash(b, 2, 10)), 0.0);
        let (edge1, high1, tone1) = faces(own, [7, 9], 11, 1.6);
        let (edge2, high2, tone2) = faces(bent, [17, 25], 12, 1.8);
        let (edge3, high3, tone3) = faces(bent, [46, 62], 13, 2.0);
        let (_, high4, tone4) = faces(bent, [120, 160], 14, 2.0);
        // Some stretches have broken off freshly and are smooth, and others have crumbled.
        let broken = 0.25 + 0.75 * smoothstep(-0.15, 0.25, layered(p, [5, 6], 3, 15));
        let fine = layered(p, [64, 80], 4, 16);
        let parting = smoothstep(0.07, 0.0, from.min(to)) * smoothstep(-0.25, 0.20, noise(p, [9, 21], 17));
        let crack1 = smoothstep(0.030, 0.0, edge1) * smoothstep(-0.10, 0.25, layered(p, [6, 6], 3, 18));
        let crack2 = smoothstep(0.035, 0.0, edge2) * smoothstep(0.00, 0.30, layered(p, [9, 9], 3, 19));
        let crack3 = smoothstep(0.05, 0.0, edge3) * smoothstep(0.10, 0.35, layered(p, [12, 12], 3, 20));
        let height = 0.36 * out + 0.32 * high1 + broken * (0.19 * high2 + 0.080 * high3 + 0.022 * high4) + 0.045 * fine
            - 0.20 * parting
            - 0.16 * crack1
            - 0.07 * crack2
            - 0.03 * crack3;
        let stain = smoothstep(0.05, 0.40, layered(p, [5, 7], 4, 21));
        let light = 1.0 + 0.16 * tone1 + 0.22 * tone2 + 0.24 * tone3 + 0.20 * tone4 + 0.16 * out + 0.55 * fine;
        let tone = 0.33 * light * (1.0 - 0.45 * crack1) * (1.0 - 0.35 * parting) * (1.0 - 0.3 * crack2);
        let color = Vec3::splat(tone) * Vec3::new(1.02, 1.0, 0.97).lerp(Vec3::new(1.22, 1.02, 0.78), stain * 0.45);
        (height, color, 0.80 + 0.10 * fine)
    })
}

/// Weathered stone right in front of the eye, 3 m wide, the same in all directions: chipped faces,
/// hairline cracks, pits that rain has eaten, and grains.
fn stone() -> Cloth {
    cloth(|p| {
        let ragged = Vec2::new(layered(p, [30, 30], 5, 110), layered(p, [30, 30], 5, 111));
        let bent = p + 0.03 * Vec2::new(layered(p, [3, 3], 2, 112), layered(p, [3, 3], 2, 113)) + ragged * 0.010;
        let faces = |count: i32, seed: u32| {
            let c = cells(bent, [count, count], seed);
            let h = |k: i32| unit(hash(c.hash as i32, k, seed)) - 0.5;
            (c.edge, h(1) + (c.from.x * h(2) + c.from.y * h(3)) * 1.9, h(4))
        };
        let (edge1, high1, tone1) = faces(5, 114);
        let (edge2, high2, tone2) = faces(14, 115);
        let (_, high3, tone3) = faces(42, 116);
        let (_, high4, tone4) = faces(130, 117);
        let broken = smoothstep(-0.10, 0.25, layered(p, [5, 5], 3, 118));
        let crack1 = smoothstep(0.022, 0.0, edge1) * smoothstep(-0.15, 0.15, layered(p, [6, 6], 3, 119));
        let crack2 = smoothstep(0.025, 0.0, edge2) * smoothstep(0.05, 0.30, layered(p, [8, 8], 3, 120));
        // Pits stand in groups.
        let many = smoothstep(-0.05, 0.30, layered(p, [7, 7], 3, 121));
        let pit = |count: i32, seed: u32, share: f32| {
            let c = cells(p + ragged * 0.006, [count, count], seed);
            let wide = 0.14 + 0.24 * unit(hash(c.hash as i32, 1, seed));
            if unit(hash(c.hash as i32, 2, seed)) < share * many { smoothstep(wide, wide * 0.45, c.from.length()) } else { 0.0 }
        };
        let (pit1, pit2) = (pit(38, 122, 0.55), pit(95, 123, 0.7));
        let fine = layered(p, [48, 48], 5, 124);
        let grain = noise(p, [341, 341], 125);
        let speck = unit(hash((p.x * 512.0) as i32, (p.y * 512.0) as i32, 126));
        let height =
            0.075 * high1 + (0.25 + 0.75 * broken) * (0.036 * high2 + 0.014 * high3 + 0.004 * high4) + 0.016 * fine + 0.0012 * grain
                - 0.034 * crack1
                - 0.016 * crack2
                - 0.016 * pit1
                - 0.007 * pit2;
        let light = 1.0 + 0.14 * tone1 + 0.20 * tone2 + 0.22 * tone3 + 0.20 * tone4 + 0.70 * fine + 0.16 * grain;
        let dark = (1.0 - 0.55 * crack1) * (1.0 - 0.35 * crack2) * (1.0 - 0.45 * pit1) * (1.0 - 0.35 * pit2);
        // Crystals of calcite shine, and others are dark.
        let speck = if speck > 0.985 {
            1.45
        } else if speck < 0.02 {
            0.6
        } else {
            1.0
        };
        let tone = 0.30 * light * dark * speck;
        (height, Vec3::splat(tone) * Vec3::new(1.02, 1.0, 0.97), 0.80 + 0.12 * fine)
    })
}

/// The same rock from farther away, 64 m wide: beds of uneven thickness that stand out or are worn
/// back, broken into slabs. Edges come from the depth and hardly from drawn lines, or it would look
/// like a wall that somebody built.
fn wall() -> Cloth {
    const METRES: f32 = 64.0;
    // Where each bed begins, from 0 to 1.
    let mut beds = vec![0.0f32];
    while beds[beds.len() - 1] < METRES - 1.5 {
        let thick = unit(hash(beds.len() as i32, 0, 60));
        beds.push(beds[beds.len() - 1] + 1.0 + 6.5 * thick * thick);
    }
    let all = beds[beds.len() - 1];
    beds.iter_mut().for_each(|y| *y /= all);
    let count = beds.len() as i32 - 1;
    cloth(|p| {
        // Ragged down to a hand's breadth.
        let ragged = Vec2::new(layered(p, [22, 22], 6, 61), layered(p, [22, 22], 6, 62));
        let bent = p + Vec2::new(0.020 * layered(p, [4, 4], 3, 63), 0.045 * layered(p, [3, 3], 3, 64)) + ragged * Vec2::new(0.022, 0.013);
        // Beds get thicker and thinner on their way.
        let y = (bent.y + 0.022 * noise(bent, [6, 16], 65)).rem_euclid(1.0);
        let b = beds.iter().rposition(|&start| start <= y).unwrap_or(0).min(beds.len() - 2) as i32;
        let out = |b: i32| unit(hash(wrap(b, count), 1, 60)) - 0.5 + 0.7 * noise(p, [5, 3], 70 + wrap(b, count) as u32);
        let (from, to) = ((y - beds[b as usize]) * METRES, (beds[b as usize + 1] - y) * METRES);
        let parting = smoothstep(0.35, 0.0, from.min(to)) * smoothstep(-0.05, 0.35, noise(p, [7, 19], 66));
        let slab = |count: [i32; 2], seed: u32| {
            let c = cells(bent, count, seed);
            let h = |k: i32| unit(hash(c.hash as i32, k, seed)) - 0.5;
            (c.edge, h(1) + c.from.x * h(2) * 1.1 + c.from.y * (h(3) - 0.25) * 1.1, h(4))
        };
        let (edge1, high1, tone1) = slab([6, 13], 90);
        let (edge2, high2, tone2) = slab([15, 34], 91);
        let (_, high3, tone3) = slab([42, 84], 92);
        let (_, high4, _) = slab([110, 190], 93);
        // Long cracks run up through several beds.
        let long = cells(p + ragged * Vec2::new(0.030, 0.010) + Vec2::new(0.05 * layered(p, [3, 4], 3, 94), 0.0), [7, 2], 95);
        let crack = smoothstep(0.045, 0.0, long.edge) * smoothstep(0.0, 0.30, layered(p, [5, 5], 3, 96));
        let split = smoothstep(0.05, 0.0, edge1) * smoothstep(0.0, 0.35, layered(p, [6, 6], 3, 97));
        let split2 = smoothstep(0.06, 0.0, edge2) * smoothstep(0.08, 0.35, layered(p, [9, 9], 3, 98));
        let fine = layered(bent, [40, 74], 5, 99);
        // Some stretches are smooth faces, and others have crumbled.
        let broken = 0.35 + 0.65 * smoothstep(-0.20, 0.25, layered(p, [4, 6], 3, 100));
        let height = 2.0 * out(b) + 2.1 * high1 + broken * (1.25 * high2 + 0.55 * high3 + 0.20 * high4) + (0.3 + 0.5 * broken) * fine
            - 1.3 * crack
            - 0.6 * parting
            - 0.4 * split
            - 0.25 * split2;
        let light = 1.0 + 0.25 * tone1 + 0.25 * tone2 + 0.20 * tone3 + 0.25 * out(b) + 0.60 * fine;
        let tone = 0.31 * light * (1.0 - 0.45 * crack) * (1.0 - 0.25 * parting) * (1.0 - 0.20 * split);
        let stain = smoothstep(0.05, 0.40, layered(p, [5, 7], 4, 101));
        let color = Vec3::splat(tone) * Vec3::new(1.02, 1.0, 0.97).lerp(Vec3::new(1.20, 1.02, 0.80), stain * 0.5);
        (height, color, 0.80 + 0.10 * fine)
    })
}

/// Broken stones as they fall from a cliff. Smaller ones and grit fill what larger ones leave open.
fn scree() -> Cloth {
    cloth(|p| {
        let bent = p + 0.006 * Vec2::new(layered(p, [16, 16], 3, 31), layered(p, [16, 16], 3, 32));
        let grit = layered(p, [170, 170], 2, 33);
        let mut best = (0.004 * grit - 0.012, Vec3::new(0.150, 0.130, 0.106) * (1.0 + 0.7 * grit), 0.9);
        let sizes = [
            (330, 0.95, 0.009, 38),
            (150, 0.92, 0.022, 39),
            (70, 0.80, 0.045, 40),
            (36, 0.55, 0.080, 41),
            (17, 0.36, 0.15, 42),
            (8, 0.20, 0.27, 43),
        ];
        for (count, share, thick, seed) in sizes {
            let c = cells(bent, [count, count], seed);
            let h = |k: i32| unit(hash(c.hash as i32, k, seed));
            if h(1) > share {
                continue;
            }
            let gap = 0.03 + 0.13 * h(2);
            let up = ((c.edge - gap) / 0.20).clamp(0.0, 1.0);
            if up <= 0.0 {
                continue;
            }
            let round = (up * (2.0 - up)).sqrt();
            let tilt = c.from.dot(Vec2::from_angle(h(3) * 6.3)) * 0.9 * h(4);
            // They lie sunk in what is smaller.
            let high = thick * (round * (0.50 + 0.40 * h(5)) + tilt * round - 0.22) + thick.sqrt() * 0.012 * layered(p, [90, 90], 3, 34);
            if high > best.0 {
                let tone = (0.175 + 0.17 * h(6)) * (1.0 + 0.5 * layered(p, [50, 50], 4, 35 + seed));
                let warm = Vec3::new(1.0, 0.98, 0.94).lerp(Vec3::new(1.18, 0.98, 0.76), h(7) * h(7));
                best = (high, warm * tone, 0.80);
            }
        }
        best
    })
}

/// Stones that a river has rolled until they are round, from sand to the size of a head.
fn pebbles() -> Cloth {
    cloth(|p| {
        let bent = p + 0.004 * Vec2::new(layered(p, [24, 24], 2, 250), layered(p, [24, 24], 2, 251));
        let grit = layered(p, [230, 230], 2, 252);
        let mut best = (0.002 * grit - 0.004, Vec3::new(0.190, 0.165, 0.128) * (1.0 + 0.8 * grit), 0.85);
        // Large ones lie in groups.
        let many = smoothstep(-0.25, 0.25, layered(p, [3, 3], 3, 253));
        for (count, share, seed) in
            [(210, 0.95, 254), (104, 0.90, 255), (50, 0.80, 256), (24, 0.35 + 0.35 * many, 257), (11, 0.10 + 0.34 * many, 258)]
        {
            let c = cells(bent, [count, count], seed);
            let h = |k: i32| unit(hash(c.hash as i32, k, seed));
            if h(1) > share {
                continue;
            }
            let along = Vec2::from_angle(h(2) * TAU).rotate(c.from);
            let long = 1.0 + 0.7 * h(3);
            // Between an egg and a box, and never into its neighbour.
            let q = (along * Vec2::new(1.0, long)).abs() / (0.40 + 0.16 * h(4));
            let far = (q.x.powf(2.5) + q.y.powf(2.5)).powf(0.4).max(1.0 - c.edge * 3.2);
            if far >= 1.0 {
                continue;
            }
            let size = 2.4 / count as f32;
            let dome = (1.0 - far.powf(2.4)).sqrt();
            let high = size * (0.36 * dome * (0.75 + 0.35 * h(5)) - 0.10);
            if high > best.0 {
                let kind = h(6);
                let own = if kind < 0.42 {
                    Vec3::new(0.225, 0.222, 0.212)
                } else if kind < 0.68 {
                    Vec3::new(0.300, 0.262, 0.205)
                } else if kind < 0.86 {
                    Vec3::new(0.122, 0.128, 0.132)
                } else if kind < 0.95 {
                    Vec3::new(0.250, 0.165, 0.122)
                } else {
                    Vec3::new(0.480, 0.460, 0.425)
                };
                let speck = noise(p, [420, 420], 259);
                let mut tone = (0.78 + 0.44 * h(7)) * (1.0 + 0.20 * speck + 0.35 * layered(p, [60, 60], 3, 260 + seed));
                // A few have veins.
                if h(8) < 0.22 {
                    let across = along.x * 1.0 + 0.10 * noise(p, [90, 90], 261);
                    tone *= 1.0 + 0.9 * smoothstep(0.045, 0.015, (across - 0.08 * (h(9) - 0.5)).abs());
                }
                best = (high, own * tone, 0.52 + 0.2 * h(10));
            }
        }
        best
    })
}

/// Thick grass from above, 3 m wide: thousands of blades that lean in tufts.
fn meadow() -> Cloth {
    let ground = |p: Vec2| layered(p, [6, 6], 4, 50);
    let mut all = cloth(|p| (0.01 * ground(p), Vec3::new(0.022, 0.030, 0.009) * (1.0 + ground(p)), 0.9));
    let blades = 120_000;
    // Later blades stand higher, so they cover the earlier ones.
    for i in 0..blades {
        let luck = |k: i32| unit(hash(i, k, 51));
        let start = Vec2::new(luck(0), luck(1));
        let tuft = cells(start, [22, 22], 52);
        let lean = Vec2::from_angle(noise(start, [5, 5], 53) * 4.0 + (luck(2) - 0.5) * 2.2);
        let out = (tuft.from * 1.5 + lean * 0.5).normalize_or(Vec2::X);
        let dry = luck(3) < 0.055 + 0.05 * noise(start, [4, 4], 54).max(0.0);
        let long = (0.020 + 0.040 * luck(4)) * if dry { 1.3 } else { 1.0 };
        let curl = (luck(5) - 0.5) * 1.4;
        let level = i as f32 / blades as f32;
        let tall = 0.03 + 0.12 * level + 0.03 * (1.0 - tuft.from.length());
        let fresh = noise(start, [7, 7], 55) * 0.5 + 0.5;
        let green = Vec3::new(0.060, 0.115, 0.020).lerp(Vec3::new(0.115, 0.150, 0.034), fresh) * (0.75 + 0.5 * luck(6));
        let tone = if dry { Vec3::new(0.27, 0.215, 0.10) * (0.7 + 0.6 * luck(6)) } else { green };
        let steps = (long * SIDE as f32 * 1.5) as i32;
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let way = Vec2::from_angle(curl * t).rotate(out);
            let at = (start + way * long * t) * SIDE as f32;
            let wide = (1.5 * (1.0 - t * t)).max(0.5);
            let across = way.perp();
            let mut w = -wide;
            while w <= wide {
                let q = at + across * w;
                let j = wrap(q.y as i32, SIDE as i32) as usize * SIDE + wrap(q.x as i32, SIDE as i32) as usize;
                let high = tall * (0.35 + 0.65 * (t * (2.0 - t))) - 0.004 * (w / wide).powi(2);
                if high > all.height[j] {
                    all.height[j] = high;
                    all.color[j] = tone * (0.45 + 0.75 * t) * (0.55 + 0.6 * level);
                    all.roughness[j] = 0.62;
                }
                w += 0.6;
            }
        }
    }
    all
}

/// Draws something thin that lies on the ground: a needle, a stalk or a twig. `long` and `wide` are
/// shares of the texture, and `high` is where it lies.
#[allow(clippy::too_many_arguments)]
fn stalk(on: &mut Cloth, start: Vec2, way: Vec2, long: f32, wide: f32, curl: f32, high: f32, tone: Vec3) {
    let texels = wide * SIDE as f32;
    let steps = (long * SIDE as f32 * 1.5).max(1.0) as i32;
    for s in 0..steps {
        let t = s as f32 / steps as f32;
        let way = Vec2::from_angle(curl * t).rotate(way);
        let at = (start + way * long * t) * SIDE as f32;
        let mut w = -texels;
        while w <= texels {
            let across = w / texels.max(0.5);
            let q = at + way.perp() * w;
            let j = wrap(q.y as i32, SIDE as i32) as usize * SIDE + wrap(q.x as i32, SIDE as i32) as usize;
            let round = (1.0 - across * across).max(0.0).sqrt();
            let high = high + round * wide * 2.0;
            if high > on.height[j] {
                on.height[j] = high;
                on.color[j] = tone * (0.55 + 0.55 * round);
                on.roughness[j] = 0.75;
            }
            w += 0.6;
        }
    }
}

/// Draws a fallen leaf with its veins. It curls up at its edges.
#[allow(clippy::too_many_arguments)]
fn leaf(on: &mut Cloth, middle: Vec2, way: Vec2, long: f32, wide: f32, high: f32, curl: f32, tone: Vec3, seed: i32) {
    let reach = (long * 0.55 * SIDE as f32) as i32 + 1;
    let (x, y) = ((middle.x * SIDE as f32) as i32, (middle.y * SIDE as f32) as i32);
    for j in -reach..=reach {
        for i in -reach..=reach {
            let q = Vec2::new(i as f32, j as f32) / SIDE as f32;
            let u = q.dot(way) / long + 0.5;
            if !(0.0..1.0).contains(&u) {
                continue;
            }
            // Widest before the middle, with a tip and small teeth.
            let teeth = 1.0 + 0.07 * (u * 70.0).sin();
            let half = wide * 1.75 * u.powf(0.62) * (1.0 - u).powf(0.95) * teeth;
            let v = q.dot(way.perp()) / half.max(1e-5);
            if v.abs() > 1.0 {
                continue;
            }
            let rib = smoothstep(0.10, 0.03, (v * half / wide).abs());
            let veins = smoothstep(0.80, 1.0, ((u * 8.0 - v.abs() * 1.1) * TAU).cos());
            let at = high + curl * (v * v * 0.7 + (u - 0.5).powi(2)) + 0.0009 * rib - 0.0004 * veins;
            let k = wrap(y + j, SIDE as i32) as usize * SIDE + wrap(x + i, SIDE as i32) as usize;
            if at > on.height[k] {
                let spots = 1.0 - 0.45 * smoothstep(0.25, 0.5, noise(middle + q, [90, 90], 300 + seed as u32 % 7));
                on.height[k] = at;
                on.color[k] = tone * spots * (0.82 + 0.30 * rib + 0.10 * veins + 0.22 * v * v);
                on.roughness[k] = 0.62;
            }
        }
    }
}

/// Crumbs of soil of three sizes: how high they stand in metres, and how light they are.
fn crumbs(p: Vec2, seed: u32) -> (f32, f32) {
    let bent = p + 0.010 * Vec2::new(layered(p, [20, 20], 3, seed), layered(p, [20, 20], 3, seed + 1));
    let (mut high, mut tone) = (0.012 * layered(p, [8, 8], 4, seed + 2), 1.0 + 0.30 * layered(p, [7, 7], 4, seed + 3));
    for (count, tall, share) in [(46, 0.012, 0.45), (110, 0.006, 0.7), (260, 0.0028, 0.9)] {
        let c = cells(bent, [count, count], seed + count as u32);
        let h = |k: i32| unit(hash(c.hash as i32, k, seed));
        if h(1) < share {
            let dome = (1.0 - (c.from.length() / (0.38 + 0.3 * h(2))).powi(2)).max(0.0).sqrt();
            high += tall * dome * (0.5 + h(3));
            tone += (0.16 * dome + 0.18 * (h(4) - 0.5)) * dome.min(1.0);
        } else {
            tone -= 0.05;
        }
    }
    (high, tone * (1.0 + 0.22 * noise(p, [341, 341], seed + 9)))
}

/// Dry earth with small stones, thin cracks and dead stalks.
fn trail() -> Cloth {
    let mut all = cloth(|p| {
        let (high, tone) = crumbs(p, 310);
        let dusty = smoothstep(-0.2, 0.3, layered(p, [4, 4], 3, 330));
        let crack = cells(p + 0.02 * Vec2::new(layered(p, [12, 12], 4, 331), layered(p, [12, 12], 4, 332)), [13, 13], 333);
        let split = smoothstep(0.030, 0.0, crack.edge) * smoothstep(0.0, 0.25, layered(p, [5, 5], 3, 334));
        let mut best = (
            high - 0.010 * split,
            Vec3::new(0.128, 0.090, 0.054).lerp(Vec3::new(0.185, 0.142, 0.092), dusty) * tone * (1.0 - 0.6 * split),
            0.92,
        );
        for (count, share, seed) in [(150, 0.16, 335), (64, 0.15, 336), (27, 0.09, 337)] {
            let c = cells(p, [count, count], seed);
            let h = |k: i32| unit(hash(c.hash as i32, k, seed));
            if h(1) > share {
                continue;
            }
            let q = Vec2::from_angle(h(2) * TAU).rotate(c.from) * Vec2::new(1.0, 1.0 + 0.8 * h(3));
            let far = (q.length() * (1.0 + 0.25 * layered(p, [70, 70], 2, seed)) / (0.24 + 0.18 * h(4))).max(1.0 - c.edge * 3.0);
            if far < 1.0 {
                let size = 3.0 / count as f32;
                let stone = size * (0.26 * (1.0 - far.powi(3)).sqrt() - 0.05) + 0.006;
                if stone > best.0 {
                    let own = Vec3::new(0.205, 0.190, 0.165).lerp(Vec3::new(0.30, 0.26, 0.20), h(5));
                    best = (stone, own * (0.75 + 0.5 * h(6)) * (1.0 + 0.4 * layered(p, [50, 50], 3, 338)), 0.8);
                }
            }
        }
        best
    });
    for i in 0..1500 {
        let luck = |k: i32| unit(hash(i, k, 340));
        let tone = Vec3::new(0.30, 0.235, 0.130) * (0.55 + 0.6 * luck(5));
        let way = Vec2::from_angle(luck(2) * TAU);
        stalk(&mut all, Vec2::new(luck(0), luck(1)), way, 0.012 + 0.035 * luck(3), 0.0007, (luck(4) - 0.5) * 1.2, 0.012, tone);
    }
    all
}

/// The floor of a forest: dark humus under needles, twigs and leaves of last year.
fn soil() -> Cloth {
    let mut all = cloth(|p| {
        let (high, tone) = crumbs(p, 350);
        (high, Vec3::new(0.052, 0.036, 0.022) * tone, 0.92)
    });
    for i in 0..15_000 {
        let luck = |k: i32| unit(hash(i, k, 360));
        let at = Vec2::new(luck(0), luck(1));
        if noise(at, [5, 5], 361) < luck(6) * 1.4 - 0.9 {
            continue;
        }
        let tone = Vec3::new(0.150, 0.078, 0.036).lerp(Vec3::new(0.215, 0.135, 0.065), luck(5)) * (0.6 + 0.6 * luck(7));
        let way = Vec2::from_angle(luck(2) * TAU);
        stalk(&mut all, at, way, 0.010 + 0.012 * luck(3), 0.0005, (luck(4) - 0.5) * 0.7, 0.010 + 0.010 * luck(8), tone);
    }
    let kinds = [
        Vec3::new(0.215, 0.120, 0.052),
        Vec3::new(0.290, 0.180, 0.082),
        Vec3::new(0.135, 0.082, 0.045),
        Vec3::new(0.240, 0.105, 0.040),
        Vec3::new(0.175, 0.140, 0.095),
    ];
    let leaves = 3400;
    for i in 0..leaves {
        let luck = |k: i32| unit(hash(i, k, 370));
        let at = Vec2::new(luck(0), luck(1));
        // They gather in drifts.
        if noise(at, [4, 4], 371) < luck(9) * 1.5 - 0.85 {
            continue;
        }
        let level = i as f32 / leaves as f32;
        let tone = kinds[(luck(5) * 5.0) as usize % 5] * (0.55 + 0.35 * level + 0.35 * luck(6));
        let long = 0.017 + 0.018 * luck(3);
        let way = Vec2::from_angle(luck(2) * TAU);
        leaf(&mut all, at, way, long, long * (0.24 + 0.16 * luck(4)), 0.012 + 0.020 * level, (luck(7) - 0.25) * 0.012, tone, i);
    }
    for i in 0..260 {
        let luck = |k: i32| unit(hash(i, k, 380));
        let tone = Vec3::new(0.120, 0.092, 0.066).lerp(Vec3::new(0.190, 0.170, 0.140), luck(5)) * (0.7 + 0.5 * luck(6));
        let way = Vec2::from_angle(luck(2) * TAU);
        let long = 0.02 + 0.09 * luck(3) * luck(3);
        stalk(
            &mut all,
            Vec2::new(luck(0), luck(1)),
            way,
            long,
            0.0007 + 0.0014 * luck(7),
            (luck(4) - 0.5) * 0.7,
            0.024 + 0.010 * luck(8),
            tone,
        );
    }
    all
}

/// Cushions of moss made of tiny shoots, with humus and needles between them.
fn moss() -> Cloth {
    let mut all = cloth(|p| {
        let bent = p + 0.012 * Vec2::new(layered(p, [14, 14], 3, 390), layered(p, [14, 14], 3, 391));
        let cushion = |count: i32, seed: u32| {
            let c = cells(bent, [count, count], seed);
            let up = (c.edge * 2.2).min(1.0);
            (up * (2.0 - up)).sqrt() * (0.6 + 0.4 * unit(hash(c.hash as i32, 1, seed)))
        };
        let (wide, small) = (cushion(9, 392), cushion(26, 393));
        let shoot = |count: i32, seed: u32| {
            let c = cells(p, [count, count], seed);
            let turn = c.from.y.atan2(c.from.x) * 6.0 + unit(hash(c.hash as i32, 2, seed)) * TAU;
            let star = 1.0 - c.from.length() * (1.55 - 0.45 * turn.cos());
            (star.max(0.0), unit(hash(c.hash as i32, 1, seed)))
        };
        let ((big, luck), (tiny, _)) = (shoot(120, 394), shoot(230, 395));
        let bare = smoothstep(0.20, 0.42, layered(p, [5, 5], 4, 396) + 0.25 * (0.55 - wide));
        let (soil, tone) = crumbs(p, 397);
        let high = 0.030 * wide + 0.012 * small + 0.005 * big + 0.0025 * tiny;
        let light = (0.30 + 0.30 * wide * small + 0.62 * big + 0.30 * tiny) * (0.8 + 0.4 * luck);
        let fresh = smoothstep(-0.3, 0.3, layered(p, [3, 3], 3, 398));
        let green = Vec3::new(0.095, 0.120, 0.022).lerp(Vec3::new(0.150, 0.155, 0.030), fresh) * light * 1.25;
        let dirt = Vec3::new(0.056, 0.039, 0.024) * tone;
        (high * (1.0 - bare) + (soil - 0.004) * bare, green.lerp(dirt, bare), 0.88)
    });
    for i in 0..2600 {
        let luck = |k: i32| unit(hash(i, k, 400));
        let tone = Vec3::new(0.165, 0.092, 0.042).lerp(Vec3::new(0.230, 0.155, 0.080), luck(5)) * (0.6 + 0.6 * luck(6));
        let way = Vec2::from_angle(luck(2) * TAU);
        stalk(
            &mut all,
            Vec2::new(luck(0), luck(1)),
            way,
            0.010 + 0.014 * luck(3),
            0.0005,
            (luck(4) - 0.5) * 0.7,
            0.010 + 0.034 * luck(7),
            tone,
        );
    }
    all
}

/// Wet earth by the water: smooth lumps, shallow hollows that shine, and stones that stick out.
fn mud() -> Cloth {
    cloth(|p| {
        let bent = p + 0.02 * Vec2::new(layered(p, [6, 6], 3, 410), layered(p, [6, 6], 3, 411));
        let lumps = layered(bent, [10, 10], 5, 412);
        let folds = 1.0 - layered(bent, [17, 17], 3, 413).abs() * 3.0;
        let (crumb, tone) = crumbs(p, 414);
        let hollow = smoothstep(0.02, -0.22, lumps);
        let mut best = (
            0.034 * lumps.max(-0.20) + 0.004 * folds.max(0.0) + 0.45 * crumb * (1.0 - hollow),
            Vec3::new(0.100, 0.070, 0.038) * (1.0 + (tone - 1.0) * (1.0 - 0.7 * hollow)) * (1.0 - 0.30 * hollow),
            0.72 - 0.42 * hollow,
        );
        for (count, share, seed) in [(120, 0.10, 435), (48, 0.09, 436), (20, 0.06, 437)] {
            let c = cells(p, [count, count], seed);
            let h = |k: i32| unit(hash(c.hash as i32, k, seed));
            let q = Vec2::from_angle(h(2) * TAU).rotate(c.from) * Vec2::new(1.0, 1.0 + 0.7 * h(3));
            let far = (q.length() / (0.26 + 0.16 * h(4))).max(1.0 - c.edge * 3.0);
            if h(1) < share && far < 1.0 {
                let stone = 3.0 / count as f32 * (0.24 * (1.0 - far.powf(2.4)).sqrt() - 0.05) + 0.004;
                if stone > best.0 {
                    best = (stone, Vec3::new(0.165, 0.158, 0.145) * (0.6 + 0.8 * h(5)), 0.5);
                }
            }
        }
        best
    })
}

/// Dry sand: ripples of the wind that fork and end, dark grains in their valleys, and bits of shell.
fn sand() -> Cloth {
    cloth(|p| {
        let warp = layered(p, [4, 3], 3, 210) * 2.6 + layered(p, [14, 9], 2, 211) * 0.55;
        let phase = (p.x * 27.0 + warp).rem_euclid(1.0);
        // Long on the side of the wind, steep on the other.
        let ripple = if phase < 0.68 { smoothstep(0.0, 0.68, phase) } else { smoothstep(1.0, 0.68, phase) };
        let blown = 0.12 + 0.88 * smoothstep(-0.22, 0.22, layered(p, [3, 3], 3, 212));
        let dents = layered(p, [9, 9], 4, 213);
        let texel = ((p.x * SIDE as f32) as i32, (p.y * SIDE as f32) as i32);
        let grain = unit(hash(texel.0, texel.1, 214));
        let clump = noise(p, [300, 300], 215);
        let mut height = 0.0065 * ripple * blown + 0.016 * dents + 0.0009 * clump + 0.0007 * grain;
        let mut tone = 1.0 + 0.09 * clump + 0.16 * dents + 0.26 * (grain - 0.5) - 0.16 * (1.0 - ripple) * blown;
        if grain < 0.035 {
            tone *= 0.62;
        }
        let mut color = Vec3::new(0.480, 0.392, 0.268);
        let mut roughness = 0.90;
        for (count, seed, share, size) in [(31, 216, 0.10, 0.17), (74, 217, 0.13, 0.22)] {
            let c = cells(p, [count, count], seed);
            let luck = |i: i32| unit(hash(c.hash as i32, i, seed));
            if luck(1) > share {
                continue;
            }
            let turned = Vec2::from_angle(luck(2) * TAU).rotate(c.from) * Vec2::new(1.0, 1.3 + luck(3));
            let far = turned.length() / (size * (0.5 + 0.8 * luck(4)));
            let on = smoothstep(1.0, 0.82, far);
            if on > 0.0 {
                // Shells with fine ribs, and small stones.
                let shell = luck(5) < 0.55;
                let ribs = if shell { 0.90 + 0.10 * (turned.y.atan2(turned.x + size) * 34.0).sin() } else { 1.0 };
                let own = if shell {
                    Vec3::new(0.66, 0.59, 0.50).lerp(Vec3::new(0.62, 0.43, 0.34), luck(6))
                } else {
                    Vec3::splat(0.10 + 0.22 * luck(6))
                };
                color = color.lerp(own * ribs, on);
                tone += (1.0 - tone) * on;
                height += on * 0.055 / count as f32 * (1.0 - far * far).max(0.0).sqrt();
                roughness = 0.90 - 0.42 * on;
            }
        }
        (height, color * tone, roughness)
    })
}

/// Foam on water. The height tells where it lasts longest: spread evenly from 0 to 1, so that all
/// above `1 - x` covers the share `x`.
fn foam() -> Cloth {
    let mut cloth = cloth(|p| {
        let bent = p
            + 0.050 * Vec2::new(layered(p, [4, 4], 3, 230), layered(p, [4, 4], 3, 231))
            + 0.008 * Vec2::new(layered(p, [26, 26], 3, 232), layered(p, [26, 26], 3, 233));
        // Films between bubbles of all sizes: thin walls around holes, which close from the smallest on.
        let film = |count: i32, seed: u32| {
            let c = cells(bent, [count, count], seed);
            (1.0 - c.edge * 2.4 * (0.7 + 0.6 * unit(hash(c.hash as i32, 1, seed)))).clamp(0.0, 1.0).powf(1.6)
        };
        let patches = layered(p, [3, 3], 4, 234);
        let height = 0.42 * film(8, 235) + 0.32 * film(19, 236) + 0.20 * film(47, 237) + 0.13 * film(128, 238) + 0.42 * patches;
        (height, Vec3::splat(0.9), 0.6)
    });
    let mut order: Vec<usize> = (0..SIDE * SIDE).collect();
    order.par_sort_unstable_by(|&a, &b| cloth.height[a].total_cmp(&cloth.height[b]));
    for (rank, i) in order.into_iter().enumerate() {
        cloth.height[i] = rank as f32 / (SIDE * SIDE) as f32;
    }
    cloth
}

pub fn make() -> io::Result<()> {
    save("cliff", 11.0, &cliff(), true)?;
    save("stone", 3.0, &stone(), false)?;
    save("wall", 64.0, &wall(), true)?;
    save("scree", 5.0, &scree(), false)?;
    save("pebbles", 2.4, &pebbles(), false)?;
    save("trail", 3.0, &trail(), false)?;
    save("soil", 2.8, &soil(), false)?;
    save("moss", 2.4, &moss(), false)?;
    save("mud", 3.0, &mud(), false)?;
    save("meadow", 3.0, &meadow(), false)?;
    save("sand", 3.0, &sand(), false)?;
    save("foam", 7.0, &foam(), false)
}
