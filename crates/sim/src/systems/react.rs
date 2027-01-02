//! What happened in this tick makes effects react, such as scales that burn whoever bites them.

use bevy_ecs::prelude::*;
use defs::{Effect, Every};

use crate::Id;
use crate::components::{Deeds, Effects};

pub(crate) fn run(all: Res<Every<Effect>>, deeds: Res<Deeds>, mut dragons: Query<(&Id, &mut Effects)>) {
    let mut given = Vec::new();
    for (id, mut effects) in &mut dragons {
        given.extend(effects.react(&all.0, id.0, &deeds.now).into_iter().map(|gift| (id.0, gift)));
    }
    // Always in the same order, also after a save was read.
    given.sort_by_key(|(by, _)| *by);
    for (_, (whom, which, power)) in given {
        // Animals have no effects.
        if let Some((_, mut effects)) = dragons.iter_mut().find(|(id, _)| id.0 == whom) {
            effects.give(which, power);
        }
    }
}
