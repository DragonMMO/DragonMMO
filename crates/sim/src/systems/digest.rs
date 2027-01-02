//! What dragons ate in this tick fills them.

use bevy_ecs::prelude::*;
use defs::{DeedName, Diet};

use crate::Id;
use crate::body::Body;
use crate::components::{Deeds, Needs};

pub(crate) fn run(diet: Res<Diet>, deeds: Res<Deeds>, mut dragons: Query<(&Id, &Body, &mut Needs)>) {
    for meal in deeds.now.iter().filter(|deed| deed.deed == DeedName::Eats) {
        if let Some((_, body, mut needs)) = dragons.iter_mut().find(|(id, ..)| Some(id.0) == meal.who) {
            needs.eat(&diet, &body.anatomy, meal.much, meal.toasted);
        }
    }
}
