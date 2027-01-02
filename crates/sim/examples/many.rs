//! How long a tick, a snapshot and a blend take with thousands of animals and 16 dragons.
//!
//! `cargo run --release -p sim --example many -- assets`, while nothing else runs.

#[path = "../tests/pastures/mod.rs"]
mod pastures;

use std::error::Error;
use std::hint::black_box;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use defs::Definitions;
use dragon_core::PlayerId;
use flight::Mind;
use protocol::{Command, Order};
use sim::pasture::Homes;
use sim::{Land, Reflexes, Simulation};
use world::island::Island;
use world::nature::Nature;
use world::trunks::Trunks;

use crate::pastures::{HERDS, herds};

/// Milliseconds that the middle one of so many tries takes.
fn usual(tries: usize, mut each: impl FnMut()) -> f64 {
    let once = |_| {
        let start = Instant::now();
        each();
        start.elapsed().as_secs_f64() * 1e3
    };
    let mut all: Vec<f64> = (0..tries).map(once).collect();
    all.sort_by(f64::total_cmp);
    all[tries / 2]
}

fn main() -> Result<(), Box<dyn Error>> {
    let assets = std::env::args().nth(1).ok_or("say where the folder `assets` is")?;
    let (assets, data) = (Path::new(&assets), Path::new(&assets).join("data"));
    let island = Arc::new(Island::load(&assets.join("island"))?);
    let land = Land { trunks: Arc::new(Trunks::new(&island, &Nature::read(&data)?)), island };
    let mind = Reflexes(Arc::new(Mind::load(data.join("flight.mind"))?));
    println!("{:>8} {:>10} {:>14} {:>11} {:>12}", "animals", "tick, ms", "snapshot, ms", "blend, ms", "snapshot, kB");
    for times in [0, 1, 10, 25, 50, 100] {
        let numbers = Definitions::read(&data)?;
        // Many herds on the same pastures, because only herds of their own matter to animals.
        let homes = Homes { herds: herds(&numbers, &HERDS.repeat(times)), ..Default::default() };
        let mut sim = Simulation::with_homes(land.clone(), mind.clone(), numbers, homes);
        sim.step(&(1..=16).map(|i| Order { player: PlayerId(i), command: Command::Join }).collect::<Vec<_>>());
        (0..240).for_each(|_| sim.step(&[]));
        let tick = usual(300, || sim.step(&[]));
        let old = sim.snapshot();
        sim.step(&[]);
        let now = sim.snapshot();
        let shown = usual(30, || _ = black_box(sim.snapshot()));
        let blend = usual(30, || _ = black_box(old.blend(&now, 0.5)));
        let long = postcard::to_stdvec(&now.animals)?.len() as f64 / 1000.0;
        println!("{:>8} {tick:>10.2} {shown:>14.2} {blend:>11.2} {long:>12.0}", now.animals.len());
    }
    Ok(())
}
