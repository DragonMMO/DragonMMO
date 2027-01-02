//! What dragons ate in this tick fills them, and does them good for a while.

use bevy_ecs::prelude::*;
use defs::{Creature, Diet, Every};

use crate::Id;
use crate::body::Body;
use crate::components::{Effects, Meals, Needs};
use crate::needs::worth;

pub(crate) fn run(
    (diet, creatures): (Res<Diet>, Res<Every<Creature>>),
    mut meals: ResMut<Meals>,
    mut dragons: Query<(&Id, &Body, &mut Needs, &mut Effects)>,
) {
    for meal in meals.eaten.drain(..) {
        if let Some((_, body, mut needs, mut effects)) = dragons.iter_mut().find(|(id, ..)| id.0 == meal.dragon) {
            needs.eat(&diet, &body.anatomy, meal.mass, meal.toasted);
            effects.gets(&creatures.0[meal.creature as usize].eater_gets, worth(&diet, meal.toasted));
        }
    }
}
