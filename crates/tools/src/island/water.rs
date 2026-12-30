//! Streams, the river and the lake: where they run, how high they stand, and the beds they cut.

use dragon_core::{lerp, smoothstep};
use glam::{DVec2, Vec2};
use world::island::{HALF, River};
use world::noise::layered;

use super::design::{self, LAKE_LEVEL, SEED};
use super::erosion::Flow;
use super::grid::Grid;

/// Square metres of land that make a stream.
const STREAM: f32 = 70_000.0;
/// Metres between the points of a river.
const STRIDE: f64 = 5.0;

#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub at: Vec2,
    pub level: f32,
    pub width: f32,
}

pub struct Rivers {
    pub lines: Vec<Vec<Point>>,
    /// The pieces of rivers in each square of the map, as a line and the number of its first point.
    near: Vec<Vec<(u32, u32)>>,
}

/// The nearest river to a place.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    /// Metres to the middle of the river.
    pub away: f32,
    pub level: f32,
    pub width: f32,
    /// Metres that it falls per metre.
    pub fall: f32,
}

const SQUARE: f32 = 32.0;
const ROW: usize = (2.0 * HALF / SQUARE) as usize;

impl Rivers {
    /// `flow` belongs to `coarse`, and heights come from `land`.
    pub fn find(coarse: &Grid, flow: &Flow, land: &Grid) -> Self {
        let count = coarse.v.len();
        let lake: Vec<bool> = (0..count).map(|i| design::lake(coarse.at(i)) < 1.0).collect();
        let runs = |i: usize| flow.area[i] > STREAM && !lake[i] && design::coast(coarse.at(i)) > -25.0;
        let mut fed = vec![false; count];
        for i in 0..count {
            if let Some(next) = flow.next(i)
                && runs(i)
                && !lake[next]
            {
                fed[next] = true;
            }
        }
        let trace = |start: usize| {
            let mut path = vec![start];
            while let Some(next) = flow.next(path[path.len() - 1]) {
                path.push(next);
                if !runs(next) {
                    break;
                }
            }
            path
        };
        let mut paths: Vec<Vec<usize>> = (0..count).filter(|&i| runs(i) && !fed[i]).map(trace).collect();
        // The one that leaves the lake comes first, because it carries the most.
        let outlet = (0..count).filter(|&i| lake[i]).filter_map(|i| Some((i, flow.next(i)?)));
        let outlet = outlet.filter(|&(_, next)| !lake[next]).max_by_key(|&(i, _)| flow.area[i] as u64);
        paths.sort_by_key(|path| std::cmp::Reverse(path.len()));
        if let Some((_, next)) = outlet {
            let path = trace(next);
            paths.retain(|other| other[0] != path[0]);
            paths.insert(0, path);
        }

        let mut taken = vec![false; count];
        let mut lines: Vec<Vec<Point>> = Vec::new();
        for (number, path) in paths.iter().enumerate() {
            let from_lake = number == 0 && outlet.is_some();
            let end = path.iter().position(|&i| taken[i]);
            let own = &path[..end.map_or(path.len(), |end| end + 1)];
            if own.len() < 18 {
                continue;
            }
            for &i in own {
                taken[i] = true;
            }
            let mut spots: Vec<(DVec2, f32)> = own.iter().map(|&i| (coarse.at(i), flow.area[i])).collect();
            if from_lake {
                let first = spots[0];
                let inwards = (design::LAKE - first.0).normalize();
                spots.insert(0, (first.0 + inwards * 30.0, first.1));
            }
            // Rounder than the grid, and winding where the land is flat.
            for _ in 0..14 {
                let old = spots.clone();
                for k in 1..spots.len() - 1 {
                    spots[k].0 = (old[k - 1].0 + 2.0 * old[k].0 + old[k + 1].0) / 4.0;
                }
            }
            let old = spots.clone();
            for k in 1..spots.len().saturating_sub(1) {
                let ends = smoothstep(0.0, 14.0, k.min(spots.len() - 1 - k) as f32);
                let across = (old[k + 1].0 - old[k - 1].0).normalize_or_zero().perp();
                let flat = smoothstep(0.10, 0.02, land.rise(old[k].0, 24.0).length());
                let size = 6.0 + 9.0 * width(old[k].1, from_lake);
                let wind = layered(old[k].0 / f64::from(size), 2, SEED + 61) * size * 0.32;
                spots[k].0 += across * f64::from(wind * flat * ends);
            }
            let joins = end.and_then(|_| nearest(&lines, spots[spots.len() - 1].0.as_vec2()));
            let line = level(&spots, land, from_lake, joins, lake[own[own.len() - 1]]);
            if line.len() > 4 {
                lines.push(line);
            }
        }

        let mut near = vec![Vec::new(); ROW * ROW];
        for (l, line) in lines.iter().enumerate() {
            for (k, pair) in line.windows(2).enumerate() {
                let reach = pair[0].width.max(pair[1].width) + 34.0;
                let low = ((pair[0].at.min(pair[1].at) - reach + HALF) / SQUARE).max(Vec2::ZERO).as_uvec2();
                let high = ((pair[0].at.max(pair[1].at) + reach + HALF) / SQUARE).as_uvec2();
                for z in low.y..=high.y.min(ROW as u32 - 1) {
                    for x in low.x..=high.x.min(ROW as u32 - 1) {
                        near[z as usize * ROW + x as usize].push((l as u32, k as u32));
                    }
                }
            }
        }
        Self { lines, near }
    }

    pub fn near(&self, p: DVec2) -> Option<Near> {
        let p = p.as_vec2();
        let cell = ((p + HALF) / SQUARE).as_uvec2().min(glam::UVec2::splat(ROW as u32 - 1));
        let mut best: Option<Near> = None;
        for &(l, k) in &self.near[cell.y as usize * ROW + cell.x as usize] {
            let [a, b] = [0, 1].map(|i| self.lines[l as usize][k as usize + i]);
            let t = ((p - a.at).dot(b.at - a.at) / a.at.distance_squared(b.at).max(1e-3)).clamp(0.0, 1.0);
            let width = lerp(a.width, b.width, t);
            let away = p.distance(a.at.lerp(b.at, t));
            // Where two meet, the one whose bank is nearer counts.
            if best.is_none_or(|best| away - width / 2.0 < best.away - best.width / 2.0) {
                best = Some(Near { away, level: lerp(a.level, b.level, t), width, fall: (a.level - b.level) / STRIDE as f32 });
            }
        }
        best
    }

    pub fn save(&self) -> Vec<River> {
        let point = |p: &Point| [p.at.x, p.level, p.at.y, p.width].map(|v| (v * 100.0).round() / 100.0);
        self.lines.iter().map(|line| River { line: line.iter().map(point).collect() }).collect()
    }
}

fn width(area: f32, from_lake: bool) -> f32 {
    (1.3 + 5.0 * (area / 1e6).sqrt()) * if from_lake { 1.25 } else { 1.0 }
}

fn nearest(lines: &[Vec<Point>], p: Vec2) -> Option<Point> {
    let all = lines.iter().flatten().copied();
    all.min_by(|a, b| a.at.distance_squared(p).total_cmp(&b.at.distance_squared(p)))
}

/// Points at even distances, with a water level that never rises on the way down.
fn level(spots: &[(DVec2, f32)], land: &Grid, from_lake: bool, joins: Option<Point>, to_lake: bool) -> Vec<Point> {
    let mut line: Vec<Point> = Vec::new();
    let mut left = 0.0;
    for pair in spots.windows(2) {
        let far = pair[0].0.distance(pair[1].0);
        while left < far {
            let t = left / far.max(1e-6);
            let at = pair[0].0.lerp(pair[1].0, t);
            let width = width(lerp(pair[0].1, pair[1].1, t as f32), from_lake);
            let side = (pair[1].0 - pair[0].0).normalize_or_zero().perp() * f64::from(width);
            let lowest = [-1.0, -0.5, 0.0, 0.5, 1.0].map(|s| land.linear(at + side * s));
            let level = lowest.into_iter().fold(f32::MAX, f32::min) - 0.3;
            line.push(Point { at: at.as_vec2(), level, width });
            left += STRIDE;
        }
        left -= far;
    }
    if let (Some(joins), Some(last)) = (joins, line.last_mut()) {
        last.at = joins.at;
    }
    let floor = joins.map_or(if to_lake { LAKE_LEVEL } else { 0.0 }, |point| point.level);
    let mut top = if from_lake { LAKE_LEVEL } else { f32::MAX };
    for point in &mut line {
        top = top.min(point.level).max(floor);
        point.level = top;
    }
    // Rapids instead of single steps. A mean of falling levels still falls.
    for _ in 0..2 {
        let old: Vec<f32> = line.iter().map(|point| point.level).collect();
        for k in 0..line.len() {
            let from = k.saturating_sub(2);
            let to = (k + 3).min(line.len());
            line[k].level = old[from..to].iter().sum::<f32>() / (to - from) as f32;
        }
    }
    if let Some(last) = line.last_mut() {
        last.level = floor.max(last.level.min(floor + 0.3));
    }
    if from_lake {
        let first = line[0].level;
        for (k, point) in line.iter_mut().take(12).enumerate() {
            point.level += (LAKE_LEVEL - 0.03 - first) * (1.0 - k as f32 / 12.0);
        }
    }
    line
}

/// Digs the beds of the rivers and the lake into the land.
pub fn dig(p: DVec2, land: f32, river: Option<Near>) -> f32 {
    let mut h = land;
    let lake = design::lake(p);
    if lake < 1.25 {
        let rough = layered(p / 17.0, 3, SEED + 67) * 0.5;
        let bed = LAKE_LEVEL - 0.25 - 15.0 * (1.0 - lake * lake).max(0.0).powf(0.85) + rough * smoothstep(1.0, 0.8, lake);
        // A gentle shore, and nowhere a gap that the lake could run out of.
        let out = (lake - 1.0) * 250.0;
        let shore = LAKE_LEVEL + 0.12 + out * 0.16 + (out - 12.0).max(0.0) * 1.5 + rough * smoothstep(1.0, 1.1, lake);
        h = if lake < 1.0 { bed } else { h.min(shore).max(LAKE_LEVEL + (out * 0.1).min(0.9 - (out - 20.0).max(0.0) * 0.3)) };
    }
    if let Some(river) = river {
        let half = river.width / 2.0;
        let depth = 0.35 + 0.085 * river.width;
        let out = river.away - half;
        if out < 0.0 {
            let t = river.away / half;
            let bed = river.level - depth * (1.0 - t * t * t) + 0.12 * layered(p / 2.7, 2, SEED + 71);
            // Out in the lake and the sea there is no bed.
            h = if lake < 1.0 || land < 0.0 { h.min(bed) } else { bed };
        } else if lake >= 1.0 {
            // Banks: not too steep, and never lower than the water.
            // Where it falls, it cuts a gorge.
            let cut = river.level + 0.10 + out * (0.42 + 4.0 * river.fall.max(0.0)) + (out - 5.0).max(0.0) * 0.6;
            let dam = river.level + 0.28 - (out - 5.0).max(0.0) * 0.55;
            h = h.min(cut);
            if design::coast(p) > 25.0 && river.fall < 0.15 {
                h = h.max(dam.min(cut));
            }
        }
    }
    h
}
