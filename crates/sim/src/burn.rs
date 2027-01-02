//! What dragons set on fire. Drops of their breath light the ground that they lie on and the trees that
//! they fly through, and so does the heat of their balls of fire. From there fire creeps on through dry grass until it has lost its heat.
//!
//! Only what catches fire costs anything. What burns already goes on by itself, see [`world::burns`].

use defs::FireSpread;
use dragon_core::glam::{DVec3, Vec3};
use world::burns::{HOTTEST, Mark, SQUARE, Square, Tree};
use world::noise::cell;
use world::trunks::Crown;

use crate::Land;
use crate::breath::Drop;
use crate::components::Burning;
use crate::fireball::Blast;

/// How well a place burns, from 0 to 1. Nothing if it is under water.
fn fuel(land: &Land, spread: &FireSpread, x: f64, z: f64) -> Option<f32> {
    let island = &land.island;
    let height = island.height(x, z);
    if island.water(x, z).is_some_and(|level| level > height) {
        return None;
    }
    // The tops of rock blocks are turf.
    // fixed: metres that no bump of the ground has
    if height > island.bare_height(x, z) + 0.3 {
        return Some(spread.turf_burns);
    }
    let ground = island.ground(x, z);
    Some(ground.iter().zip(spread.ground_burns).map(|(share, burns)| f32::from(*share) / f32::from(u8::MAX) * burns).sum::<f32>().min(1.0))
}

impl Burning {
    /// A square catches fire, if it can. `creeps` says that the fire came through the grass, which burns
    /// only once.
    pub fn light(&mut self, land: &Land, spread: &FireSpread, square: Square, heat: u8, creeps: bool, tick: u64) {
        let mark = self.burns.mark(square);
        if mark.burned() && creeps || !again(spread, mark, tick) {
            return;
        }
        let [x, z] = square.middle();
        let Some(fuel) = fuel(land, spread, x, z) else { return };
        let heat = if fuel < spread.poor_below { heat.min(3) } else { heat };
        self.burns.light(square, heat, tick);
        self.lit.land.push((square, heat));
        if mark.burned() || fuel < spread.poor_below {
            return;
        }
        for (i, (east, south)) in [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().enumerate() {
            let [goes, slow, cools] = cell(square.0 as i32, i as i32, 4711);
            let heat = heat - u8::from(cools < spread.cool_chance);
            if goes < spread.creep_chance * fuel
                && heat > 0
                && let Some(next) = square.beside(east, south)
            {
                self.later
                    .entry(tick + u64::from(spread.creep_ticks) + (slow * spread.creep_ticks_more) as u64)
                    .or_default()
                    .push((next, heat));
            }
        }
        // Low branches catch fire from the grass.
        if heat >= 4 && cell::<1>(square.0 as i32, 9, 4711)[0] < spread.low_branch_chance {
            let above = DVec3::new(x, f64::from(land.island.height(x, z)) + 2.0, z);
            self.warm(land, spread, &land.trunks.over(above), above, spread.tree_kindle_seconds * 0.5, tick);
        }
    }

    /// Trees whose crown a point is in get so many seconds nearer to burning, or burn on from there.
    pub fn warm(&mut self, land: &Land, spread: &FireSpread, crowns: &[Crown], p: DVec3, seconds: f32, tick: u64) {
        for crown in crowns {
            if self.burns.tree(crown.tree).is_none() {
                let warm = self.warm.entry(crown.tree).or_default();
                *warm += seconds;
                if *warm < spread.tree_kindle_seconds {
                    continue;
                }
                self.warm.remove(&crown.tree);
                self.shed(land, spread, crown, tick);
            }
            let at = p.as_vec3() - crown.foot;
            if let Some(tree) = Tree::lit(self.burns.tree(crown.tree), at, crown.height, tick) {
                self.burns.light_tree(crown.tree, tree.clone());
                self.lit.trees.push((crown.tree, tree));
            }
        }
    }

    /// Burning twigs fall from a tree and light the ground below.
    fn shed(&mut self, land: &Land, spread: &FireSpread, crown: &Crown, tick: u64) {
        for i in 0..spread.twigs as i32 {
            let [x, z, late] = cell::<3>(crown.tree as i32, i, 815).map(|x| x * 2.0 - 1.0);
            let at = crown.foot + Vec3::new(x, 0.0, z) * crown.radius * 0.8; // fixed: twigs grow inside of the crown
            if fuel(land, spread, at.x.into(), at.z.into()).is_some_and(|fuel| fuel > 0.2) // fixed: twigs go out on what hardly burns
                && let Some(square) = Square::at(at.x.into(), at.z.into())
            {
                self.later
                    .entry(tick + u64::from(spread.twig_ticks) + (late * spread.twig_ticks_more) as u64)
                    .or_default()
                    .push((square, 4));
            }
        }
    }

    /// A ball of fire lights the ground below it, hottest in its middle, and the trees that its heat reaches. It is hot
    /// enough for that as far as `wide`, in metres.
    // fixed: how ragged the edge of that is, and where in its heat it looks for trees
    pub fn blast(&mut self, land: &Land, spread: &FireSpread, blast: &Blast, wide: f32, tick: u64) {
        if land.island.in_cave(blast.at) {
            return;
        }
        let above = (blast.at.y - f64::from(land.island.height(blast.at.x, blast.at.z))) as f32;
        let round = (wide * wide - above * above).max(0.0).sqrt();
        let side = (round / SQUARE).ceil() as i32;
        for (east, south) in (-side..=side).flat_map(|east| (-side..=side).map(move |south| (east, south))) {
            let off = Vec3::new(east as f32, 0.0, south as f32) * SQUARE;
            let Some(square) = Square::at(blast.at.x + f64::from(off.x), blast.at.z + f64::from(off.z)) else { continue };
            let [ragged] = cell(square.0 as i32, 3, tick as u32);
            let out = off.length() / round + 0.45 * ragged;
            if out < 1.0 {
                self.light(land, spread, square, HOTTEST - (3.0 * out) as u8, false, tick);
            }
        }
        let around = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z, Vec3::Y, Vec3::ZERO];
        for at in around.map(|way| blast.at + (way * 0.7 * wide).as_dvec3()) {
            self.warm(land, spread, &land.trunks.over(at), at, 1.1 * spread.tree_kindle_seconds, tick);
        }
    }
}

/// Whether fire can light a square that has this mark. What burns already has to burn down first.
pub(crate) fn again(spread: &FireSpread, mark: Mark, tick: u64) -> bool {
    !mark.burned() || mark.age(tick).is_none_or(|age| age >= spread.relight_seconds)
}

/// The squares that one drop lights below it, if it [`reaches`] that, and how hot. `number` belongs to it in this tick.
// fixed: how a drop is spread over the squares below it, so that they look evenly lit
pub(crate) fn lights(spread: &FireSpread, drop: &Drop, size: f32, number: i32, tick: u64) -> impl Iterator<Item = (Square, u8)> {
    let (wide, at) = (patch(spread, drop, size), drop.at);
    (0..1 + (4.0 * size) as i32).filter_map(move |i| {
        let [far, turn, hot] = cell(number, i, tick as u32);
        let (x, z) = (turn * std::f32::consts::TAU).sin_cos();
        let off = Vec3::new(x, 0.0, z) * far.sqrt() * wide;
        let square = Square::at(at.x + f64::from(off.x), at.z + f64::from(off.z))?;
        Some((square, HOTTEST - (hot * 3.0) as u8))
    })
}

/// How far around a drop the land gets hot, in metres.
fn patch(spread: &FireSpread, drop: &Drop, size: f32) -> f32 {
    (spread.patch_begins + spread.patch_grows * drop.age) * size
}

/// Whether a drop is close enough to light the land below it, which is so high there.
// fixed: fire is a little higher than it is wide
pub(crate) fn reaches(spread: &FireSpread, drop: &Drop, size: f32, height: f32) -> bool {
    ((drop.at.y - f64::from(height)) as f32) < 0.2 + 0.6 * patch(spread, drop, size)
}
