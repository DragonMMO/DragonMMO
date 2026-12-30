//! Rivers and rain.
//!
//! [`rivers`] solves the usual law of river erosion: a river cuts faster the more water it carries
//! and the steeper it runs. Together with slow uplift this makes real valleys and crests, and it
//! says where the rivers are. [`rain`] then lets single drops carve the small gullies.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use glam::{DVec2, Vec2};
use rayon::prelude::*;
use world::noise::{hash, unit};

use super::grid::Grid;

const AROUND: [(isize, isize); 8] = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];
const NONE: u32 = u32::MAX;

/// Where the water of each sample goes.
pub struct Flow {
    /// Samples from the sea upwards, each after the one that it flows into.
    pub order: Vec<u32>,
    /// The next sample downstream. [`u32::MAX`] at the sea.
    pub to: Vec<u32>,
    /// Square metres of land that drain through each.
    pub area: Vec<f32>,
}

impl Flow {
    pub fn next(&self, i: usize) -> Option<usize> {
        (self.to[i] != NONE).then_some(self.to[i] as usize)
    }
}

/// Finds a way to the sea from everywhere, across hollows too, which it fills to their brim.
pub fn flow(land: &mut Grid, sea: &[bool], seed: u32) -> Flow {
    let side = land.side as isize;
    let count = land.v.len();
    let mut heap = BinaryHeap::with_capacity(count / 8);
    let mut seen = vec![false; count];
    let mut done = vec![false; count];
    let mut order = Vec::with_capacity(count);
    let mut to = vec![NONE; count];
    // Heights as whole numbers of 0.1 mm, which sort without surprises.
    let key = |height: f32| (f64::from(height) * 1e4) as i64;
    for i in 0..count {
        if sea[i] {
            seen[i] = true;
            heap.push(Reverse((key(land.v[i]), i as u32)));
        }
    }
    while let Some(Reverse((_, i))) = heap.pop() {
        let i = i as usize;
        done[i] = true;
        order.push(i as u32);
        let (x, z) = (i as isize % side, i as isize / side);
        let mut best = 0.0;
        for (k, (dx, dz)) in AROUND.into_iter().enumerate() {
            let (nx, nz) = (x + dx, z + dz);
            if nx < 0 || nz < 0 || nx >= side || nz >= side {
                continue;
            }
            let n = (nz * side + nx) as usize;
            let far = land.step * if k < 4 { 1.0 } else { std::f32::consts::SQRT_2 };
            if !seen[n] {
                seen[n] = true;
                land.v[n] = land.v[n].max(land.v[i] + 1e-3 * far);
                heap.push(Reverse((key(land.v[n]), n as u32)));
            } else if done[n] && !sea[i] {
                // A little luck keeps rivers from following the grid.
                let luck = 0.75 + 0.5 * unit(hash(i as i32, k as i32, seed));
                let steep = ((land.v[i] - land.v[n]) / far).max(1e-7) * luck;
                if steep > best {
                    best = steep;
                    to[i] = n as u32;
                }
            }
        }
    }
    let mut area = vec![land.step * land.step; count];
    for &i in order.iter().rev() {
        if to[i as usize] != NONE {
            area[to[i as usize] as usize] += area[i as usize];
        }
    }
    Flow { order, to, area }
}

pub struct Rivers<'a> {
    pub uplift: &'a Grid,
    /// How easily water cuts into the ground, around 1.
    pub soft: &'a Grid,
    /// Samples that keep their height, such as the lake.
    pub fixed: &'a [Option<f32>],
    pub sea: &'a [bool],
    /// Steepest slope that a place keeps at some height.
    pub hold: &'a (dyn Fn(DVec2, f32) -> f32 + Sync),
}

/// Square metres that a stream needs before it cuts a bed.
const SPRING: f32 = 260.0;
/// How fast soil creeps downhill. It rounds the low hills, while bare rock keeps its edges.
const CREEP: f32 = 330.0;

pub fn rivers(land: &mut Grid, with: &Rivers, years: f32, rounds: u32) {
    let side = land.side;
    let count = land.v.len();
    let slopes = |land: &Grid| -> Vec<f32> { (0..count).into_par_iter().map(|i| (with.hold)(land.at(i), land.v[i])).collect() };
    let mut hold = slopes(land);
    let mut fresh = vec![u32::MAX; count];
    for round in 0..rounds {
        let flow = flow(land, with.sea, round);
        if round % 8 == 7 {
            hold = slopes(land);
        }
        for &i in &flow.order {
            let i = i as usize;
            fresh[i] = round;
            if let Some(height) = with.fixed[i] {
                land.v[i] = height;
                continue;
            }
            let Some(next) = flow.next(i) else { continue };
            let straight = i % side == next % side || i / side == next / side;
            let far = land.step * if straight { 1.0 } else { std::f32::consts::SQRT_2 };
            let cut = (flow.area[i] - SPRING).max(0.0).sqrt() * with.soft.v[i] * years / far;
            let height = (land.v[i] + with.uplift.v[i] * years + cut * land.v[next]) / (1.0 + cut);
            // The lowest neighbours on both axes are done already. No slope between them may be too
            // steep, whichever way it faces.
            let lower = |a: usize, b: usize| {
                let get = |n: usize| if fresh[n] == round { land.v[n] } else { f32::MAX };
                get(a).min(get(b))
            };
            let (x, z) = (i % side, i / side);
            let across = lower(i - (x > 0) as usize, i + (x + 1 < side) as usize);
            let along = lower(i - side * (z > 0) as usize, i + side * (z + 1 < side) as usize);
            land.v[i] = height.min(steepest(across, along, hold[i] * land.step));
        }
        creep(land, with, years);
    }
}

/// The highest that a place can be beside two neighbours on different axes, if the ground between
/// them rises by `rise` from one sample to the next.
fn steepest(a: f32, b: f32, rise: f32) -> f32 {
    let (low, high) = (a.min(b), a.max(b));
    if low == f32::MAX {
        f32::MAX
    } else if high - low >= rise {
        low + rise
    } else {
        (low + high + (2.0 * rise * rise - (high - low).powi(2)).sqrt()) / 2.0
    }
}

fn creep(land: &mut Grid, with: &Rivers, years: f32) {
    let side = land.side;
    let much = CREEP * years / (land.step * land.step);
    let times = (much / 0.2).ceil();
    let share = much / times;
    for _ in 0..times as u32 {
        let from = land.v.clone();
        land.v.par_chunks_mut(side).enumerate().skip(1).take(side - 2).for_each(|(z, row)| {
            for (x, height) in row.iter_mut().enumerate().take(side - 1).skip(1) {
                let i = z * side + x;
                if with.sea[i] || with.fixed[i].is_some() {
                    continue;
                }
                let h = from[i];
                let around = from[i - 1] + from[i + 1] + from[i - side] + from[i + side];
                let bare = dragon_core::smoothstep(110.0, 420.0, h);
                *height = h + (around - 4.0 * h) * share * (1.0 - 0.93 * bare);
            }
        });
    }
}

/// Lets drops run down and carry earth with them. `rock` says how hard the ground is, from 0 to 1.
pub fn rain(land: &mut Grid, drops_per_square: f32, rock: &Grid, seed: u32) {
    // Drops stay in their own square, and squares of one round never touch. So the result is the
    // same however many threads there are.
    const SQUARE: usize = 256;
    const STEPS: usize = 60;
    let side = land.side;
    for (round, (ox, oz)) in [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().enumerate() {
        let shift = |o: usize| o * SQUARE / 2;
        let starts: Vec<(usize, usize)> = (shift(oz)..side.saturating_sub(SQUARE))
            .step_by(SQUARE)
            .flat_map(|z| (shift(ox)..side.saturating_sub(SQUARE)).step_by(SQUARE).map(move |x| (x, z)))
            .collect();
        let from = &*land;
        let squares: Vec<Vec<f32>> = starts
            .par_iter()
            .map(|&(x0, z0)| {
                let mut h = vec![0.0; SQUARE * SQUARE];
                for z in 0..SQUARE {
                    let at = (z0 + z) * side + x0;
                    h[z * SQUARE..][..SQUARE].copy_from_slice(&from.v[at..at + SQUARE]);
                }
                let drops = (drops_per_square * (SQUARE * SQUARE / 4) as f32) as i32;
                let seed = seed ^ hash(x0 as i32, z0 as i32, round as u32);
                for drop in 0..drops {
                    let luck = |k| unit(hash(drop, k, seed));
                    let start = Vec2::new(luck(0), luck(1)) * (SQUARE / 2) as f32 + (SQUARE / 4) as f32;
                    let hard = rock.v[(z0 + start.y as usize) * side + x0 + start.x as usize];
                    run(&mut h, SQUARE, start, land_step(from), hard, STEPS);
                }
                h
            })
            .collect();
        for (&(x0, z0), h) in starts.iter().zip(&squares) {
            for z in 0..SQUARE {
                let at = (z0 + z) * side + x0;
                land.v[at..at + SQUARE].copy_from_slice(&h[z * SQUARE..][..SQUARE]);
            }
        }
    }
}

fn land_step(land: &Grid) -> f32 {
    land.step
}

fn run(h: &mut [f32], side: usize, start: Vec2, step: f32, hard: f32, steps: usize) {
    let (mut p, mut way, mut speed, mut water, mut load) = (start, Vec2::ZERO, 1.0f32, 1.0f32, 0.0f32);
    let look = |h: &[f32], p: Vec2| {
        let (x, z) = (p.x as usize, p.y as usize);
        let (u, v) = (p.x.fract(), p.y.fract());
        let i = z * side + x;
        let (a, b, c, d) = (h[i], h[i + 1], h[i + side], h[i + side + 1]);
        let height = (a * (1.0 - u) + b * u) * (1.0 - v) + (c * (1.0 - u) + d * u) * v;
        let rise = Vec2::new((b - a) * (1.0 - v) + (d - c) * v, (c - a) * (1.0 - u) + (d - b) * u);
        (height, rise / step)
    };
    let add = |h: &mut [f32], p: Vec2, much: f32| {
        let (x, z) = (p.x as usize, p.y as usize);
        let (u, v) = (p.x.fract(), p.y.fract());
        let i = z * side + x;
        h[i] += much * (1.0 - u) * (1.0 - v);
        h[i + 1] += much * u * (1.0 - v);
        h[i + side] += much * (1.0 - u) * v;
        h[i + side + 1] += much * u * v;
    };
    for _ in 0..steps {
        let (height, rise) = look(h, p);
        if height < 0.5 {
            break;
        }
        way = (way * 0.35 - rise * 0.65).normalize_or_zero();
        if way == Vec2::ZERO {
            break;
        }
        let next = p + way;
        let limit = (side - 3) as f32;
        if next.min_element() < 2.0 || next.max_element() > limit {
            break;
        }
        let fall = height - look(h, next).0;
        let room = (fall / step).max(0.012) * speed * water * 2.6;
        if fall < 0.0 || load > room {
            // It leaves earth behind, and fills hollows no higher than their brim.
            let much = if fall < 0.0 { (-fall).min(load) } else { (load - room) * 0.18 };
            load -= much;
            add(h, p, much);
        } else {
            let much = ((room - load) * 0.24 * (1.0 - 0.72 * hard)).min(fall * 0.5);
            load += much;
            // Spread out, or drops would drill holes.
            for (dx, dz, share) in [(0.0, 0.0, 0.4), (1.0, 0.0, 0.15), (-1.0, 0.0, 0.15), (0.0, 1.0, 0.15), (0.0, -1.0, 0.15)] {
                add(h, p + Vec2::new(dx, dz), -much * share);
            }
        }
        speed = (speed * speed + fall.max(0.0) * 0.8).sqrt().min(6.0) * 0.96;
        water *= 0.975;
        p = next;
    }
}
