//! Food and water. Hunger slows recovery. Thirst only tells the player to find fresh water, see [`crate::drink`].

use bevy_ecs::prelude::*;
use dragon_core::{TICK, lerp, smoothstep};
use flight::Anatomy;
use flight::anatomy::ADULT;
use serde::{Deserialize, Serialize};

use crate::drink::Thirst;
use crate::{Body, Breath};

/// The numbers in `assets/data/needs.ron`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Resource)]
#[serde(deny_unknown_fields)]
pub struct Diet {
    pub lasts: f32,
    pub holds: f32,
    pub raw: f32,
    pub done: f32,
    pub burnt: f32,
    pub hungry: f32,
    pub weak: f32,
    pub begins: f32,
    pub water: f32,
    pub dry: f32,
    pub fire: f32,
    pub drink: f32,
}

impl Diet {
    /// What a kilogram of meat is worth. `toasted` is 0 for raw, 1 for well done and 2 for burnt.
    fn worth(&self, toasted: f32) -> f32 {
        if toasted < 1.0 { lerp(self.raw, self.done, toasted.max(0.0)) } else { lerp(self.done, self.burnt, toasted.min(2.0) - 1.0) }
    }

    /// How fast strength comes back.
    pub(crate) fn strength(&self, fed: f32) -> f32 {
        lerp(self.weak, 1.0, smoothstep(0.0, self.hungry, fed))
    }
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Needs {
    /// How full its belly is, from 0 to 1.
    pub fed: f32,
    /// Water left, from 0 to 1.
    pub water: f32,
}

impl Needs {
    pub fn new(diet: &Diet) -> Self {
        Self { fed: diet.begins, water: diet.water.clamp(0.0, 1.0) }
    }

    pub fn eat(&mut self, diet: &Diet, anatomy: &Anatomy, mass: f32, toasted: f32) {
        self.fed = (self.fed + mass * diet.worth(toasted) / (diet.holds * anatomy.mass)).clamp(0.0, 1.0);
    }
}

pub(crate) fn live(diet: Res<Diet>, mut all: Query<(&Body, &Breath, &Thirst, &mut Needs)>) {
    for (body, breath, thirst, mut needs) in &mut all {
        // A small body burns more for its weight.
        let small = (ADULT / body.anatomy.mass).powf(0.25);
        let work = 1.0 + 2.0 * body.dragon.power.clamp(0.0, 1.0);
        needs.fed = (needs.fed - TICK as f32 / (diet.lasts * 60.0) * small * work).max(0.0);
        let used = small * work / (diet.dry.max(0.01) * 60.0) + diet.fire.max(0.0) * breath.now.length();
        let change = if thirst.drink.drinks() { 1.0 / diet.drink.max(0.01) } else { -used };
        needs.water = (needs.water + TICK as f32 * change).clamp(0.0, 1.0);
    }
}
