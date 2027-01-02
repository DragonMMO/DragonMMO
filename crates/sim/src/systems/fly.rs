//! Every dragon does what its muscles, the air and the ground make of its wish.

use bevy_ecs::prelude::*;
use defs::{Biting, Changeable, Diet, Grappling};
use dragon_core::glam::DVec3;
use flight::{Anatomy, Dragon, Mode, Style};

use crate::body::Body;
use crate::components::{Clock, Effects, Fighter, Hunt, Intent, Needs, Thirst};
use crate::grapple::Grip;
use crate::needs;
use crate::place::Place;
use crate::{Land, Moves, Reflexes};

pub(crate) fn run(
    (land, clock): (Res<Land>, Res<Clock>),
    (reflexes, moves): (Res<Reflexes>, Res<Moves>),
    (diet, biting, grappling): (Res<Diet>, Res<Biting>, Res<Grappling>),
    mut all: Query<(&Intent, &Hunt, &Needs, &Fighter, &Effects, &Grip, &mut Thirst, &mut Body)>,
) {
    all.par_iter_mut().for_each(|(intent, hunt, fed, fighter, effects, grip, mut thirst, mut body)| {
        let Body { anatomy, dragon, style } = &mut *body;
        let place = Place::new(&land.island, &land.trunks, dragon.position);
        if grip.moved() {
            // Whoever holds somebody moves with that one, and after it.
            return dragon.fights(&biting, &moves.0.dodging, anatomy, &fighter.intent);
        }
        let mut goal = intent.steer.goal(dragon, anatomy, &moves.0.feel);
        grip.bend(&grappling, dragon, anatomy, &mut goal);
        dragon.bears(anatomy, grip.weight());
        goal.go /= effects.times(Changeable::Weight);
        dragon.hunt(anatomy, &place, hunt.goes, hunt.aim.as_ref(), &mut goal);
        if thirst.drinks || thirst.drink.busy() {
            let pool = thirst.spot.filter(|_| thirst.drinks);
            dragon.drink(anatomy, &mut thirst.drink, pool, &mut goal);
        }
        dragon.fights(&biting, &moves.0.dodging, anatomy, &fighter.intent);
        let strength = dragon.reserve;
        match style {
            Style::Poses => dragon.soar(anatomy, &moves.0, &place, &goal),
            Style::Reflexes => {
                // Reflexes decide 30 times a second.
                if dragon.mode == Mode::Air && clock.tick.is_multiple_of(2) {
                    reflexes.0.decide(dragon, anatomy, &goal);
                }
                dragon.step(anatomy, &place, &goal);
            }
        }
        // A hungry one gets its strength back slowly.
        dragon.reserve = strength
            + (dragon.reserve - strength)
                * if dragon.reserve > strength {
                    needs::strength(&diet, fed.fed) * effects.times(Changeable::StrengthReturns)
                } else {
                    1.0
                };
        keep(&place, anatomy, dragon);
    });
}

/// How far from the middle of the world one can fly, in metres to the east and to the south.
const EDGE: f64 = 8192.0; // fixed: twice as far as the island reaches

/// Nobody leaves the world, not through its edge and not through its ground.
// fixed: this only happens when something went wrong, and nobody flies as high as that
fn keep(place: &Place, anatomy: &Anatomy, dragon: &mut Dragon) {
    let p = &mut dragon.position;
    *p = DVec3::new(p.x.clamp(-EDGE, EDGE), p.y.min(4000.0), p.z.clamp(-EDGE, EDGE));
    let island = place.island;
    if place.caved && !island.in_cave(*p) && f64::from(island.height(p.x, p.z)) > p.y + 0.5 {
        // Its middle went into the wall of the cave.
        *p = place.at;
        dragon.velocity *= 0.3;
    } else if !place.caved && p.y < f64::from(island.height(p.x, p.z)) {
        p.y = f64::from(island.height(p.x, p.z) + anatomy.stand * 0.5);
        dragon.velocity *= 0.5;
    }
}
