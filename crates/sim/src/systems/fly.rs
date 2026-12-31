//! Every dragon does what its muscles, the air and the ground make of its wish.

use bevy_ecs::prelude::*;
use dragon_core::glam::DVec3;
use flight::{Anatomy, Dragon, Mode, Style};
use world::island::HALF;

use defs::Diet;

use crate::body::Body;
use crate::components::{Clock, Hunt, Intent, Needs};
use crate::needs;
use crate::place::Place;
use crate::{Land, Moves, Reflexes};

pub(crate) fn run(
    (land, clock): (Res<Land>, Res<Clock>),
    (reflexes, moves, diet): (Res<Reflexes>, Res<Moves>, Res<Diet>),
    mut all: Query<(&Intent, &Hunt, &Needs, &mut Body)>,
) {
    all.par_iter_mut().for_each(|(intent, hunt, fed, mut body)| {
        let Body { anatomy, dragon, style } = &mut *body;
        let place = Place { island: &land.island, trunks: &land.trunks, at: dragon.position, caved: land.island.in_cave(dragon.position) };
        let mut goal = intent.steer.goal(dragon, anatomy, &moves.0.feel);
        dragon.hunt(&moves.0.feel, anatomy, &place, hunt.goes, hunt.aim.as_ref(), &mut goal);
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
        dragon.reserve =
            strength + (dragon.reserve - strength) * if dragon.reserve > strength { needs::strength(&diet, fed.fed) } else { 1.0 };
        keep(&place, anatomy, dragon);
    });
}

/// Nobody leaves the world, not through its edge and not through its ground.
// fixed: this only happens when something went wrong, and nobody flies as high as that
fn keep(place: &Place, anatomy: &Anatomy, dragon: &mut Dragon) {
    let edge = f64::from(HALF) * 2.0;
    let p = &mut dragon.position;
    *p = DVec3::new(p.x.clamp(-edge, edge), p.y.min(4000.0), p.z.clamp(-edge, edge));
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
