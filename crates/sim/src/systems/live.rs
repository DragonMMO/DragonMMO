//! Food and water run low, and fresh water fills up who swims in it.

use bevy_ecs::prelude::*;
use defs::Diet;
use dragon_core::TICK;
use flight::Mode;
use flight::anatomy::ADULT;

use crate::Land;
use crate::body::Body;
use crate::breath::Breath;
use crate::components::{Intent, Needs};

pub(crate) fn run(diet: Res<Diet>, land: Res<Land>, mut all: Query<(&Intent, &Body, &Breath, &mut Needs)>) {
    for (intent, body, breath, mut needs) in &mut all {
        // A small body burns more for its weight.
        let small = (ADULT / body.anatomy.mass).powf(0.25); // fixed: food need grows with mass to the power 0.75, a rule of biology
        let work = 1.0 + diet.work_costs * body.dragon.power.clamp(0.0, 1.0);
        needs.fed = (needs.fed - TICK as f32 / (diet.full_belly_minutes * 60.0) * small * work).max(0.0); // fixed: seconds in a minute
        // The sea is at zero. Only the lake and rivers are above it.
        let p = body.dragon.position;
        let fresh = body.dragon.mode == Mode::Water && land.island.water(p.x, p.z).is_some_and(|level| level > 0.0);
        let thirst = small * work / (diet.full_drink_minutes * 60.0) + diet.fire_dries * breath.now.length(); // fixed: seconds in a minute
        let change = if fresh && !intent.breathes { 1.0 / diet.drink_seconds } else { -thirst };
        needs.water = (needs.water + TICK as f32 * change).clamp(0.0, 1.0);
    }
}
