//! All that dragons did in this tick goes into one list, for whoever wants to know it. Some of it is there already:
//! see [`crate::deeds`].

use bevy_ecs::prelude::*;
use defs::CrashHarm;

use crate::Id;
use crate::body::Body;
use crate::components::{Breed, Deeds, Earlier, Effects, Fighter, Fireballs, Handling, Mood, Stand, Thirst, Toasted};
use crate::deeds::at;
use crate::grapple::Grip;

pub(crate) fn run(
    (crash, balls, earlier): (Res<CrashHarm>, Res<Fireballs>, Res<Earlier>),
    mut deeds: ResMut<Deeds>,
    dragons: Query<(&Id, &Body, &Fighter, &Effects, &Thirst, &Grip)>,
    animals: Query<(&Id, &Breed, &Stand, &Mood, &Handling, &Toasted)>,
) {
    for (id, body, fighter, effects, thirst, grip) in &dragons {
        deeds.now.extend(earlier.all.dragon(id.0, (body, fighter, effects, thirst, grip), (&crash, &balls)));
    }
    let near = |place| at(dragons.iter().map(|(id, body, ..)| (id.0, body)), place);
    for (id, is, stand, mood, handling, toasted) in &animals {
        deeds.now.extend(earlier.all.animal(id.0, (is, stand, mood, handling, toasted), near));
    }
    // Always in the same order, also after a save was read.
    deeds.now.sort_unstable_by_key(|deed| deed.key());
}
