//! Everything in the recordings that uses names from inside `sim`: how a world gets its numbers, which of them change
//! while it runs, and what is not in a snapshot. Two versions of the game may differ in all of that, so this is the only
//! file that is not the same in both. Whatever it does has to mean the same.

use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use defs::{Definitions, FormName};
use dragon_core::EntityId;
use dragon_core::glam::{DVec3, Vec3};
use flight::Mind;
use protocol::animal::{Doing, Loose};
use protocol::{Animal, Fish, Snapshot, fish};
use serde::Serialize;
use sim::breath::Jets;
use sim::{Land, Reflexes, Simulation};
use world::burns::Burns;
use world::island::Island;
use world::trunks::Trunks;

use crate::pastures::{HERDS, Herd, SHOALS, regions, waters};

/// An animal as older versions sent it. This and all that is called old can go once `main` has numbers for creatures too.
type Old = (EntityId, u64, DVec3, f32, f32, Doing, Vec3, Option<Loose>, f32);

/// A trout as older versions sent it.
#[derive(Debug, Serialize)]
pub struct Trout {
    id: EntityId,
    length: f32,
    position: DVec3,
    yaw: f32,
    pitch: f32,
    pace: f32,
    doing: fish::Doing,
    deep: f32,
}

/// Which numbers a simulation has.
#[derive(Clone, Copy, Default)]
pub enum Tuned {
    /// Those in the data files.
    #[default]
    Usual,
    /// Some others of each feature.
    Changed,
    /// Other ones for fights.
    Fierce,
    /// New dragons have little water in them.
    Thirsty,
    /// The same, and the only herd is at this place, in metres to the east and to the south.
    ThirstyShepherd(f64, f64),
}

pub struct World {
    pub island: Arc<Island>,
    pub trunks: Arc<Trunks>,
    mind: Reflexes,
    numbers: Definitions,
}

impl World {
    pub fn read(assets: &Path) -> Result<Self, Box<dyn Error>> {
        let island = Arc::new(Island::load(&assets.join("island"))?);
        let nature = world::nature::Nature::read(&assets.join("data"))?;
        let trunks = Arc::new(Trunks::new(&island, &nature));
        let mind = Reflexes(Arc::new(Mind::load(assets.join("data/flight.mind"))?));
        let mut numbers = Definitions::read(&assets.join("data"))?;
        // Herds that find their place by luck would make other recordings whenever anything about regions changes.
        numbers.regions = [regions(&numbers, &HERDS), waters(&numbers, &SHOALS)].concat();
        Ok(Self { island, trunks, mind, numbers })
    }

    /// The middle of the trunk of an animal.
    pub fn middle(&self, animal: &Animal) -> DVec3 {
        animal.middle(&self.numbers.creatures)
    }

    /// Animals in the bytes that they had before every creature had a number. So the recordings of both versions can be
    /// compared: rams were 0, ewes 1, lambs 2 and deer 3.
    pub fn old(&self, animals: &[Animal]) -> Vec<Old> {
        let old = |animal: &Animal| {
            let kind = match (animal.creature, animal.form) {
                (0, form) => form as u64,
                (1, FormName::Male) => 3,
                (creature, form) => 4 + 4 * u64::from(creature) + form as u64,
            };
            let Animal { id, position, yaw, pace, doing, gaze, loose, toasted, .. } = animal.clone();
            (id, kind, position, yaw, pace, doing, gaze, loose, toasted)
        };
        animals.iter().map(old).collect()
    }

    /// The same for fish, which were all trout. The sort is in the upper half of the id, and that of trout is 0.
    pub fn old_fish(&self, fish: &[Fish]) -> Vec<Trout> {
        let old = |fish: &Fish| {
            let Fish { id, fish, length, position, yaw, pitch, pace, doing, deep } = *fish;
            Trout { id: EntityId(id.0 ^ (u64::from(fish) << 32)), length, position, yaw, pitch, pace, doing, deep }
        };
        fish.iter().map(old).collect()
    }

    fn land(&self) -> Land {
        Land { island: self.island.clone(), trunks: self.trunks.clone() }
    }

    pub fn begin(&self, tuned: Tuned) -> Simulation {
        Simulation::new(self.land(), self.mind.clone(), self.numbers(tuned))
    }

    /// Changes the numbers of a simulation that runs, as F5 does it.
    pub fn tune(&self, sim: &mut Simulation, tuned: Tuned) {
        sim.tune(self.numbers(tuned));
    }

    fn numbers(&self, tuned: Tuned) -> Definitions {
        let mut numbers = self.numbers.clone();
        match tuned {
            Tuned::Usual => {}
            Tuned::Changed => {
                numbers.weather.day_minutes = 10.0;
                numbers.diet.full_belly_minutes = 0.5;
                numbers.diet.full_drink_minutes = 4.0;
                numbers.diet.drink_seconds = 3.0;
                numbers.fire_breath.fuel_seconds = 3.0;
                numbers.fire_breath.refill_seconds = 9.0;
                numbers.temperaments[0].moves.run_speed = 7.0;
                numbers.temperaments[0].fears.flee_metres = 120.0;
                numbers.swimmings[0].cruise_speed = 0.7;
                numbers.swimmings[0].fish_flee = 40.0;
                numbers.swimmings[0].rises_every = 10.0;
                numbers.roasting.roast_seconds = 0.3;
                numbers.hunting.eats_after_seconds = 0.2;
            }
            Tuned::Fierce => {
                numbers.biting.bite_damage = 25.0;
                numbers.biting.bite_again_seconds = 0.8;
                numbers.fire_harm.fire_damage = 12.0;
                numbers.fire_harm.burning_seconds = 8.0;
                numbers.crash_harm.crash_damage = 80.0;
                numbers.healing.weight_counts = 1.0;
                numbers.healing.heals_after_seconds = 2.0;
                numbers.healing.heals_seconds = 20.0;
                numbers.healing.rests_seconds = 6.0;
                numbers.opponent_mind.reacts_seconds = 0.1;
                numbers.opponent_mind.thinks_seconds = 0.2;
                numbers.opponent_mind.warns_seconds = 0.5;
                numbers.opponent_mind.takes_bites = 1.0;
                numbers.opponent_mind.dodges_bites = 0.9;
            }
            Tuned::Thirsty => numbers.diet.begins_watered = 0.3,
            Tuned::ThirstyShepherd(x, z) => {
                numbers.diet.begins_watered = 0.3;
                numbers.regions = [regions(&numbers, &[Herd { at: [x, z], ..HERDS[0] }]), waters(&numbers, &SHOALS)].concat();
            }
        }
        numbers
    }
}

/// The drops of breath, as a client makes them from the snapshots.
#[derive(Default)]
pub struct Drops(Jets);

impl Drops {
    pub fn follow(&mut self, world: &World, tuned: Tuned, now: &Snapshot) {
        self.0.follow(&world.numbers(tuned).fire_breath, &world.land(), now);
    }

    /// Where each drop of a dragon is, how fast it is, and its age, with all their bits.
    pub fn bytes(&self, id: EntityId) -> Vec<u8> {
        let drops: Vec<_> = self.0.of(id).iter().map(|drop| (drop.at, drop.velocity, drop.age)).collect();
        postcard::to_stdvec(&drops).expect("drops can always be written")
    }
}

/// Everything that has burned so far.
pub fn burns(sim: &Simulation) -> &Burns {
    sim.burns()
}

/// What a player sends whose window is not in front.
pub fn waits(world: &World, me: &protocol::Dragon, aim: dragon_core::glam::Vec3) -> protocol::Steer {
    me.waits(&world.numbers.flight_feel, aim)
}
