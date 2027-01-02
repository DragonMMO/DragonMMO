//! Food and water run low, and drinking fills up the water again.

use bevy_ecs::prelude::*;
use defs::{Changeable, Diet};
use dragon_core::TICK;
use flight::anatomy::ADULT;

use crate::body::Body;
use crate::components::{BreathReserve, Effects, Needs, Thirst};

pub(crate) fn run(diet: Res<Diet>, mut all: Query<(&Body, &BreathReserve, &Thirst, &Effects, &mut Needs)>) {
    for (body, breath, thirst, effects, mut needs) in &mut all {
        // A small body burns more for its weight.
        let small = (ADULT / body.anatomy.mass).powf(0.25); // fixed: food need grows with mass to the power 0.75, a rule of biology
        let work = 1.0 + diet.work_costs * body.dragon.power.clamp(0.0, 1.0);
        needs.fed =
            (needs.fed - TICK as f32 / (diet.full_belly_minutes * 60.0) * small * work * effects.times(Changeable::Hunger)).max(0.0); // fixed: seconds in a minute
        let used = small * work / (diet.full_drink_minutes * 60.0) + diet.fire_dries * breath.flame.length(); // fixed: seconds in a minute
        let change = if thirst.drink.drinks() { 1.0 / diet.drink_seconds } else { -used * effects.times(Changeable::Thirst) };
        needs.water = (needs.water + TICK as f32 * change).clamp(0.0, 1.0);
    }
}
