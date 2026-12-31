//! Square grids of numbers over the whole island and the sea around it.

use glam::{DVec2, Vec2};
use rayon::prelude::*;

/// The part of the world that belongs to this island reaches from minus this to this.
pub const HALF: f32 = 4096.0;
/// Samples in a row that are 1 m apart, squares of ground in a row, and levels of water.
pub const SIDE: usize = 2 * HALF as usize + 1;
pub const GROUND_SIDE: usize = HALF as usize;
pub const LEVEL_SIDE: usize = GROUND_SIDE + 1;

#[derive(Clone)]
pub struct Grid {
    pub side: usize,
    /// Metres between neighbours.
    pub step: f32,
    pub v: Vec<f32>,
}

impl Grid {
    /// Samples from edge to edge of the map, `step` metres apart.
    pub fn new(step: f32, of: impl Fn(DVec2) -> f32 + Sync) -> Self {
        let side = (2.0 * HALF / step) as usize + 1;
        let mut v = vec![0.0; side * side];
        v.par_chunks_mut(side).enumerate().for_each(|(z, row)| {
            for (x, value) in row.iter_mut().enumerate() {
                *value = of(place(x, z, step));
            }
        });
        Self { side, step, v }
    }

    pub fn at(&self, i: usize) -> DVec2 {
        place(i % self.side, i / self.side, self.step)
    }

    fn find(&self, p: DVec2) -> (usize, usize, Vec2) {
        let at = ((p + f64::from(HALF)) / f64::from(self.step)).clamp(DVec2::ZERO, DVec2::splat((self.side - 1) as f64));
        let first = at.floor().min(DVec2::splat((self.side - 2) as f64));
        (first.x as usize, first.y as usize, (at - first).as_vec2())
    }

    /// Straight lines between samples.
    pub fn linear(&self, p: DVec2) -> f32 {
        let (x, z, t) = self.find(p);
        let i = z * self.side + x;
        let top = self.v[i] + (self.v[i + 1] - self.v[i]) * t.x;
        let bottom = self.v[i + self.side] + (self.v[i + self.side + 1] - self.v[i + self.side]) * t.x;
        top + (bottom - top) * t.y
    }

    /// Smooth curves through the samples.
    pub fn smooth(&self, p: DVec2) -> f32 {
        let (x, z, t) = self.find(p);
        let last = self.side as isize - 1;
        let get = |i: isize, j: isize| {
            let x = (x as isize + i).clamp(0, last) as usize;
            let z = (z as isize + j).clamp(0, last) as usize;
            self.v[z * self.side + x]
        };
        let row = |j: isize| curve([get(-1, j), get(0, j), get(1, j), get(2, j)], t.x);
        curve([row(-1), row(0), row(1), row(2)], t.y)
    }

    /// The same land with other distances between samples.
    pub fn resample(&self, step: f32) -> Self {
        Self::new(step, |p| self.smooth(p))
    }

    /// Rise per metre east and south.
    pub fn rise(&self, p: DVec2, reach: f64) -> Vec2 {
        let (x, z) = (DVec2::X * reach, DVec2::Y * reach);
        Vec2::new(self.linear(p + x) - self.linear(p - x), self.linear(p + z) - self.linear(p - z)) / (2.0 * reach as f32)
    }

    /// Without crests that are narrower than about twice `reach` samples. Slopes stay as they are, and
    /// so does everything that stands out by less than `bump`.
    pub fn without_combs(&self, reach: isize, bump: f32) -> Self {
        let last = self.side as isize - 1;
        let disc: Vec<(isize, isize)> = (-reach..=reach)
            .flat_map(|z| (-reach..=reach).map(move |x| (x, z)))
            .filter(|(x, z)| x * x + z * z <= reach * reach + 1)
            .collect();
        let pass = |from: &[f32], pick: fn(f32, f32) -> f32| {
            let mut to = vec![0.0; from.len()];
            to.par_chunks_mut(self.side).enumerate().for_each(|(z, row)| {
                for (x, value) in row.iter_mut().enumerate() {
                    let at = |&(dx, dz): &(isize, isize)| {
                        from[(z as isize + dz).clamp(0, last) as usize * self.side + (x as isize + dx).clamp(0, last) as usize]
                    };
                    *value = disc.iter().map(at).reduce(pick).unwrap_or(from[z * self.side + x]);
                }
            });
            to
        };
        let open = pass(&pass(&self.v, f32::min), f32::max);
        Self { v: self.v.iter().zip(open).map(|(&h, open)| h.min(open + bump)).collect(), ..*self }
    }

    /// Averages over a square of `reach` samples to each side.
    pub fn blur(&self, reach: usize) -> Self {
        let pass = |from: &[f32]| {
            let mut turned = vec![0.0; from.len()];
            turned.par_chunks_mut(self.side).enumerate().for_each(|(x, column)| {
                let get = |z: isize| from[z.clamp(0, self.side as isize - 1) as usize * self.side + x];
                let r = reach as isize;
                let mut sum: f64 = (-r..=r).map(|z| f64::from(get(z))).sum();
                for (z, value) in column.iter_mut().enumerate() {
                    *value = (sum / (2 * r + 1) as f64) as f32;
                    sum += f64::from(get(z as isize + r + 1)) - f64::from(get(z as isize - r));
                }
            });
            turned
        };
        Self { v: pass(&pass(&self.v)), ..*self }
    }
}

fn place(x: usize, z: usize, step: f32) -> DVec2 {
    DVec2::new(x as f64, z as f64) * f64::from(step) - f64::from(HALF)
}

fn curve([a, b, c, d]: [f32; 4], t: f32) -> f32 {
    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
}
