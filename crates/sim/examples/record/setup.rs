//! How a recording gets its world. Only this file knows how the numbers are loaded, so it is the only one that changes
//! when that does.

use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use flight::Mind;
use sim::{Land, Numbers, Reflexes, Simulation};
use world::island::Island;
use world::trunks::Trunks;

pub struct World {
    pub land: Land,
    mind: Reflexes,
    numbers: Numbers,
}

impl World {
    pub fn read(assets: &Path) -> Result<Self, Box<dyn Error>> {
        let island = Arc::new(Island::load(&assets.join("island"))?);
        let nature = world::read_text(assets.join("data/nature.ron"))?;
        let land = Land { trunks: Arc::new(Trunks::new(&island, &nature)), island };
        let mind = Reflexes(Arc::new(Mind::load(assets.join("data/flight.mind"))?));
        Ok(Self { land, mind, numbers: Numbers::read(&assets.join("data"))? })
    }

    pub fn begin(&self) -> Simulation {
        Simulation::new(self.land.clone(), self.mind.clone(), self.numbers.clone())
    }

    pub fn spray(&self) -> defs::FireBreath {
        self.numbers.defs.fire_breath
    }

    /// Some numbers of each feature that can change while the game runs, as F5 does it.
    pub fn retuned(&self) -> Numbers {
        let mut numbers = self.numbers.clone();
        numbers.defs.weather.day_minutes = 10.0;
        numbers.defs.diet.full_belly_minutes = 0.5;
        numbers.defs.diet.full_drink_minutes = 4.0;
        numbers.defs.fire_breath.fuel_seconds = 3.0;
        numbers.defs.fire_breath.refill_seconds = 9.0;
        numbers.defs.sheep_life.run_speed = 7.0;
        numbers.defs.sheep_life.flee_metres = 120.0;
        numbers.defs.roasting.roast_seconds = 0.3;
        numbers.defs.hunting.eats_after_seconds = 0.2;
        numbers
    }
}
