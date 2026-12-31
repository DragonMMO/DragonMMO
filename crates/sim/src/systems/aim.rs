//! Turns wishes into what the flight code needs to know: where the jaws and a ball of fire go, and whom to look at.

use bevy_ecs::prelude::*;
use defs::{Biting, Dodging, FireBreath, Fireball, Grappling, Healing};
use dragon_core::glam::Vec3;
use flight::Throw;

use crate::Id;
use crate::body::Body;
use crate::combat::{Shape, mark};
use crate::components::{BreathReserve, Fighter, Intent};
use crate::grapple::{self, Grip};

pub(crate) fn run(
    (rules, dodging, healing): (Res<Biting>, Res<Dodging>, Res<Healing>),
    (fire, ball, grappling): (Res<FireBreath>, Res<Fireball>, Res<Grappling>),
    mut all: Query<(Entity, &Id, &Intent, &Body, &BreathReserve, &Grip, &mut Fighter)>,
) {
    let shape =
        |(entity, id, _, body, _, _, fighter): (_, &Id, _, _, _, _, &Fighter)| Shape::new(&dodging, entity, id.0, body, fighter.beaten);
    let mut shapes: Vec<_> = all.iter().map(shape).collect();
    shapes.sort_by_key(|shape| shape.id);
    let mut intents = Vec::with_capacity(shapes.len());
    for own in &shapes {
        let Ok((_, _, wish, body, breath, grip, fighter)) = all.get(own.entity) else { continue };
        let Body { anatomy, dragon, .. } = body;
        let aim = wish.steer.aim;
        let look = if aim.is_finite() { aim.normalize_or(dragon.ahead()) } else { dragon.ahead() };
        // Nobody reaches whoever is on its back.
        let bite = (fighter.bite || fighter.tapped) && !fighter.beaten && !grip.carries();
        let with = grip.with().and_then(|with| shapes.iter().find(|shape| shape.id == with));
        let mark = match with {
            _ if !(bite || dragon.fight.winds() || dragon.fight.lunges()) => None,
            Some(other) => grapple::mark(other, dragon.fight.bites(), anatomy.size),
            None => mark(&rules, own, look, &shapes),
        };
        let again = if grip.rides() { grappling.cling_again } else { rules.bite_again_seconds };
        let foe = fighter.foe.and_then(|foe| shapes.iter().find(|shape| shape.id == foe));
        let off = foe.map(|foe| (foe.body.dragon.position - dragon.position).as_vec3());
        let off = off.filter(|off| off.length() < healing.foe_forgotten_beyond * anatomy.size);
        // Whoever breathes or throws fire looks where that goes.
        let throwing = dragon.fight.hurl.holds();
        let watched = foe.is_some_and(|foe| !foe.beaten) && breath.flame == Vec3::ZERO && !throwing;
        let watches = off.filter(|off| watched && off.length() < healing.foe_watched_within * anatomy.size);
        // It needs enough fire for the smallest one. When nothing is left, that is all, and the ball flies.
        // fixed: as good as nothing
        let enough = breath.fuel >= if throwing { 1e-4 } else { ball.ball_costs * ball.ball_least };
        let loaded = enough && (throwing || !breath.recharging(&fire));
        let hurl = fighter.throws_at.filter(|_| fighter.charges && !fighter.beaten && loaded && grip.with().is_none());
        // The small have less to fill, and are quicker at everything.
        let throw = hurl.map(|at| Throw {
            way: (at - dragon.throat(anatomy)).as_vec3(),
            charges: ball.ball_fills_seconds * anatomy.growth.sqrt(),
            least: ball.ball_least,
            again: ball.ball_again_seconds,
        });
        let intent = flight::Intent { bite, again, snap: fighter.dodge, aim: look, mark, watches, hurl: throw };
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
