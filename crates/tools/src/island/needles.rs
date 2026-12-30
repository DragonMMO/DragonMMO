//! Towers of rock with green tops, alone or in crowds.

use std::collections::HashMap;

use glam::DVec2;
use world::island::HALF;

use super::design::{self, NEEDLE_GAP, Needle, SEED, STACKS};
use super::erosion::Flow;
use super::grid::Grid;

/// Metres of the squares that say which needles are near.
const SQUARE: f64 = 64.0;

pub struct Needles {
    pub all: Vec<Needle>,
    near: HashMap<(i32, i32), Vec<u32>>,
}

impl Needles {
    /// `flow` belongs to `coarse`. Needles leave room for its rivers.
    pub fn find(coarse: &Grid, flow: &Flow) -> Self {
        let wet = |needle: &Needle| {
            let r = f64::from(needle.radius) + 8.0;
            let step = f64::from(coarse.step);
            let far = (r / step).ceil() as i32;
            (-far..=far).flat_map(|z| (-far..=far).map(move |x| DVec2::new(x.into(), z.into()))).any(|d| {
                let p = needle.at + d * step;
                let at = ((p + f64::from(HALF)) / step).round();
                let i = at.y as usize * coarse.side + at.x as usize;
                d.length() * step < r && design::coast(p) > 0.0 && flow.area[i] > 60_000.0
            })
        };
        let count = (f64::from(HALF) / NEEDLE_GAP) as i32;
        let mut all: Vec<Needle> = (-count..count).flat_map(|z| (-count..count).filter_map(move |x| design::needle(x, z))).collect();
        all.extend(
            STACKS
                .iter()
                .enumerate()
                .map(|(i, &[x, z, radius, top])| Needle::new(DVec2::new(x, z), radius as f32, top as f32, SEED + 400 + i as u32)),
        );
        all.retain(|needle| !wet(needle));
        let mut near: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, needle) in all.iter().enumerate() {
            let low = ((needle.at - needle.reach()) / SQUARE).floor().as_ivec2();
            let high = ((needle.at + needle.reach()) / SQUARE).floor().as_ivec2();
            for z in low.y..=high.y {
                for x in low.x..=high.x {
                    near.entry((x, z)).or_default().push(i as u32);
                }
            }
        }
        Self { all, near }
    }

    fn around(&self, p: DVec2) -> impl Iterator<Item = &Needle> {
        let at = (p / SQUARE).floor().as_ivec2();
        self.near.get(&(at.x, at.y)).into_iter().flatten().map(|&i| &self.all[i as usize])
    }

    /// The land with the needles on it.
    pub fn raise(&self, p: DVec2, land: f32) -> f32 {
        self.around(p).map(|needle| needle.height(p, land)).fold(land, f32::max)
    }

    /// 1 on a needle and 0 away from all.
    pub fn near(&self, p: DVec2) -> f32 {
        let far = |needle: &Needle| 1.2 - (p.distance(needle.at) as f32 / needle.radius).min(1.2);
        (self.around(p).map(far).fold(0.0, f32::max) * 3.0).min(1.0)
    }
}
