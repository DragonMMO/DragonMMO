//! Follows what the players sent since the last tick.
//!
//! This takes the whole world, because whoever joins can already be steered by the next order of the same tick. So nobody
//! can measure what it touches, and it does as little as it can.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use defs::{Diet, Hunting, NewDragon};
use dragon_core::glam::{DVec3, Quat, Vec3};
use dragon_core::{EntityId, PlayerId};
use flight::pilot::{CRUISE, unit};
use flight::{Anatomy, Dragon, Mode};
use protocol::{Command, Order};

use crate::appearance::by_chance;
use crate::body::{Body, hatched, put};
use crate::components::{Appearance, Clock, Fighter, Hunt, Intent, NextId, Orders};
use crate::minds::Rival;
use crate::{Id, Land, Pilot};

pub(crate) fn run(world: &mut World) {
    let orders = std::mem::take(&mut world.resource_mut::<Orders>().sent);
    let mut all = pilots(world);
    for order in &orders {
        follow(world, order, all.get(&order.player).copied());
        // Only these can change who is there.
        if matches!(order.command, Command::Join | Command::Leave | Command::Duel(_)) {
            all = pilots(world);
        }
    }
}

/// The dragon of each player.
fn pilots(world: &mut World) -> HashMap<PlayerId, Entity> {
    world.query::<(Entity, &Pilot)>().iter(world).map(|(entity, pilot)| (pilot.0, entity)).collect()
}

fn follow(world: &mut World, order: &Order, own: Option<Entity>) {
    match (&order.command, own) {
        (Command::Join, None) => join(world, order.player),
        (Command::Leave, Some(own)) => {
            world.despawn(own);
        }
        // Nonsense and more than full effort are caught in `Steer::goal`.
        (Command::Steer(steer), Some(own)) => change::<Intent>(world, own, |intent| intent.steer = *steer),
        (Command::Breathe(on), Some(own)) => change::<Intent>(world, own, |intent| intent.breathes = *on),
        (Command::Hunt(on), Some(own)) => {
            let before = world.get::<Intent>(own).is_some_and(|intent| intent.hunts);
            // Also if the key comes up again in the same tick.
            if *on && !before {
                let rules = *world.resource::<Hunting>();
                change::<Hunt>(world, own, |hunt| hunt.press(&rules));
            }
            change::<Intent>(world, own, |intent| intent.hunts = *on);
        }
        (Command::Drop, Some(own)) => change::<Hunt>(world, own, |hunt| hunt.drops = true),
        (Command::Bite(on), Some(own)) => change::<Fighter>(world, own, |fighter| fighter.press(*on)),
        (Command::Swipe(on), Some(own)) => change::<Fighter>(world, own, |fighter| fighter.swipe(*on)),
        (Command::Fireball(at), Some(own)) => change::<Fighter>(world, own, |fighter| fighter.hurl(*at)),
        (Command::Snap(way), Some(own)) => change::<Fighter>(world, own, |fighter| fighter.throw(*way)),
        (Command::Roar, Some(own)) => change::<Fighter>(world, own, |fighter| fighter.roars = true),
        (Command::Duel(mass), Some(own)) => duel(world, own, *mass),
        (Command::Auto(on), Some(own)) => {
            let seed = world.get::<Id>(own).map_or(0, |id| id.0.0) + (world.resource::<Clock>().tick << 8);
            let mut own = world.entity_mut(own);
            if !on {
                own.remove::<Rival>();
            } else if !own.contains::<Rival>() {
                own.insert(Rival::new(seed, None, true));
            }
        }
        (Command::Move(to), Some(own)) if to.is_finite() => {
            let island = world.resource::<Land>().island.clone();
            change::<Body>(world, own, |body| body.dragon = put(&island, &body.anatomy, *to, body.dragon.ahead()));
        }
        (Command::SetMass(mass), Some(own)) if mass.is_finite() => {
            let island = world.resource::<Land>().island.clone();
            change::<Body>(world, own, |body| {
                let anatomy = Anatomy::new(*mass);
                let at = body.dragon.position;
                let up = if island.in_cave(at) { 0.0 } else { (anatomy.stand - body.anatomy.stand).max(0.0) };
                body.dragon = put(&island, &anatomy, at + DVec3::Y * f64::from(up), body.dragon.ahead());
                body.anatomy = anatomy;
            });
        }
        (Command::SetStyle(style), Some(own)) => change::<Body>(world, own, |body| body.style = *style),
        (Command::SetLook(look), Some(own)) => {
            let id = world.get::<Id>(own).map_or(EntityId(0), |id| id.0);
            let look = look.unwrap_or_else(|| by_chance(world, id, world.resource::<Clock>().tick + 1));
            change::<Appearance>(world, own, |appearance| appearance.look = look);
        }
        (Command::SetHour(hour), _) if hour.is_finite() => {
            world.resource_mut::<Clock>().hour = f64::from(*hour).rem_euclid(24.0); // fixed: hours in a day
        }
        _ => {}
    }
}

fn change<T: Component<Mutability = bevy_ecs::component::Mutable>>(world: &mut World, own: Entity, how: impl FnOnce(&mut T)) {
    if let Some(mut it) = world.get_mut::<T>(own) {
        how(&mut it);
    }
}

fn join(world: &mut World, player: PlayerId) {
    let new = world.resource::<NewDragon>();
    let anatomy = Anatomy::new(new.new_mass);
    let island = &world.resource::<Land>().island;
    // fixed: a little above the ground, and high in the air if the island doesn't know the place
    let at = island.place(&new.appears_at).unwrap_or(DVec3::Y * 1000.0) + DVec3::Y * 1.5;
    let dragon = put(island, &anatomy, at, island.info.cave.out);
    let new = hatch(world, anatomy, dragon);
    world.entity_mut(new).insert(Pilot(player));
}

fn hatch(world: &mut World, anatomy: Anatomy, dragon: Dragon) -> Entity {
    let id = Id(world.resource_mut::<NextId>().take());
    let look = by_chance(world, id.0, 0);
    let new = hatched(id, world.resource::<Diet>(), anatomy, dragon, look);
    world.spawn(new).id()
}

/// Calls an opponent for a dragon, or sends all of them away.
// fixed: where it appears, so that it is easy to see and nobody is surprised
fn duel(world: &mut World, own: Entity, mass: Option<f32>) {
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
    // Nobody can learn one fight by heart, but the same world always goes on in the same way.
    let seed = world.get::<Id>(new).map_or(0, |id| id.0.0) + (world.resource::<Clock>().tick << 8);
    world.entity_mut(new).insert(Rival::new(seed, Some(foe), false));
}
