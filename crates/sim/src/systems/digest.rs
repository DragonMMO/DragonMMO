//! What dragons ate in this tick fills them.

use bevy_ecs::prelude::*;
use defs::Diet;

use crate::Id;
use crate::body::Body;
use crate::components::{Meals, Needs};

pub(crate) fn run(diet: Res<Diet>, mut meals: ResMut<Meals>, mut dragons: Query<(&Id, &Body, &mut Needs)>) {
    for meal in meals.eaten.drain(..) {
        if let Some((_, body, mut needs)) = dragons.iter_mut().find(|(id, ..)| id.0 == meal.dragon) {
            needs.eat(&diet, &body.anatomy, meal.mass, meal.toasted);
        }
    }
}
