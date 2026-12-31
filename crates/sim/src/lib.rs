//! The simulation: what is true in the world. It needs no window and no graphics card, and it does
//! not know which dragon belongs to whoever is watching.
//!
//! A tick is a list of systems, in `systems/`. The ontology says in which order they run and what each may touch, and
//! `components.rs`, `schedule.rs` and `contracts.rs` are generated from it. How dragons move is the business of the
//! `flight` crate.

mod births;
mod body;
pub mod breath;
mod burn;
mod carcass;
mod components;
#[cfg(test)]
mod contract;
#[cfg(test)]
mod contracts;
mod hunt;
mod needs;
mod numbers;
mod place;
mod save;
mod schedule;
mod sheep;
mod systems;

use std::sync::Arc;

use bevy_ecs::prelude::*;
use defs::FireBreath;
use dragon_core::{EntityId, PlayerId, TICK};
use flight::{Mind, Mode, Poses};
use protocol::{Order, Snapshot};
use serde::{Deserialize, Serialize};
use world::burns::Burns;
use world::island::Island;
use world::trunks::Trunks;

use body::Body;
use components::{BreathReserve, Burning, Clock, Handling, Hunt, Meals, Mood, Needs, NextId, Orders, SheepEntity, SheepIs, Stand, Toasted};
pub use numbers::Numbers;
pub use save::{Save, SaveError};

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

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Id(EntityId);

/// Whoever controls it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Pilot(PlayerId);

impl NextId {
    /// An id that nobody had before.
    fn take(&mut self) -> EntityId {
        let new = EntityId(self.next);
        self.next += 1;
        new
    }
}

pub struct Simulation {
    world: World,
    schedule: Schedule,
}

impl Simulation {
    pub fn new(land: Land, reflexes: Reflexes, numbers: Numbers) -> Self {
        let mut world = World::new();
        world.insert_resource(land);
        world.insert_resource(Clock { tick: 0, hour: numbers.defs.weather.begins_at_hour.into() });
        world.insert_resource(reflexes);
        world.insert_resource(NextId { next: 1 });
        world.insert_resource(Orders::default());
        world.insert_resource(Meals::default());
        world.insert_resource(Burning::default());
        births::permit::<SheepEntity>(&mut world);
        let mut simulation = Self { world, schedule: schedule::tick() };
        simulation.tune(numbers);
        sheep::settle(&mut simulation.world);
        simulation
    }

    /// Takes changed numbers from the data files.
    pub fn tune(&mut self, numbers: Numbers) {
        let Numbers { poses, defs } = numbers;
        self.world.insert_resource(Looks(poses));
        defs.insert_into(&mut self.world);
    }

    /// Follows the orders and goes one tick on.
    pub fn step(&mut self, orders: &[Order]) {
        self.world.resource_mut::<Orders>().sent.extend_from_slice(orders);
        self.schedule.run(&mut self.world);
    }
    /// Everything that has burned. Snapshots only say what caught fire just now.
    pub fn burns(&self) -> &Burns {
        &self.world.resource::<Burning>().burns
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let clock = self.world.resource::<Clock>().clone();
        let fire = *self.world.resource::<FireBreath>();
        let mut all = self.world.query::<(&Id, Option<&Pilot>, &Body, &BreathReserve, &Hunt, &Needs)>();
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
                breath: breath.flame,
                fuel: breath.fuel,
                recharging: breath.recharging(&fire),
                prey: hunt.prey,
                hunts: hunt.goes,
                fed: needs.fed,
                water: needs.water,
                style: body.style,
            })
            .collect();
        dragons.sort_by_key(|dragon| dragon.id);
        let mut all = self.world.query::<(&Id, &SheepIs, &Stand, &Mood, &Handling, &Toasted)>();
        let shown =
            |(id, is, stand, mood, handling, toasted): (&_, &_, &_, &_, &_, &_)| sheep::shown(id, is, stand, mood, handling, toasted);
        let mut sheep: Vec<protocol::Sheep> = all.iter(&self.world).map(shown).collect();
        sheep.sort_by_key(|sheep| sheep.id);
        let lit = self.world.resource::<Burning>().lit.clone();
        Snapshot { tick: clock.tick, hour: clock.hour as f32, time: clock.tick as f64 * TICK, dragons, sheep, lit }
    }
}
