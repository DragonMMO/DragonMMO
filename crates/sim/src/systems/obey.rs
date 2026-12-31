//! Follows what the players sent since the last tick.
//!
//! This takes the whole world, because whoever joins can already be steered by the next order of the same tick. So nobody
//! can measure what it touches, and it does as little as it can.

use bevy_ecs::prelude::*;
use defs::{Diet, Hunting, NewDragon};
use dragon_core::PlayerId;
use dragon_core::glam::DVec3;
use flight::{Anatomy, Style};
use protocol::{Command, Order};

use crate::body::{Body, put};
use crate::breath::Jet;
use crate::components::{BreathReserve, Clock, Hunt, Intent, Needs, NextId, Orders};
use crate::{Id, Land, Pilot};

pub(crate) fn run(world: &mut World) {
    let orders = std::mem::take(&mut world.resource_mut::<Orders>().sent);
    for order in &orders {
        follow(world, order);
    }
}

fn follow(world: &mut World, order: &Order) {
    let mut pilots = world.query::<(Entity, &Pilot)>();
    let own = pilots.iter(world).find(|(_, pilot)| pilot.0 == order.player).map(|(entity, _)| entity);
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
    let body = Body { anatomy, dragon, style: Style::default() };
    let needs = Needs::new(world.resource::<Diet>());
    let id = Id(world.resource_mut::<NextId>().take());
    world.spawn((id, Pilot(player), Intent::default(), body, BreathReserve::full(), Jet::default(), Hunt::default(), needs));
}
