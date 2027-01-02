//! Turns wishes into what the flight code needs to know: where jaws, claws and a ball of fire go, and whom to look at.

use bevy_ecs::prelude::*;
use defs::{Act, Biting, Clawing, Dodging, FireBreath, Fireball, Grappling, Healing};
use dragon_core::glam::Vec3;
use flight::strike::REACHES;
use flight::{Swipe, Throw, rake};

use crate::Id;
use crate::body::Body;
use crate::combat::{Shape, mark};
use crate::components::{BreathReserve, Effects, Fighter, Intent};
use crate::grapple::{self, Grip};
use crate::together::together;

pub(crate) fn run(
    (rules, claws, dodging, healing): (Res<Biting>, Res<Clawing>, Res<Dodging>, Res<Healing>),
    (fire, ball, grappling): (Res<FireBreath>, Res<Fireball>, Res<Grappling>),
    mut all: Query<(Entity, &Id, &Intent, &Body, &BreathReserve, &Effects, &Grip, &mut Fighter)>,
) {
    let shape = |(entity, id, _, body, _, _, _, fighter): (_, &Id, _, _, _, _, _, &Fighter)| {
        Shape::new(&dodging, entity, id.0, body, fighter.beaten)
    };
    let mut shapes: Vec<_> = all.iter().map(shape).collect();
    shapes.sort_by_key(|shape| shape.id);
    // Everybody only looks at the others.
    let intent = |own: &Shape| {
        let (_, _, wish, body, breath, effects, grip, fighter) = all.get(own.entity).ok()?;
        let Body { anatomy, dragon, .. } = body;
        let aim = wish.steer.aim;
        let look = if aim.is_finite() { aim.normalize_or(dragon.ahead()) } else { dragon.ahead() };
        // Nobody reaches whoever is on its back.
        let bite = (fighter.bite || fighter.tapped) && !fighter.beaten && !effects.stops(Act::Jaws) && !grip.carries();
        let swipe = (fighter.swipe || fighter.swiped) && !fighter.beaten && !effects.stops(Act::Claws) && !grip.carries();
        let with = grip.with().and_then(|with| shapes.iter().find(|shape| shape.id == with));
        let bitten = match with {
            _ if !(bite || dragon.fight.winds() || dragon.fight.lunges()) => None,
            Some(other) => grapple::mark(other, dragon.fight.bites(), anatomy.size),
            None => mark(own, look, REACHES, [rules.bite_helps_within, rules.bite_front_within], &shapes),
        };
        let swipe = (swipe || dragon.fight.rake.winds(anatomy)).then(|| Swipe {
            again: claws.claw_again_seconds,
            costs: if grip.rides() { claws.rake_costs } else { claws.claw_costs },
            winds: if grip.rides() { claws.rake_winds } else { claws.claw_winds },
            cuts: if grip.rides() { claws.rake_cuts } else { claws.claw_cuts },
            mark: match with {
                Some(other) => grapple::mark(other, dragon.fight.rake.count(), anatomy.size),
                None => mark(own, look, rake::REACHES, [claws.claw_helps_within, claws.claw_front_within], &shapes),
            },
        });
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
        let hurl = fighter
            .throws_at
            .filter(|_| fighter.charges && !fighter.beaten && !effects.stops(Act::Fire) && loaded && grip.with().is_none());
        // The small have less to fill, and are quicker at everything.
        let throw = hurl.map(|at| Throw {
            way: (at - dragon.throat(anatomy)).as_vec3(),
            charges: ball.ball_fills_seconds * anatomy.growth.sqrt(),
            least: ball.ball_least,
            again: ball.ball_again_seconds,
            winds: ball.ball_winds,
            throws: ball.ball_throws,
            fades: ball.ball_fades_seconds,
            aside: ball.ball_aside,
        });
        let intent = flight::Intent {
            bite,
            again,
            snap: fighter.dodge.filter(|_| !effects.stops(Act::Dodge)),
            aim: look,
            mark: bitten,
            watches,
            hurl: throw,
            swipe,
        };
        // Jaws and claws take turns, so a press for one waits until the other one is done.
        // fixed: with nothing left to wait for, it bites at once
        let soon = |waits: f32| (0.01..rules.presses_early).contains(&waits);
        let early = [
            soon(dragon.fight.waits()) || dragon.fight.rake.cuts(anatomy),
            soon(dragon.fight.rake.waits()) || dragon.fight.winds() || dragon.fight.lunges(),
        ];
        Some((own.entity, intent, off.is_some(), early))
    };
    for (entity, intent, near, early) in together(&shapes, 4, intent).into_iter().flatten() {
        let Ok((.., mut fighter)) = all.get_mut(entity) else { continue };
        fighter.intent = intent;
        fighter.dodge = None;
        // A press that comes a little too early still counts.
        fighter.tapped &= early[0];
        fighter.swiped &= early[1];
        if !near {
            fighter.foe = None;
        }
    }
}
