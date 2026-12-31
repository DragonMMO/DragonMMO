//! Drops of fire leave the mouth, fly, and slide over what they hit.

use bevy_ecs::prelude::*;
use defs::FireBreath;

use crate::Land;
use crate::body::Body;
use crate::breath::{Jet, Mouth};
use crate::components::BreathReserve;

pub(crate) fn run(land: Res<Land>, fire: Res<FireBreath>, mut all: Query<(&Body, &BreathReserve, &mut Jet)>) {
    all.par_iter_mut().for_each(|(body, breath, mut jet)| {
        let mouth = Mouth::new(&body.dragon.pose(), &body.anatomy, body.dragon.velocity);
        jet.step(&fire, &land, &body.anatomy, &mouth, breath.flame);
    });
}
