//! What dragons and animals do now is remembered, to see at the end of the tick what has become of that.
//!
//! This comes right after the orders, so whatever those do for testing isn't a deed of anybody.

use bevy_ecs::prelude::*;

use crate::Id;
use crate::body::Body;
use crate::components::{Deeds, Earlier, Effects, Fighter, Handling, Mood, Thirst, Toasted};
use crate::deeds::{Before, WasAnimal, WasDragon};
use crate::grapple::Grip;

pub(crate) fn run(
    (mut deeds, mut earlier): (ResMut<Deeds>, ResMut<Earlier>),
    dragons: Query<(&Id, &Body, &Fighter, &Effects, &Thirst, &Grip)>,
    animals: Query<(&Id, &Mood, &Handling, &Toasted)>,
) {
    deeds.now.clear();
    earlier.all = Before::new(
        dragons.iter().map(|(id, body, fighter, effects, thirst, grip)| (id.0, WasDragon::new(body, fighter, effects, thirst, grip))),
        animals.iter().map(|(id, mood, handling, toasted)| (id.0, WasAnimal::new(mood, handling, toasted))),
    );
}
