//! Fire hurts the dragons that it touches, and they burn for a while.

use bevy_ecs::prelude::*;
use defs::{FireHarm, Healing};
use dragon_core::glam::DVec3;
use dragon_core::{EntityId, TICK};
use flight::Mode;

use crate::Id;
use crate::body::Body;
use crate::breath::Jet;
use crate::combat::{CATCHES, harm, heat};
use crate::components::{Clock, Fighter};

/// Fire looks for whom it hits only in each of so many ticks.
const LOOKS: u64 = 4;

pub(crate) fn run(
    (rules, healing, clock): (Res<FireHarm>, Res<Healing>, Res<Clock>),
    bodies: Query<(&Id, &Body, &Jet)>,
    mut all: Query<(&Id, &Body, &mut Fighter)>,
) {
    struct Fire<'a> {
        id: EntityId,
        mass: f32,
        jet: &'a Jet,
        middle: DVec3,
        wide: f64,
    }
    let fires = bodies.iter().filter_map(|(id, body, jet)| {
        let drops = &jet.drops;
        let middle = drops.iter().map(|drop| drop.at).sum::<DVec3>() / drops.len().max(1) as f64;
        let wide = drops.iter().map(|drop| drop.at.distance_squared(middle)).reduce(f64::max)?.sqrt();
        Some(Fire { id: id.0, mass: body.anatomy.mass, jet, middle, wide })
    });
    let mut fires: Vec<_> = fires.collect();
    if fires.is_empty() {
        return;
    }
    fires.sort_by_key(|fire| fire.id);
    all.par_iter_mut().for_each(|(id, body, mut fighter)| {
        // Not all in the same tick.
        if fighter.beaten || body.dragon.mode == Mode::Water || !(clock.tick + id.0.0).is_multiple_of(LOOKS) {
            return;
        }
        for fire in fires.iter().filter(|fire| fire.id != id.0) {
            let near = fire.wide + f64::from((CATCHES.0[1] + CATCHES.1) * body.anatomy.size);
            if fire.middle.distance_squared(body.dragon.position) > near * near {
                continue;
            }
            let heat = heat(fire.jet, body);
            if heat > 0.0 {
                fighter.hurt(harm(&healing, rules.fire_damage, fire.mass, body.anatomy.mass) * heat * LOOKS as f32 * TICK as f32);
                fighter.scorches = harm(&healing, rules.burning_damage, fire.mass, body.anatomy.mass);
                fighter.burns_for = if fighter.beaten { 0.0 } else { rules.burning_seconds };
                fighter.foe = Some(fire.id);
            }
        }
    });
}
