//! Food and water. Hunger slows recovery. Thirst only tells the player to find fresh water.

use defs::Diet;
use dragon_core::{lerp, smoothstep};
use flight::Anatomy;

use crate::components::Needs;

/// What a kilogram of meat is worth. `toasted` is 0 for raw, 1 for well done and 2 for burnt.
pub(crate) fn worth(diet: &Diet, toasted: f32) -> f32 {
    if toasted < 1.0 {
        lerp(diet.raw_is_worth, diet.toasted_is_worth, toasted.max(0.0))
    } else {
        lerp(diet.toasted_is_worth, diet.burnt_is_worth, toasted.min(2.0) - 1.0)
    }
}

/// How fast strength comes back.
pub(crate) fn strength(diet: &Diet, fed: f32) -> f32 {
    lerp(diet.starving_strength, 1.0, smoothstep(0.0, diet.hungry_below, fed))
}

impl Needs {
    pub fn new(diet: &Diet) -> Self {
        Self { fed: diet.begins_fed, water: diet.begins_watered }
    }

    pub fn eat(&mut self, diet: &Diet, anatomy: &Anatomy, mass: f32, toasted: f32) {
        self.fed = (self.fed + mass * worth(diet, toasted) / (diet.belly_holds * anatomy.mass)).clamp(0.0, 1.0);
    }
}
