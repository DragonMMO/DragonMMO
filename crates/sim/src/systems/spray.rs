//! Drops of fire leave the mouth, fly, slide over what they hit, and cling to dragons.

use bevy_ecs::prelude::*;
use defs::FireBreath;

use crate::body::Body;
use crate::breath::{Jet, Mouth};
use crate::components::BreathReserve;
use crate::splash::{Others, Target, around};
use crate::{Id, Land};

pub(crate) fn run(land: Res<Land>, fire: Res<FireBreath>, mut all: Query<(&Id, &Body, &BreathReserve, &mut Jet)>) {
    let jets: Vec<_> = all.iter().filter_map(|(id, .., jet)| Some((id.0, around(&jet.drops)?))).collect();
    let targets = if jets.is_empty() {
        Vec::new()
    } else {
        let bodies = all.iter().map(|(id, body, ..)| (id.0, &body.anatomy, body.dragon.pose(), body.dragon.velocity));
        Target::all(&jets, bodies.collect())
    };
    all.par_iter_mut().for_each(|(id, body, breath, mut jet)| {
        let mouth = Mouth::new(&body.dragon.pose(), &body.anatomy, body.dragon.velocity);
        jet.step(&fire, &land, Others { me: id.0, all: &targets }, &body.anatomy, &mouth, breath.flame);
    });
}
