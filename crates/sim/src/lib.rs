//! The simulation: what is true in the world. It needs no window and no graphics card, and it does
//! not know which dragon belongs to whoever is watching.
//!
//! A tick is a list of systems, in `systems/`. The ontology says in which order they run and what each may touch, and
//! `components.rs`, `schedule.rs` and `contracts.rs` are generated from it. How dragons move is the business of the
//! `flight` crate.

mod appearance;
mod births;
mod body;
pub mod breath;
mod burn;
mod carcass;
mod combat;
mod components;
#[cfg(test)]
mod contract;
#[cfg(test)]
mod contracts;
mod deeds;
mod drink;
mod effects;
#[cfg(test)]
mod effects_tests;
pub mod fireball;
mod fish;
mod grapple;
mod herd;
mod hunt;
pub mod minds;
mod needs;
pub mod oil;
pub mod pasture;
mod place;
mod save;
mod schedule;
pub mod splash;
mod systems;
mod together;
mod when;

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::schedule::SingleThreadedExecutor;
use bevy_tasks::{ComputeTaskPool, TaskPoolBuilder};
use defs::{Biting, Clawing, Definitions, Dodging, FireBreath, Fireball, Grappling};
use dragon_core::{EntityId, PlayerId, TICK};
use flight::{Mind, Mode, Poses};
use protocol::{Order, Snapshot};
use serde::{Deserialize, Serialize};
use world::burns::Burns;
use world::island::Island;
use world::trunks::Trunks;

use body::Body;
use components::{
    AnimalEntity, Appearance, BreathReserve, Breed, Burning, Clock, Deeds, DragonEntity, Earlier, Effects, Fighter, Fireballs, Handling,
    Hunt, Mood, Needs, NextId, Orders, Pastures, Stand, Swimmer, Thirst, Toasted, WorldSeed,
};
use grapple::Grip;
use minds::Rival;
use pasture::{Homes, Pasture};
pub use save::{Save, SaveError};

/// What dragons learned about flying, from `assets/data/flight.mind`.
#[derive(Clone, Resource)]
pub struct Reflexes(pub Arc<Mind>);

/// The key poses and the feel of flight, as the `flight` crate wants them.
#[derive(Resource)]
struct Moves(Poses);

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
    /// The world whose luck begins with 0. It is always the same one.
    pub fn new(land: Land, reflexes: Reflexes, defs: Definitions) -> Self {
        Self::with_luck(land, reflexes, defs, 0)
    }

    /// A world with its own luck. In another one, dragons look different, and there are other herds elsewhere.
    pub fn with_luck(land: Land, reflexes: Reflexes, defs: Definitions, seed: u64) -> Self {
        let homes = Homes::find(&land, &defs, seed);
        Self::begin(land, reflexes, defs, seed, homes)
    }

    /// The world whose luck begins with 0, but with these herds and shoals, for whoever needs them at a certain place. It
    /// has no regions, so no others come when it loads a save.
    pub fn with_homes(land: Land, reflexes: Reflexes, mut defs: Definitions, homes: Homes) -> Self {
        defs.regions.clear();
        Self::begin(land, reflexes, defs, 0, homes)
    }

    fn begin(land: Land, reflexes: Reflexes, defs: Definitions, seed: u64, homes: Homes) -> Self {
        let mut world = World::new();
        world.insert_resource(land);
        world.insert_resource(Clock { tick: 0, hour: defs.weather.begins_at_hour.into() });
        world.insert_resource(reflexes);
        world.insert_resource(NextId { next: 1 });
        world.insert_resource(WorldSeed { begins_with: seed });
        world.insert_resource(Pastures::default());
        world.insert_resource(Orders::default());
        world.insert_resource(Deeds::default());
        world.insert_resource(Earlier::default());
        world.insert_resource(Burning::default());
        world.insert_resource(Fireballs::default());
        world.insert_resource(fish::Waters::default());
        births::permit::<DragonEntity>(&mut world);
        births::permit::<AnimalEntity>(&mut world);
        let mut simulation = Self { world, schedule: schedule::tick() };
        simulation.tune(defs);
        herd::settle(&mut simulation.world, homes.herds);
        fish::settle(&mut simulation.world, &homes.shoals);
        simulation
    }

    /// Keeps it on the thread that calls it, for whoever runs many of them at once. The world is the same.
    pub fn alone(mut self) -> Self {
        self.schedule.set_executor(SingleThreadedExecutor::new());
        // With a single thread in the pool, nothing goes there at all.
        ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(1).build());
        self
    }

    /// Takes changed numbers from the data files.
    pub fn tune(&mut self, defs: Definitions) {
        self.world.insert_resource(Moves(Poses::new(&defs)));
        defs.insert_into(&mut self.world);
    }

    /// How large each herd is when it is complete, and where it lives, for whoever measures that.
    pub fn herds(&mut self) -> &mut Vec<Pasture> {
        &mut self.world.resource_mut::<Pastures>().into_inner().grazed
    }

    /// Follows the orders and goes one tick on.
    pub fn step(&mut self, orders: &[Order]) {
        self.world.resource_mut::<Orders>().sent.extend_from_slice(orders);
        self.schedule.run(&mut self.world);
    }

    /// What the minds of opponents have in mind, for whoever tunes them.
    pub fn plans(&mut self) -> Vec<(EntityId, minds::Plan)> {
        let mut all: Vec<_> = self.world.query::<(&Id, &Rival)>().iter(&self.world).map(|(id, mind)| (id.0, mind.plan)).collect();
        all.sort_by_key(|(id, _)| *id);
        all
    }

    /// Everything that has burned. Snapshots only say what caught fire just now.
    pub fn burns(&self) -> &Burns {
        &self.world.resource::<Burning>().burns
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let clock = self.world.resource::<Clock>().clone();
        let fire = *self.world.resource::<FireBreath>();
        let (biting, clawing) = (self.world.resource::<Biting>().clone(), self.world.resource::<Clawing>().clone());
        let (dodging, grappling) = (*self.world.resource::<Dodging>(), *self.world.resource::<Grappling>());
        let ball = *self.world.resource::<Fireball>();
        // Whoever is held shows the same as whoever holds it.
        let mut all = self.world.query::<(&Body, &Grip)>();
        let holds: Vec<_> = all.iter(&self.world).filter_map(|(body, grip)| grip.own(&grappling, &body.dragon)).collect();
        let mut all = self.world.query::<(
            &Id,
            Option<&Pilot>,
            (&Body, &Appearance),
            &BreathReserve,
            &Hunt,
            (&Needs, &Thirst),
            (&Fighter, &Effects, &Grip),
        )>();
        let pose = |body: &Body, thirst: &Thirst| {
            let mut pose = body.dragon.pose();
            thirst.drink.show(&mut pose);
            pose
        };
        let mut dragons: Vec<protocol::Dragon> = all
            .iter(&self.world)
            .map(|(id, pilot, (body, appearance), breath, hunt, (needs, thirst), (fighter, effects, grip))| protocol::Dragon {
                id: id.0,
                player: pilot.map(|pilot| pilot.0),
                pose: pose(body, thirst),
                velocity: body.dragon.velocity,
                hit: body.dragon.hit,
                touch: body.dragon.touch,
                tumbles: body.dragon.crash.tumbles(),
                paddle: if body.dragon.mode == Mode::Water { body.dragon.legs.phase } else { 0.0 },
                mass: body.anatomy.mass,
                reserve: body.dragon.reserve,
                breath: breath.flame,
                fuel: breath.fuel,
                recharging: breath.recharging(&fire),
                prey: hunt.prey,
                hunts: hunt.goes,
                pool: thirst.spot,
                drinks: thirst.drinks,
                fed: needs.fed,
                water: needs.water,
                fight: fighter.shown(
                    (&biting, &clawing, &dodging, &fire, &ball),
                    body,
                    breath,
                    grip.shown(id.0, &holds, &grappling, &body.dragon),
                ),
                effects: effects.shown(),
                style: body.style,
                look: appearance.look,
            })
            .collect();
        dragons.sort_by_key(|dragon| dragon.id);
        let mut all = self.world.query::<(&Id, &Breed, &Stand, &Mood, &Handling, &Toasted)>();
        let shown =
            |(id, is, stand, mood, handling, toasted): (&_, &_, &_, &_, &_, &_)| herd::shown(id, is, stand, mood, handling, toasted);
        let mut animals: Vec<protocol::Animal> = all.iter(&self.world).map(shown).collect();
        animals.sort_by_key(|animal| animal.id);
        let mut all = self.world.query::<(&Id, &Swimmer)>();
        let mut fish: Vec<protocol::Fish> = all.iter(&self.world).map(|(id, fish)| fish.shown(id.0)).collect();
        fish.sort_by_key(|fish| fish.id);
        let (balls, blasts) = self.world.resource::<Fireballs>().shown();
        let lit = self.world.resource::<Burning>().lit.clone();
        let (tick, hour, time) = (clock.tick, clock.hour as f32, clock.tick as f64 * TICK);
        Snapshot { tick, hour, time, dragons, animals, fish, balls, blasts, lit }
    }
}
