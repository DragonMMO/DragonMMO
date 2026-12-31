//! Many dragons do the same all over the island each time this runs, and it prints a number for all that came
//! of it. If a change should leave the simulation as it is, the numbers before and after it are equal.
//!
//!     cargo run --release -p sim --example same

use std::error::Error;
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use defs::Definitions;
use dragon_core::PlayerId;
use flight::Mind;
use glam::{DVec3, Quat, Vec3};
use protocol::{Command, Order, Steer};
use sim::{Land, Reflexes, Simulation};
use world::island::Island;
use world::trunks::Trunks;

const DRAGONS: u32 = 48;
/// A minute and a half.
const TICKS: u32 = 5400;

/// FNV-1a, which gives another number for any other byte.
fn mix(sum: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(sum, |sum, byte| (sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3))
}

fn main() -> Result<(), Box<dyn Error>> {
    let data = Path::new("assets/data");
    let island = Arc::new(Island::load(Path::new("assets/island"))?);
    let trunks = Arc::new(Trunks::new(&island, &world::nature::Nature::read(data)?));
    let mind = Reflexes(Arc::new(Mind::load(data.join("flight.mind"))?));
    let places: Vec<DVec3> = island.info.places.iter().map(|place| Vec3::from(place.at).as_dvec3()).collect();
    let mut simulation = Simulation::new(Land { island: island.clone(), trunks }, mind, Definitions::read(data)?);

    let mut sum = 0xcbf2_9ce4_8422_2325;
    let start = Instant::now();
    for tick in 0..TICKS {
        let mut orders = Vec::new();
        for player in 1..=DRAGONS {
            let mut say = |command| orders.push(Order { player: PlayerId(player), command });
            let luck = |salt: u32| (player.wrapping_mul(2_654_435_761).wrapping_add(salt.wrapping_mul(40_503)) >> 8) as f32 / 16_777_216.0;
            if tick == 0 {
                say(Command::Join);
                say(Command::SetMass(if player % 3 == 0 { 5.0 } else { 400.0 + 3000.0 * luck(1) }));
            }
            // Every half minute, each goes to another place: over the land, low between trees, or on the ground.
            if tick % 1800 == 1 {
                let turn = tick / 1800;
                let place = places[(player + turn * 7) as usize % places.len()];
                let aside = Quat::from_rotation_y(luck(turn + 2) * TAU) * Vec3::X * 260.0 * luck(turn + 5);
                let at = place + aside.as_dvec3();
                let up = [2.0, 25.0, 120.0][(player + turn) as usize % 3];
                say(Command::Move(at.with_y(island.floor(at.with_y(900.0)).max(0.0) + up)));
            }
            // Wide turns, up and down, and some of them walk.
            if tick % 30 == player % 30 {
                let t = tick as f32 / 60.0;
                let yaw = luck(9) * TAU + (t * 0.23 + luck(10) * TAU).sin() * 2.0;
                let pitch = (t * 0.31 + luck(11) * TAU).sin() * 0.45 - 0.12;
                let aim = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch) * Vec3::NEG_Z;
                let burst = (tick / 120 + player).is_multiple_of(3);
                say(Command::Steer(Steer {
                    aim,
                    walk: aim.with_y(0.0).normalize_or(Vec3::NEG_Z),
                    ahead: 1.0,
                    up: pitch.signum() * 0.3,
                    burst,
                }));
                say(Command::Breathe((tick / 90 + player).is_multiple_of(5)));
                say(Command::Hunt((tick / 200 + player).is_multiple_of(4)));
            }
        }
        simulation.step(&orders);
        if tick % 10 == 0 || tick + 1 == TICKS {
            sum = mix(sum, &postcard::to_stdvec(&simulation.snapshot())?);
        }
        if (tick + 1) % 900 == 0 {
            println!("after {:3} s: {sum:016x}", (tick + 1) / 60);
        }
    }
    println!("{DRAGONS} dragons, {:.3} ms for a tick", start.elapsed().as_secs_f64() * 1000.0 / f64::from(TICKS));
    let burned = simulation.burns().pages().count();
    println!("{burned} pages of land and {} trees burned", simulation.burns().trees().0.len());
    Ok(())
}
