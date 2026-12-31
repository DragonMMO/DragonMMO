//! What dragons set on fire. Drops of their breath light the ground that they lie on and the trees that
//! they fly through. From there fire creeps on through dry grass until it has lost its heat.
//!
//! Only what catches fire costs anything. What burns already goes on by itself, see [`world::burns`].

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use dragon_core::EntityId;
use dragon_core::glam::{DVec3, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use world::burns::{Burns, HOTTEST, Lit, SQUARE, Square, Tree};
use world::noise::cell;
use world::trunks::Crown;

use crate::breath::{Drop, Spray};
use crate::combat::Rules;
use crate::fireball::{Blast, Fireballs};
use crate::{Body, Breath, Clock, Id, Land, oil};

/// Each drop only counts in one of so many ticks.
const TURNS: u64 = 3;
/// Seconds until something that burns can be lit once more.
const AGAIN: f32 = 1.6;
/// How well each ground burns, in the order of [`world::tile::Material`].
const FUEL: [f32; world::tile::MATERIALS] = [1.0, 0.5, 0.8, 0.0, 0.05, 0.0, 0.0, 0.3];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Resource)]
pub(crate) struct Fire {
    pub burns: Burns,
    /// What caught fire in this tick.
    pub lit: Lit,
    /// Where it creeps to next, by tick.
    later: BTreeMap<u64, Vec<(Square, u8)>>,
    /// Trees that are in the fire but don't burn yet, and for how many seconds.
    warm: BTreeMap<u32, f32>,
}

/// How well a place burns, from 0 to 1. Nothing if it is under water.
fn fuel(land: &Land, x: f64, z: f64) -> Option<f32> {
    let island = &land.island;
    let height = island.height(x, z);
    if island.water(x, z).is_some_and(|level| level > height) {
        return None;
    }
    // The tops of rock blocks are turf.
    if height > island.bare_height(x, z) + 0.3 {
        return Some(0.7);
    }
    let ground = island.ground(x, z);
    Some(ground.iter().zip(FUEL).map(|(share, burns)| f32::from(*share) / 255.0 * burns).sum::<f32>().min(1.0))
}

impl Fire {
    /// A square catches fire, if it can. `creeps` says that the fire came through the grass, which burns
    /// only once.
    fn light(&mut self, land: &Land, spray: &Spray, square: Square, heat: u8, creeps: bool, tick: u64) {
        let mark = self.burns.mark(square);
        if mark.burned() && (creeps || mark.age(tick).is_some_and(|age| age < AGAIN)) {
            return;
        }
        let [x, z] = square.middle();
        let Some(fuel) = fuel(land, x, z) else { return };
        let heat = if fuel < 0.1 { heat.min(3) } else { heat };
        self.burns.light(square, heat, tick);
        self.lit.land.push((square, heat));
        if mark.burned() || fuel < 0.1 {
            return;
        }
        for (i, (east, south)) in [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().enumerate() {
            let [goes, slow, cools] = cell(square.0 as i32, i as i32, 4711);
            let heat = heat - u8::from(cools < 0.6);
            if goes < spray.creeps * fuel
                && heat > 0
                && let Some(next) = square.beside(east, south)
            {
                self.later.entry(tick + 10 + (slow * 45.0) as u64).or_default().push((next, heat));
            }
        }
        // Low branches catch fire from the grass.
        if heat >= 4 && cell::<1>(square.0 as i32, 9, 4711)[0] < 0.08 {
            let above = DVec3::new(x, f64::from(land.island.height(x, z)) + 2.0, z);
            self.warm(land, spray, &land.trunks.over(above), above, spray.kindles * 0.5, tick);
        }
    }

    /// Trees whose crown a point is in get so many seconds nearer to burning, or burn on from there.
    fn warm(&mut self, land: &Land, spray: &Spray, crowns: &[Crown], p: DVec3, seconds: f32, tick: u64) {
        for crown in crowns {
            if self.burns.tree(crown.tree).is_none() {
                let warm = self.warm.entry(crown.tree).or_default();
                *warm += seconds;
                if *warm < spray.kindles {
                    continue;
                }
                self.warm.remove(&crown.tree);
                self.shed(land, crown, tick);
            }
            let at = p.as_vec3() - crown.foot;
            if let Some(tree) = Tree::lit(self.burns.tree(crown.tree), at, crown.height, tick) {
                self.burns.light_tree(crown.tree, tree.clone());
                self.lit.trees.push((crown.tree, tree));
            }
        }
    }

    /// Burning twigs fall from a tree and light the ground below.
    fn shed(&mut self, land: &Land, crown: &Crown, tick: u64) {
        for i in 0..6 {
            let [x, z, late] = cell::<3>(crown.tree as i32, i, 815).map(|x| x * 2.0 - 1.0);
            let at = crown.foot + Vec3::new(x, 0.0, z) * crown.radius * 0.8;
            if fuel(land, at.x.into(), at.z.into()).is_some_and(|fuel| fuel > 0.2)
                && let Some(square) = Square::at(at.x.into(), at.z.into())
            {
                self.later.entry(tick + 260 + (late * 160.0) as u64).or_default().push((square, 4));
            }
        }
    }

    /// What one drop does to what is below it. `number` belongs to it in this tick.
    fn touch(&mut self, land: &Land, spray: &Spray, drop: &Drop, size: f32, number: i32, tick: u64) {
        let wide = (0.3 + 1.6 * drop.age) * size;
        let above = (drop.at.y - f64::from(land.island.height(drop.at.x, drop.at.z))) as f32;
        if above < 0.2 + 0.6 * wide {
            for i in 0..1 + (4.0 * size) as i32 {
                let [far, turn, hot] = cell(number, i, tick as u32);
                let (x, z) = (turn * std::f32::consts::TAU).sin_cos();
                let off = Vec3::new(x, 0.0, z) * far.sqrt() * wide;
                if let Some(square) = Square::at(drop.at.x + f64::from(off.x), drop.at.z + f64::from(off.z)) {
                    self.light(land, spray, square, HOTTEST - (hot * 3.0) as u8, false, tick);
                }
            }
        }
    }
}

impl Fire {
    /// A ball of fire lights the ground below it, hottest in its middle, and the trees that its heat reaches. It is hot
    /// enough for that as far as `wide`, in metres.
    fn blast(&mut self, land: &Land, spray: &Spray, blast: &Blast, wide: f32, tick: u64) {
        if land.island.in_cave(blast.at) {
            return;
        }
        let above = (blast.at.y - f64::from(land.island.height(blast.at.x, blast.at.z))) as f32;
        let round = (wide * wide - above * above).max(0.0).sqrt();
        let side = (round / SQUARE).ceil() as i32;
        for (east, south) in (-side..=side).flat_map(|east| (-side..=side).map(move |south| (east, south))) {
            let off = Vec3::new(east as f32, 0.0, south as f32) * SQUARE;
            let Some(square) = Square::at(blast.at.x + f64::from(off.x), blast.at.z + f64::from(off.z)) else { continue };
            // Its edge is ragged.
            let [ragged] = cell(square.0 as i32, 3, tick as u32);
            let out = off.length() / round + 0.45 * ragged;
            if out < 1.0 {
                self.light(land, spray, square, HOTTEST - (3.0 * out) as u8, false, tick);
            }
        }
        let around = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z, Vec3::Y, Vec3::ZERO];
        for at in around.map(|way| blast.at + (way * 0.7 * wide).as_dvec3()) {
            self.warm(land, spray, &land.trunks.over(at), at, 1.1 * spray.kindles, tick);
        }
    }
}

/// Fire creeps on, and drops light what they touch.
pub(crate) fn burn(
    (land, spray, rules, clock): (Res<Land>, Res<Spray>, Res<Rules>, Res<Clock>),
    balls: Res<Fireballs>,
    mut fire: ResMut<Fire>,
    all: Query<(&Id, &Body, &Breath)>,
) {
    let tick = clock.tick;
    let fire = &mut *fire;
    fire.lit = Lit::default();
    for (square, heat) in fire.later.remove(&tick).unwrap_or_default() {
        fire.light(&land, &spray, square, heat, true, tick);
    }
    fire.warm.retain(|_, warm| {
        *warm -= 0.01;
        *warm > 0.0
    });
    // Always in the same order, also after a save was read.
    let mut dragons: Vec<(EntityId, f32, &[Drop])> = all
        .iter()
        .map(|(id, body, breath)| (id.0, body.anatomy.growth, &breath.jet.drops[..]))
        .filter(|dragon| !dragon.2.is_empty())
        .collect();
    dragons.sort_by_key(|dragon| dragon.0);
    // Where trees are never changes, so all dragons can look at once.
    let look = |(i, drop): (usize, &Drop)| {
        // Most of a jet on a meadow has no tree around it.
        let around = if drop.age > 0.05 { land.trunks.over(drop.at) } else { Vec::new() };
        (i, *drop, around)
    };
    let touches = |drops: &[Drop]| -> Vec<(usize, Drop, Vec<Crown>)> {
        let turn = drops.iter().enumerate().filter(|(i, _)| (*i as u64 + tick).is_multiple_of(TURNS));
        turn.filter(|(_, drop)| !land.island.in_cave(drop.at)).map(look).collect()
    };
    let touches: Vec<_> = dragons.par_iter().with_min_len(4).map(|(.., drops)| touches(drops)).collect();
    for ((id, size, _), touches) in dragons.into_iter().zip(touches) {
        for (i, drop, around) in touches {
            fire.touch(&land, &spray, &drop, size, (id.0 as i32) << 12 | i as i32, tick);
            fire.warm(&land, &spray, &around, drop.at, TURNS as f32 / 60.0, tick);
        }
    }
    for blast in &balls.blasts {
        fire.blast(&land, &spray, blast, oil::reach(blast.oil, rules.fireball.kindles), tick);
    }
    fire.burns.cool(tick);
}
