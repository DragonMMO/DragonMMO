//! Writes down what the simulation does in many scenarios, to see whether a change of the code changed the game.
//!
//! ```text
//! cargo run --release -p sim --example record -- <assets> <folder> [part of a name]
//! cargo run --release -p sim --example record -- compare <folder> <other folder>
//! ```
//!
//! Run it with the old code and with the new one on the same PC, and compare the two folders. Never compare with what
//! another PC wrote: its processor may round differently. A file has a line for each tick with a fingerprint of the
//! dragons, the sheep, the fire and the drops of breath, and every second also some numbers to read.
//!
//! Each scenario runs twice. The second time it is saved, and loaded into a new simulation, again and again. So
//! whatever a save forgets shows too, although it is in no snapshot.

mod play;
mod scenarios;
mod setup;

use std::error::Error;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use scenarios::{SCENARIOS, Scenario};
use setup::World;

/// Ticks between two saves in the second run. Not a round number, so that they fall into the middle of things.
const SAVES: u32 = 157;

/// FNV-1a. The one of the standard library may change with the next Rust.
fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3))
}

fn record(world: &World, scenario: &Scenario, saves: bool) -> String {
    let mut out = String::new();
    let mut play = play::Play::new(world, scenario.seed());
    for tick in 0..scenario.ticks {
        (scenario.players)(&mut play, tick);
        play.step();
        if saves && tick % SAVES == SAVES - 1 {
            play.reload();
        }
        let now = &play.now;
        let [dragons, sheep, lit] = [format!("{:?}", now.dragons), format!("{:?}", now.sheep), format!("{:?}", now.lit)];
        let drops = now.dragons.iter().map(|dragon| format!("{:?}", play.jets.of(dragon.id))).collect::<String>();
        let prints = [&dragons, &sheep, &lit, &drops].map(|text| fingerprint(text.as_bytes()));
        write!(out, "{} {:?}", now.tick, now.hour).unwrap();
        prints.iter().for_each(|print| write!(out, " {print:016x}").unwrap());
        out.push('\n');
        if tick % 60 == 59 {
            let burns = postcard::to_stdvec(play.sim.burns()).expect("burnt land can always be written");
            writeln!(out, "  burnt {:016x}, {} trees", fingerprint(&burns), play.sim.burns().trees().0.len()).unwrap();
            for dragon in now.dragons.iter().take(4) {
                let p = dragon.pose.position;
                let numbers = [dragon.reserve, dragon.fuel, dragon.fed, dragon.water, dragon.velocity.length()];
                let hunt = (dragon.prey, dragon.hunts, dragon.recharging);
                writeln!(out, "  {:?} {:?} at {:.2} {:.2} {:.2}, {numbers:?} {hunt:?}", dragon.id, dragon.pose.mode, p.x, p.y, p.z)
                    .unwrap();
            }
            let count = |what: fn(&protocol::Sheep) -> bool| now.sheep.iter().filter(|sheep| what(sheep)).count();
            let loose = count(|sheep| sheep.loose.is_some());
            let held = count(|sheep| sheep.loose.is_some_and(|loose| loose.held.is_some()));
            let toasted = now.sheep.iter().map(|sheep| sheep.toasted).sum::<f32>();
            writeln!(out, "  {} sheep, {loose} loose, {held} held, toasted {toasted:?}", now.sheep.len()).unwrap();
        }
    }
    out
}

/// Names the first line in which two folders differ, for each scenario. Gives the number of scenarios that do.
fn compare(one: &Path, other: &Path) -> Result<usize, Box<dyn Error>> {
    let names = |folder: &Path| -> Result<Vec<String>, Box<dyn Error>> {
        let mut names: Vec<_> =
            fs::read_dir(folder)?.map(|file| Ok(file?.file_name().to_string_lossy().into())).collect::<Result<_, Box<dyn Error>>>()?;
        names.sort();
        Ok(names)
    };
    let (all, others) = (names(one)?, names(other)?);
    if all != others || all.is_empty() {
        return Err(format!("the folders don't have the same scenarios: {all:?} and {others:?}").into());
    }
    let mut differ = 0;
    for name in &all {
        let (a, b) = (fs::read_to_string(one.join(name))?, fs::read_to_string(other.join(name))?);
        if a == b {
            continue;
        }
        differ += 1;
        let line = a.lines().zip(b.lines()).position(|(a, b)| a != b);
        let line = line.unwrap_or(a.lines().count().min(b.lines().count()));
        let show = |text: &str| text.lines().nth(line).unwrap_or("nothing").to_owned();
        println!("{name}: differs from line {}\n    {}\n    {}", line + 1, show(&a), show(&b));
    }
    println!("{} of {} recordings are the same", all.len() - differ, all.len());
    Ok(differ)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let texts: Vec<&str> = args.iter().map(String::as_str).collect();
    let (assets, folder, part) = match texts[..] {
        ["compare", one, other] => {
            let differ = compare(Path::new(one), Path::new(other))?;
            return if differ == 0 { Ok(()) } else { Err(format!("{differ} recordings differ").into()) };
        }
        [assets, folder] => (assets, PathBuf::from(folder), ""),
        [assets, folder, part] => (assets, PathBuf::from(folder), part),
        _ => return Err("record <assets> <folder> [part of a name], or record compare <folder> <other folder>".into()),
    };
    fs::create_dir_all(&folder)?;
    let world = World::read(Path::new(assets))?;
    let runs: Vec<_> =
        SCENARIOS.iter().filter(|scenario| scenario.name.contains(part)).flat_map(|one| [(one, false), (one, true)]).collect();
    runs.par_iter().try_for_each(|(scenario, saves)| {
        let name = format!("{}{}.txt", scenario.name, if *saves { "-saved" } else { "" });
        fs::write(folder.join(name), record(&world, scenario, *saves))
    })?;
    println!("{} recordings in {}", runs.len(), folder.display());
    Ok(())
}
