//! How dragons look. Chance decides that once, when one is born, and no system asks for it again.

use bevy_ecs::prelude::*;
use defs::{Every, StyleGroup, TraitRange};
use dragon_core::EntityId;
use looks::{Look, chance};

use crate::components::WorldSeed;

/// The look of the dragon with this id. The same world always gives it the same one, whatever happened before. Another `turn`
/// gives it another one.
pub(crate) fn by_chance(world: &World, id: EntityId, turn: u64) -> Look {
    let seed = world.resource::<WorldSeed>().begins_with;
    let own = seed.rotate_left(17) ^ id.0.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ turn.wrapping_mul(0xd6e8_feb8_6659_fd93);
    chance::any(&world.resource::<Every<TraitRange>>().0, &world.resource::<Every<StyleGroup>>().0, own)
}
