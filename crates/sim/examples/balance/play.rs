//! The player of the balance runs. It only knows what a snapshot says, looks somewhere and presses keys, as real ones do.

use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use defs::{Creature, Definitions, FormName};
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, PlayerId, TICK_RATE, lerp};
use flight::Mind;
use flight::anatomy::size_of;
use protocol::{Animal, Command, Dragon, Mode, Order, Snapshot, Steer};
use sim::pasture::{Homes, Pasture};
use sim::{Land, Reflexes, Simulation};
use world::island::Island;
use world::trunks::Trunks;

use crate::pastures::{HERDS, SHOALS, herds, waters};
use crate::targets::{TargetAge, ToolDefinitions};

const ME: PlayerId = PlayerId(1);

/// The middle of a pasture on the map.
pub fn middle(herd: &Pasture) -> DVec3 {
    DVec3::new(herd.at.x, 0.0, herd.at.y)
}

pub struct World {
    pub land: Land,
    mind: Reflexes,
    pub numbers: Definitions,
    /// Sheep and deer at places that never change, so that changes of the map don't count as changes of the balance. Some
    /// herds are as small as there can be, some as large, and the one on the meadow is the largest.
    pub herds: Vec<Pasture>,
    /// How heavy a dragon of each age is, in kilograms.
    pub ages: [f32; TargetAge::ALL.len()],
}

impl World {
    pub fn read(assets: &Path, tools: &ToolDefinitions) -> Result<Self, Box<dyn Error>> {
        let data = assets.join("data");
        let ages = TargetAge::ALL.map(|age| tools.dragon_ages[age as usize].weighs);
        let island = Arc::new(Island::load(&assets.join("island"))?);
        let nature = world::nature::Nature::read(&data)?;
        let land = Land { trunks: Arc::new(Trunks::new(&island, &nature)), island };
        let numbers = Definitions::read(&data)?;
        let size = |(i, herd): (usize, Pasture)| {
            let share = [0.5, 0.25, 1.0, 0.0, 0.75][i % 5]; // fixed: from the smallest to the largest herd of its creature
            let own = &numbers.creatures[herd.creature as usize].forms;
            let form = |name: FormName| own.iter().find(|form| form.form == name);
            let count = |name| form(name).map_or(0, |form| lerp(form.fewest as f32, form.most as f32, share).round() as u32);
            let [males, females, young] = FormName::ALL.map(count);
            Pasture { males, females, young, ..herd }
        };
        let herds = herds(&numbers, &HERDS).into_iter().enumerate().map(size).collect();
        Ok(Self { land, mind: Reflexes(Arc::new(Mind::load(data.join("flight.mind"))?)), numbers, herds, ages })
    }

    /// The shoals are always the same, because opponents get their luck from how many live in the world before them.
    pub fn begin(&self, numbers: Definitions, herds: Vec<Pasture>) -> Simulation {
        let shoals = waters(&numbers, &SHOALS);
        Simulation::with_homes(self.land.clone(), self.mind.clone(), numbers, Homes { herds, shoals })
    }

    /// Some metres above the ground, or above the water where there is some.
    pub fn above(&self, x: f64, z: f64, high: f64) -> DVec3 {
        let (ground, water) = self.land.island.height_and_water(x, z);
        DVec3::new(x, f64::from(water.map_or(ground, |water| water.max(ground))) + high, z)
    }
}

pub struct Play {
    pub sim: Simulation,
    pub now: Snapshot,
    pub steer: Steer,
    /// The sheep that the player looks at.
    pub watches: Option<EntityId>,
    /// It flies past a sheep, to come back for another try.
    past: bool,
    creatures: Vec<Creature>,
    size: f32,
    ticks: u32,
}

impl Play {
    /// `start` says where the dragon begins, once the herds stand on their pastures.
    pub fn new(world: &World, mass: f32, numbers: Definitions, herds: Vec<Pasture>, start: impl FnOnce(&Snapshot) -> DVec3) -> Self {
        let creatures = numbers.creatures.clone();
        let mut sim = world.begin(numbers, herds);
        let at = start(&sim.snapshot());
        let orders = [Command::Join, Command::SetMass(mass), Command::Move(at)];
        sim.step(&orders.map(|command| Order { player: ME, command }));
        let now = sim.snapshot();
        let steer = Steer { aim: Vec3::NEG_Z, ..Default::default() };
        Self { sim, now, steer, watches: None, past: false, creatures, size: size_of(mass), ticks: 0 }
    }

    pub fn me(&self) -> &Dragon {
        self.now.of(ME).expect("it never leaves")
    }

    pub fn seconds(&self) -> f32 {
        self.ticks as f32 / TICK_RATE as f32
    }

    pub fn sheep(&self, id: EntityId) -> Option<&Animal> {
        self.now.animals.iter().find(|sheep| sheep.id == id)
    }

    pub fn held(&self) -> Option<&Animal> {
        let me = self.me().id;
        self.now.animals.iter().find(|sheep| sheep.held_by(me).is_some())
    }

    pub fn step(&mut self, commands: &[Command]) {
        let steer = Command::Steer(self.steer);
        let orders: Vec<_> = [&steer].into_iter().chain(commands).map(|command| Order { player: ME, command: command.clone() }).collect();
        self.sim.step(&orders);
        self.now = self.sim.snapshot();
        self.ticks += 1;
    }

    /// Lets time pass and does nothing.
    pub fn watch(&mut self) {
        self.sim.step(&[]);
        self.now = self.sim.snapshot();
        self.ticks += 1;
    }

    pub fn go(&mut self, seconds: f32, steer: Steer) {
        self.steer = steer;
        for _ in 0..(seconds * TICK_RATE as f32) as u32 {
            self.step(&[]);
        }
    }

    /// Looks at the sheep that it watches, and goes there.
    pub fn look(&mut self) {
        let Some(sheep) = self.watches.and_then(|id| self.sheep(id)) else { return };
        let me = self.me();
        let to = (sheep.middle(&self.creatures) - me.pose.position).as_vec3();
        let way = me.velocity.with_y(0.0).normalize_or(me.pose.ahead().with_y(0.0));
        // Nobody can turn to something close beside or behind them. They fly on for a bit, and turn around then.
        // The same player as in tests/hunt.rs, in lengths of the dragon.
        let (far, off) = (to.length() / self.size, way.angle_between(to.with_y(0.0)));
        let air = me.pose.mode == Mode::Air && self.steer.ahead > 0.0;
        self.past = air && if self.past { far < 60.0 && off > 0.3 } else { off > 0.6 && far < 35.0 };
        self.steer.aim = if self.past { way.with_y(0.1) } else { to }.normalize_or(way);
    }

    /// Walks a few steps until it faces where the player looks. A dragon that stands only turns its head.
    pub fn face(&mut self) {
        let until = self.seconds() + 8.0; // nobody turns for longer
        while self.seconds() < until {
            self.look();
            let to = self.steer.aim.with_y(0.0).normalize_or_zero();
            if self.me().pose.ahead().with_y(0.0).angle_between(to) < 0.15 {
                break;
            }
            self.steer.walk = to * 0.4;
            self.step(&[]);
        }
        self.steer.walk = Vec3::ZERO;
    }

    /// Whichever is the nearest, and not in somebody's paws.
    fn nearest(&self) -> Option<EntityId> {
        let at = self.me().pose.position;
        let free = self.now.animals.iter().filter(|sheep| sheep.loose.is_none_or(|loose| loose.held.is_none()));
        free.min_by(|a, b| a.position.distance(at).total_cmp(&b.position.distance(at)).then(a.id.cmp(&b.id))).map(|sheep| sheep.id)
    }

    /// Holds the key and goes for what it watches, or else for the nearest, in the air or on foot. Says how many seconds that
    /// took. What it had to land for is no catch in the air.
    pub fn hunt(&mut self, flies: bool, seconds: f32) -> Option<f32> {
        let from = self.seconds();
        self.step(&[Command::Hunt(false), Command::Hunt(true)]);
        while self.held().is_none() {
            if self.seconds() - from > seconds {
                return None;
            }
            let passed = self.past;
            self.watches = self.watches.filter(|id| self.sheep(*id).is_some()).or_else(|| self.nearest());
            self.steer.ahead = f32::from(flies);
            self.look();
            if passed && !self.past {
                self.watches = self.nearest();
                self.look();
            }
            let grounded = self.me().pose.mode != Mode::Air;
            self.steer.up = f32::from(flies && grounded);
            self.steer.walk = self.steer.aim.with_y(0.0).normalize_or_zero();
            self.steer.burst = grounded;
            // Once in a second, whoever sees that the dragon doesn't go for it presses the key again.
            let again = !self.me().hunts && self.ticks.is_multiple_of(TICK_RATE);
            self.step(if again { &[Command::Hunt(false), Command::Hunt(true)] } else { &[] });
        }
        (!flies || self.me().pose.mode == Mode::Air).then(|| self.seconds() - from)
    }

    /// Holds the key until it has swallowed what it caught. Gives that sheep as it was, and how full the dragon was before
    /// and after it.
    pub fn eat(&mut self) -> Option<(Animal, f32, f32)> {
        let mut meal = self.held()?.clone();
        self.watches = None;
        let flies = self.me().pose.mode == Mode::Air;
        let ahead = self.me().velocity.with_y(0.0).normalize_or(self.me().pose.ahead());
        self.steer = Steer { aim: ahead.with_y(0.05).normalize(), ahead: f32::from(flies), ..Default::default() };
        let until = self.seconds() + 20.0; // far longer than any dragon needs
        loop {
            let before = self.me().fed;
            self.step(&[]);
            match self.sheep(meal.id) {
                Some(sheep) => meal = sheep.clone(),
                None => {
                    let after = self.me().fed;
                    self.step(&[Command::Hunt(false)]);
                    return Some((meal, before, after));
                }
            }
            if self.seconds() > until {
                return None;
            }
        }
    }
}
