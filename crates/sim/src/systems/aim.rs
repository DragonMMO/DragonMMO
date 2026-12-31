//! Turns wishes into what the flight code needs to know: where the jaws go, and whom to look at.

use bevy_ecs::prelude::*;
use defs::{Biting, Dodging, Healing};
use dragon_core::glam::Vec3;

use crate::Id;
use crate::body::Body;
use crate::combat::{Shape, mark};
use crate::components::{BreathReserve, Fighter, Intent};

pub(crate) fn run(
    (rules, dodging, healing): (Res<Biting>, Res<Dodging>, Res<Healing>),
    mut all: Query<(Entity, &Id, &Intent, &Body, &BreathReserve, &mut Fighter)>,
) {
    let mut shapes: Vec<_> =
        all.iter().map(|(entity, id, _, body, _, fighter)| Shape::new(&dodging, entity, id.0, body, fighter.beaten)).collect();
    shapes.sort_by_key(|shape| shape.id);
    let mut intents = Vec::with_capacity(shapes.len());
    for own in &shapes {
        let Ok((_, _, wish, body, breath, fighter)) = all.get(own.entity) else { continue };
        let Body { anatomy, dragon, .. } = body;
        let aim = wish.steer.aim;
        let look = if aim.is_finite() { aim.normalize_or(dragon.ahead()) } else { dragon.ahead() };
        let bite = (fighter.bite || fighter.tapped) && !fighter.beaten;
        let mark = if bite || dragon.fight.winds() || dragon.fight.lunges() { mark(&rules, own, look, &shapes) } else { None };
        let foe = fighter.foe.and_then(|foe| shapes.iter().find(|shape| shape.id == foe));
        let off = foe.map(|foe| (foe.body.dragon.position - dragon.position).as_vec3());
        let off = off.filter(|off| off.length() < healing.foe_forgotten_beyond * anatomy.size);
        // Whoever breathes fire looks where that goes.
        let watched = foe.is_some_and(|foe| !foe.beaten) && breath.flame == Vec3::ZERO;
        let watches = off.filter(|off| watched && off.length() < healing.foe_watched_within * anatomy.size);
        let intent = flight::Intent { bite, again: rules.bite_again_seconds, snap: fighter.dodge, aim: look, mark, watches };
        // fixed: with nothing left to wait for, it bites at once
        let early = (0.01..rules.presses_early).contains(&dragon.fight.waits());
        intents.push((own.entity, intent, off.is_some(), early));
    }
    for (entity, intent, near, early) in intents {
        let Ok((.., mut fighter)) = all.get_mut(entity) else { continue };
        fighter.intent = intent;
        fighter.dodge = None;
        // A press that comes a little too early still counts.
        fighter.tapped &= early;
        if !near {
            fighter.foe = None;
        }
    }
}
