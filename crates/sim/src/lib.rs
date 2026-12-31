//! The simulation: what is true in the world. It needs no window and no graphics card, and it does
//! not know which dragon belongs to whoever is watching.
//!
//! How dragons move is the business of the `flight` crate. This one gives them a place and wishes.

mod births;
pub mod breath;
mod burn;
mod components;
#[cfg(test)]
mod contract;
#[cfg(test)]
mod contracts;
pub mod hunt;
mod needs;
mod numbers;
mod place;
mod save;
mod schedule;
pub mod sheep;
mod systems;

use std::sync::Arc;

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec3, Quat, Vec3};
use dragon_core::{EntityId, PlayerId, TICK};
use flight::pilot::{CRUISE, unit};
use flight::{Anatomy, Dragon, Mind, Mode, Poses, Steer, Style};
use protocol::{Command, Order, Snapshot};
use serde::{Deserialize, Serialize};
use world::burns::Burns;
use world::island::Island;
use world::trunks::Trunks;
use world::wind::Weather;

use breath::Breath;
pub use breath::Spray;
use components::{Needs, SheepEntity};
use hunt::Hunt;
pub use numbers::Numbers;
pub use save::{Save, SaveError};
pub use sheep::Flocks;
use sheep::Sheep;

/// The numbers in `assets/data/dragon.ron`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Resource)]
pub struct Start {
    /// Kilograms of a new dragon.
    pub mass: f32,
    /// The place of the island where it appears.
    pub place: String,
}

/// What dragons learned about flying, from `assets/data/flight.mind`.
#[derive(Clone, Resource)]
pub struct Reflexes(pub Arc<Mind>);

/// What dragons look like in the air, from `assets/data/poses.ron`.
#[derive(Resource)]
struct Looks(Poses);

/// The land and its trees. They never change, so many simulations can share them.
#[derive(Clone, Resource)]
pub struct Land {
    pub island: Arc<Island>,
    pub trunks: Arc<Trunks>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Resource)]
struct Clock {
    tick: u64,
    hour: f64,
}

#[derive(Resource)]
struct Sky(Weather);

/// The next number for something new.
#[derive(Resource)]
struct NextId(u64);

#[derive(Component)]
struct Id(EntityId);

/// Whoever controls it.
#[derive(Component)]
struct Pilot(PlayerId);

#[derive(Component, Default)]
struct Wish(Steer);

#[derive(Component)]
struct Body {
    /// Follows from its mass.
    anatomy: Anatomy,
    dragon: Dragon,
    style: Style,
}

pub struct Simulation {
    world: World,
    schedule: Schedule,
}

impl Simulation {
    pub fn new(land: Land, reflexes: Reflexes, numbers: Numbers) -> Self {
        let mut world = World::new();
        world.insert_resource(land);
        world.insert_resource(Clock { tick: 0, hour: numbers.weather.hour.into() });
        world.insert_resource(reflexes);
        world.insert_resource(NextId(1));
        world.insert_resource(burn::Fire::default());
        births::permit::<SheepEntity>(&mut world);
        let mut simulation = Self { world, schedule: schedule::tick() };
        simulation.tune(numbers);
        sheep::settle(&mut simulation.world);
        simulation
    }

    /// Takes changed numbers from the data files.
    pub fn tune(&mut self, numbers: Numbers) {
        let Numbers { weather, poses, start, spray, flocks, hunting, defs } = numbers;
        self.world.insert_resource(Sky(weather));
        self.world.insert_resource(Looks(poses));
        self.world.insert_resource(start);
        self.world.insert_resource(spray);
        self.world.insert_resource(flocks);
        self.world.insert_resource(hunting);
        defs.insert_into(&mut self.world);
    }

    /// Follows the orders and goes one tick on.
    pub fn step(&mut self, orders: &[Order]) {
        for order in orders {
            self.follow(order);
        }
        self.schedule.run(&mut self.world);
    }

    fn follow(&mut self, order: &Order) {
        let mut pilots = self.world.query::<(Entity, &Pilot)>();
        let own = pilots.iter(&self.world).find(|(_, pilot)| pilot.0 == order.player).map(|(entity, _)| entity);
        match (&order.command, own) {
            (Command::Join, None) => {
                let start = self.world.resource::<Start>();
                let anatomy = Anatomy::new(start.mass);
                let island = &self.world.resource::<Land>().island;
                let at = island.place(&start.place).unwrap_or(DVec3::Y * 1000.0) + DVec3::Y * 1.5;
                let dragon = put(island, &anatomy, at, island.info.cave.out);
                let id = &mut self.world.resource_mut::<NextId>().0;
                let new = EntityId(*id);
                *id += 1;
                let body = Body { anatomy, dragon, style: Style::default() };
                let needs = Needs::new(self.world.resource::<defs::Diet>());
                self.world.spawn((Id(new), Pilot(order.player), Wish::default(), body, Breath::default(), Hunt::default(), needs));
            }
            (Command::Leave, Some(own)) => {
                self.world.despawn(own);
            }
            // Nonsense and more than full effort are caught in `Steer::goal`.
            (Command::Steer(steer), Some(own)) => {
                if let Some(mut wish) = self.world.get_mut::<Wish>(own) {
                    wish.0 = *steer;
                }
            }
            (Command::Breathe(wish), Some(own)) => {
                if let Some(mut breath) = self.world.get_mut::<Breath>(own) {
                    breath.wish = *wish;
                }
            }
            (Command::Hunt(wish), Some(own)) => {
                if let Some(mut hunt) = self.world.get_mut::<Hunt>(own) {
                    hunt.press(*wish);
                }
            }
            (Command::Drop, Some(own)) => {
                if let Some(mut hunt) = self.world.get_mut::<Hunt>(own) {
                    hunt.let_go();
                }
            }
            (Command::Move(to), Some(own)) if to.is_finite() => {
                let island = self.world.resource::<Land>().island.clone();
                if let Some(mut body) = self.world.get_mut::<Body>(own) {
                    body.dragon = put(&island, &body.anatomy, *to, body.dragon.ahead());
                }
            }
            (Command::SetMass(mass), Some(own)) if mass.is_finite() => {
                let island = self.world.resource::<Land>().island.clone();
                if let Some(mut body) = self.world.get_mut::<Body>(own) {
                    let anatomy = Anatomy::new(*mass);
                    let at = body.dragon.position;
                    let up = if island.in_cave(at) { 0.0 } else { (anatomy.stand - body.anatomy.stand).max(0.0) };
                    body.dragon = put(&island, &anatomy, at + DVec3::Y * f64::from(up), body.dragon.ahead());
                    body.anatomy = anatomy;
                }
            }
            (Command::SetStyle(style), Some(own)) => {
                if let Some(mut body) = self.world.get_mut::<Body>(own) {
                    body.style = *style;
                }
            }
            (Command::SetHour(hour), _) if hour.is_finite() => {
                self.world.resource_mut::<Clock>().hour = f64::from(*hour).rem_euclid(24.0);
            }
            _ => {}
        }
    }

    /// Everything that has burned. Snapshots only say what caught fire just now.
    pub fn burns(&self) -> &Burns {
        &self.world.resource::<burn::Fire>().burns
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let clock = self.world.resource::<Clock>().clone();
        let least = self.world.resource::<Spray>().least;
        let mut all = self.world.query::<(&Id, Option<&Pilot>, &Body, &Breath, &Hunt, &Needs)>();
        let mut dragons: Vec<protocol::Dragon> = all
            .iter(&self.world)
            .map(|(id, pilot, body, breath, hunt, needs)| protocol::Dragon {
                id: id.0,
                player: pilot.map(|pilot| pilot.0),
                pose: body.dragon.pose(),
                velocity: body.dragon.velocity,
                hit: body.dragon.hit,
                paddle: if body.dragon.mode == Mode::Water { body.dragon.legs.phase } else { 0.0 },
                mass: body.anatomy.mass,
                reserve: body.dragon.reserve,
                breath: breath.now,
                fuel: breath.reserve,
                recharging: breath.recharging(least),
                prey: hunt.prey,
                hunts: hunt.hunts,
                fed: needs.fed,
                water: needs.water,
                style: body.style,
            })
            .collect();
        dragons.sort_by_key(|dragon| dragon.id);
        let mut all = self.world.query::<(&Id, &Sheep)>();
        let mut sheep: Vec<protocol::Sheep> = all.iter(&self.world).map(|(id, sheep)| sheep.shown(id.0)).collect();
        sheep.sort_by_key(|sheep| sheep.id);
        let lit = self.world.resource::<burn::Fire>().lit.clone();
        Snapshot { tick: clock.tick, hour: clock.hour as f32, time: clock.tick as f64 * TICK, dragons, sheep, lit }
    }
}

/// Whether the cave has room for a dragon that stands there, from its head to the end of its tail, and
/// a little more to move.
fn fits(island: &Island, anatomy: &Anatomy, floor: DVec3, ahead: Vec3) -> bool {
    [(7.0, 4.5), (0.0, 3.5), (-7.5, 1.5)].into_iter().all(|(far, high)| {
        let p = (ahead * far + Vec3::Y * high) * anatomy.size;
        island.in_cave(floor + p.as_dvec3())
    })
}

/// A dragon at a place: on its feet if there is ground close below, and else in a glide.
fn put(island: &Island, anatomy: &Anatomy, at: DVec3, ahead: Vec3) -> Dragon {
    let ahead = ahead.with_y(0.0).normalize_or(Vec3::NEG_Z);
    let floor = island.floor(at);
    if island.in_cave(at) && !fits(island, anatomy, at.with_y(floor), ahead) {
        // Whoever has outgrown the nest is in the air in front of it.
        let out = island.info.cave.out;
        let outside = island.place("cliffs").unwrap_or(at + out.as_dvec3() * 140.0);
        return put(island, anatomy, outside, out);
    }
    let dry = island.in_cave(at) || island.water(at.x, at.z).is_none_or(|level| f64::from(level) < floor + 0.3);
    if dry && at.y - floor < f64::from(3.0 + anatomy.stand * 2.0) {
        return Dragon::standing(anatomy, at.with_y(floor), ahead);
    }
    let yaw = (-ahead.x).atan2(-ahead.z);
    Dragon::flying(at, ahead * CRUISE * unit(anatomy), Quat::from_rotation_y(yaw))
}
