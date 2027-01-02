//! Drops and balls of fire light what they touch, and fire creeps on through the grass.

use bevy_ecs::prelude::*;
use defs::{FireSpread, Fireball};
use dragon_core::glam::DVec3;
use dragon_core::{EntityId, TICK_RATE};
use world::burns::{Lit, SQUARE, Square};
use world::here::Here;
use world::trunks::Crown;

use crate::body::Body;
use crate::breath::{Drop, Jet};
use crate::burn::{again, lights, reaches};
use crate::components::{Burning, Clock, Deeds, Fireballs};
use crate::together::together;
use crate::{Id, Land, oil};

/// What a drop gets hot in this tick: squares of the land with how hot they burn, and trees.
struct Touch {
    at: DVec3,
    squares: Vec<(Square, u8)>,
    around: Vec<Crown>,
}

pub(crate) fn run(
    (land, spread, ball, clock): (Res<Land>, Res<FireSpread>, Res<Fireball>, Res<Clock>),
    fireballs: Res<Fireballs>,
    (mut burning, mut deeds): (ResMut<Burning>, ResMut<Deeds>),
    all: Query<(&Id, &Body, &Jet)>,
) {
    let tick = clock.tick;
    let burning = &mut *burning;
    burning.lit = Lit::default();
    for (square, heat) in burning.later.remove(&tick).unwrap_or_default() {
        burning.light(&land, &spread, square, heat, true, tick);
    }
    burning.warm.retain(|_, warm| {
        *warm -= spread.tree_cools;
        *warm > 0.0
    });
    // Always in the same order, also after a save was read.
    let mut dragons: Vec<(EntityId, f32, &[Drop])> =
        all.iter().map(|(id, body, jet)| (id.0, body.anatomy.growth, &jet.drops[..])).filter(|dragon| !dragon.2.is_empty()).collect();
    dragons.sort_by_key(|dragon| dragon.0);
    // Where the ground and the trees are never changes, so all dragons can look at once. Most of the land below a
    // breath burns already, and nobody has to light that.
    let burns = &burning.burns;
    let look = |here: &Here, (id, size): (EntityId, f32), (i, drop): (usize, &Drop)| {
        // Most of a jet on a meadow has no tree around it.
        // fixed: a drop is so near the mouth until then that only the dragon is in its way
        let around = if drop.age > 0.05 { land.trunks.over_here(here, drop.at) } else { Vec::new() };
        let squares = if reaches(&spread, drop, size, here.height(drop.at.x, drop.at.z)) {
            let all = lights(&spread, drop, size, (id.0 as i32) << 12 | i as i32, tick);
            all.filter(|(square, _)| again(&spread, burns.mark(*square), tick)).collect()
        } else {
            Vec::new()
        };
        (!squares.is_empty() || !around.is_empty()).then_some(Touch { at: drop.at, squares, around })
    };
    let turns = u64::from(spread.drop_turns);
    let touches = |who: (EntityId, f32), drops: &[Drop]| -> Vec<Touch> {
        let here = Here::new(&land.island);
        let turn = drops.iter().enumerate().filter(|(i, _)| (*i as u64 + tick).is_multiple_of(turns));
        turn.filter(|(_, drop)| !land.island.in_cave(drop.at)).filter_map(|drop| look(&here, who, drop)).collect()
    };
    let touched = together(&dragons, 4, |(id, size, drops)| touches((*id, *size), drops));
    for ((id, ..), touches) in dragons.iter().zip(touched) {
        for Touch { at, squares, around } in touches {
            let before = burning.lit.land.len();
            for (square, heat) in squares {
                burning.light(&land, &spread, square, heat, false, tick);
            }
            deeds.burned(*id, at, SQUARE * SQUARE * (burning.lit.land.len() - before) as f32);
            burning.warm(&land, &spread, &around, at, turns as f32 / TICK_RATE as f32, tick);
        }
    }
    for blast in &fireballs.blasts {
        let before = burning.lit.land.len();
        burning.blast(&land, &spread, blast, oil::reach(blast.oil, ball.heat_kindles), tick);
        deeds.burned(blast.by, blast.at, SQUARE * SQUARE * (burning.lit.land.len() - before) as f32);
    }
    burning.burns.cool(tick);
}
