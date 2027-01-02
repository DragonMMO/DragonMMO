//! What dragons ate in this tick fills them, and does them good for a while.

use bevy_ecs::prelude::*;
use defs::{Creature, DeedName, Diet, Every};

use crate::Id;
use crate::body::Body;
use crate::components::{Deeds, Effects, Needs};
use crate::needs::worth;

pub(crate) fn run(
    (diet, creatures, deeds): (Res<Diet>, Res<Every<Creature>>, Res<Deeds>),
    mut dragons: Query<(&Id, &Body, &mut Needs, &mut Effects)>,
) {
    for meal in deeds.now.iter().filter(|deed| deed.deed == DeedName::Eats) {
        let Some((_, body, mut needs, mut effects)) = dragons.iter_mut().find(|(id, ..)| Some(id.0) == meal.who) else { continue };
        needs.eat(&diet, &body.anatomy, meal.much, meal.toasted);
        if let Some((creature, _)) = meal.creature {
            effects.gets(&creatures.0[creature as usize].eater_gets, worth(&diet, meal.toasted));
        }
    }
}
