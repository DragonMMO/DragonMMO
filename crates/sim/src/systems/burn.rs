//! Drops and balls of fire light what they touch, and fire creeps on through the grass.

use bevy_ecs::prelude::*;
use defs::{FireSpread, Fireball};
use dragon_core::{EntityId, TICK_RATE};
use world::burns::Lit;
use world::here::Here;
use world::trunks::Crown;

use crate::body::Body;
use crate::breath::{Drop, Jet};
use crate::burn::reaches;
use crate::components::{Burning, Clock, Fireballs};
use crate::together::together;
use crate::{Id, Land, oil};

pub(crate) fn run(
    (land, spread, ball, clock): (Res<Land>, Res<FireSpread>, Res<Fireball>, Res<Clock>),
    fireballs: Res<Fireballs>,
    mut burning: ResMut<Burning>,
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
    // Where the ground and the trees are never changes, so all dragons can look at once.
    let look = |here: &Here, size: f32, (i, drop): (usize, &Drop)| {
        // Most of a jet on a meadow has no tree around it.
        // fixed: a drop is so near the mouth until then that only the dragon is in its way
        let around = if drop.age > 0.05 { land.trunks.over_here(here, drop.at) } else { Vec::new() };
        let low = reaches(&spread, drop, size, here.height(drop.at.x, drop.at.z));
        (low || !around.is_empty()).then_some((i, *drop, low, around))
    };
    let turns = u64::from(spread.drop_turns);
    let touches = |size: f32, drops: &[Drop]| -> Vec<(usize, Drop, bool, Vec<Crown>)> {
        let here = Here::new(&land.island);
        let turn = drops.iter().enumerate().filter(|(i, _)| (*i as u64 + tick).is_multiple_of(turns));
        turn.filter(|(_, drop)| !land.island.in_cave(drop.at)).filter_map(|drop| look(&here, size, drop)).collect()
    };
    let touches = together(&dragons, 4, |(_, size, drops)| touches(*size, drops));
    for ((id, size, _), touches) in dragons.into_iter().zip(touches) {
        for (i, drop, low, around) in touches {
            if low {
                burning.touch(&land, &spread, &drop, size, (id.0 as i32) << 12 | i as i32, tick);
            }
            burning.warm(&land, &spread, &around, drop.at, turns as f32 / TICK_RATE as f32, tick);
        }
    }
    for blast in &fireballs.blasts {
        burning.blast(&land, &spread, blast, oil::reach(blast.oil, ball.heat_kindles), tick);
    }
    burning.burns.cool(tick);
}
