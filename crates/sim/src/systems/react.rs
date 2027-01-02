//! What happened in this tick makes effects react, such as scales that burn whoever bites them.

use bevy_ecs::prelude::*;
use defs::{Effect, Every};

use crate::Id;
use crate::components::{Deeds, Effects, Fighter};
use crate::effects::hurts;

pub(crate) fn run(all: Res<Every<Effect>>, deeds: Res<Deeds>, mut dragons: Query<(&Id, &mut Effects, &mut Fighter)>) {
    let mut given = Vec::new();
    for (id, mut effects, _) in &mut dragons {
        given.extend(effects.react(&all.0, id.0, &deeds.now).into_iter().map(|gift| (id.0, gift)));
    }
    // Always in the same order, also after a save was read.
    given.sort_by_key(|(by, _)| *by);
    for (by, (whom, which, power)) in given {
        // Animals have no effects.
        if let Some((_, mut effects, mut fighter)) = dragons.iter_mut().find(|(id, ..)| id.0 == whom) {
            effects.give(which, power);
            if hurts(&all.0[which as usize]) {
                fighter.harmed_by = Some(by);
            }
        }
    }
}
