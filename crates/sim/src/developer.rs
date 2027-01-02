//! What only builds for development have in the simulation: opponents, which fly and fight without a player.
//!
//! They are there to test fights. The main game will have none of this, or something else in its place, so all of it is
//! in this file and its folder, and only the feature `developer` brings it in. The system `obey` calls them, and the
//! ontology gives `decide` its place in the tick. In builds for others neither does.

pub(crate) mod decide;
pub mod minds;
mod wary;

use bevy_ecs::prelude::*;
use dragon_core::EntityId;
use dragon_core::glam::{Quat, Vec3};
use flight::pilot::{CRUISE, unit};
use flight::{Anatomy, Mode};

use crate::births::hatch;
use crate::body::{Body, put};
use crate::components::{Clock, Intent};
use crate::{Id, Land, Pilot, Simulation};
use minds::{Plan, Rival};

impl Simulation {
    /// What the minds of opponents have in mind, for whoever tunes them.
    pub fn plans(&mut self) -> Vec<(EntityId, Plan)> {
        let mut all: Vec<_> = self.world.query::<(&Id, &Rival)>().iter(&self.world).map(|(id, mind)| (id.0, mind.plan)).collect();
        all.sort_by_key(|(id, _)| *id);
        all
    }
}

/// Lets a mind fly the dragon of a player, or gives it back.
pub(crate) fn auto(world: &mut World, own: Entity, on: bool) {
    let seed = luck(world, own);
    let mut own = world.entity_mut(own);
    if !on {
        own.remove::<Rival>();
    } else if !own.contains::<Rival>() {
        own.insert(Rival::new(seed, None, true));
    }
}

/// Nobody can learn one fight by heart, but the same world always goes on in the same way.
fn luck(world: &World, own: Entity) -> u64 {
    world.get::<Id>(own).map_or(0, |id| id.0.0) + (world.resource::<Clock>().tick << 8)
}

/// Calls an opponent for a dragon, or sends all of them away.
// fixed: where it appears, so that it is easy to see and nobody is surprised
pub(crate) fn duel(world: &mut World, own: Entity, mass: Option<f32>) {
    let Some(mass) = mass.filter(|mass| mass.is_finite()) else {
        let minds = world.query_filtered::<Entity, (With<Rival>, Without<Pilot>)>().iter(world).collect::<Vec<_>>();
        for entity in minds {
            world.despawn(entity);
        }
        return;
    };
    let (Some(body), Some(foe)) = (world.get::<Body>(own), world.get::<Id>(own).map(|id| id.0)) else { return };
    let look = world.get::<Intent>(own).map(|intent| intent.steer.aim).filter(|aim| aim.is_finite()).unwrap_or_default();
    let island = world.resource::<Land>().island.clone();
    let anatomy = Anatomy::new(mass);
    // It comes from where the player looks, a little higher, so it is easy to see. In front of someone who flies it
    // flies along for a while. If the player is in the cave, it waits in front of that.
    let (from, ahead) = if island.in_cave(body.dragon.position) {
        (island.place("cliffs").unwrap_or(body.dragon.position), island.info.cave.out)
    } else {
        (body.dragon.position, if look.with_y(0.0).length() > 0.05 { look } else { body.dragon.ahead() })
    };
    let ahead = ahead.with_y(0.0).normalize_or(Vec3::NEG_Z);
    let size = anatomy.size.max(body.anatomy.size);
    // Not from behind a mountain, if there is another way.
    let rises = |way: &Vec3| {
        let along = |i: i32| from + (*way * (12.0 * size * i as f32)).as_dvec3();
        (1..=5).map(|i| island.floor(along(i).with_y(4000.0)) - from.y).fold(f64::MIN, f64::max)
    };
    let ways = [0.0, 0.35, -0.35, 0.7, -0.7].map(|turn| Quat::from_rotation_y(turn) * ahead);
    let clear = ways.iter().find(|way| rises(way) < f64::from(6.0 * size)).copied();
    let ahead = clear.unwrap_or(ahead);
    let speed = body.dragon.velocity.with_y(0.0).length();
    let along = body.dragon.mode == Mode::Air && speed > 3.0 * unit(&body.anatomy);
    let at = from + (ahead * (if along { 26.0 } else { 60.0 } * size)).as_dvec3();
    let ground = island.floor(at.with_y(4000.0)).max(island.water(at.x, at.z).map_or(f64::MIN, f64::from));
    let at = at.with_y((from.y + f64::from(6.0 * size)).max(ground + f64::from(9.0 * size)));
    let mut dragon = put(&island, &anatomy, at, if along { ahead } else { -ahead });
    // Slowly towards someone who stands there, so there is time to look at it.
    dragon.velocity *= if along { (speed / (CRUISE * unit(&anatomy))).clamp(0.6, 1.6) } else { 0.7 };
    let new = hatch(world, anatomy, dragon);
    let seed = luck(world, new);
    world.entity_mut(new).insert(Rival::new(seed, Some(foe), false));
}
