//! Sheets of pictures of a dodge: how a dragon throws itself aside, and the wind of that. This runs the game as it is, only
//! without its window.
//!
//!     cargo run --release -p client --example dodge -- <folder> [name]...
//!
//! Without names, it makes all sheets. `low_quality` draws them on Low instead of High, `young` with a hatchling, and `every` writes
//! each picture on its own as well. `full` draws them as large as a screen, and `calm` without the wind: what they say about time
//! then shows what the wind costs.

#[allow(unused)]
#[path = "../src/abilities.rs"]
mod abilities;
#[allow(unused)]
#[path = "../src/badges.rs"]
mod badges;
#[allow(unused)]
#[allow(unused)]
#[path = "../src/duel.rs"]
mod duel;
#[allow(unused)]
#[path = "../src/eye.rs"]
mod eye;
#[allow(unused)]
#[path = "../src/game.rs"]
mod game;
#[allow(unused)]
#[path = "../src/health.rs"]
mod health;
#[allow(unused)]
#[path = "../src/hints.rs"]
mod hints;
#[path = "../src/hotbar.rs"]
mod hotbar;
#[allow(unused)]
#[path = "../src/keys.rs"]
mod keys;
#[allow(unused)]
#[path = "../src/link.rs"]
mod link;
#[path = "../../tools/src/picture.rs"]
mod picture;
#[allow(unused)]
#[path = "../src/sound/mod.rs"]
mod sound;
#[allow(unused)]
#[path = "../src/symbols.rs"]
mod symbols;
#[allow(unused)]
#[path = "../src/tuning.rs"]
mod tuning;

use std::error::Error;
use std::path::{Path, PathBuf};

use dragon_core::TICK;
use flight::anatomy::{ADULT, HATCHLING, size_of};
use glam::{DQuat, DVec3, Vec3};
use protocol::{Command, Steer};
use render::{Camera, Frame, Quality, Renderer};

use eye::{Eye, Followed};
use game::Game;

const SIZE: [usize; 2] = [800, 500];
const FULL: [usize; 2] = [1920, 1080];
const ACROSS: usize = 3;
/// Seconds that it flies before it dodges, at least.
const BEFORE: f64 = 2.5;

/// From where one sees it.
enum View {
    /// As in the game.
    Player,
    /// Beside where the dragon would be without the dodge: degrees to the right of straight ahead, degrees up, and sizes away.
    Beside([f32; 3]),
}

struct Sheet {
    name: &'static str,
    place: &'static str,
    /// Sizes above the ground.
    high: f32,
    /// To the right, up and back.
    way: Vec3,
    view: View,
    hour: f32,
}

const PLAIN: Sheet = Sheet { name: "", place: "meadow", high: 24.0, way: Vec3::X, view: View::Player, hour: 10.0 };
/// Seconds since it began, for an adult.
const AT: [f64; 12] = [0.0, 0.05, 0.10, 0.17, 0.25, 0.33, 0.42, 0.52, 0.65, 0.80, 1.05, 1.50];

const SHEETS: [Sheet; 12] = [
    Sheet { name: "right", ..PLAIN },
    Sheet { name: "left", way: Vec3::NEG_X, ..PLAIN },
    Sheet { name: "up", way: Vec3::Y, ..PLAIN },
    Sheet { name: "down", way: Vec3::NEG_Y, ..PLAIN },
    Sheet { name: "back", way: Vec3::Z, ..PLAIN },
    Sheet { name: "front", view: View::Beside([20.0, 6.0, 13.0]), ..PLAIN },
    Sheet { name: "side", way: Vec3::Y, view: View::Beside([85.0, 5.0, 14.0]), ..PLAIN },
    Sheet { name: "stops", way: Vec3::Z, view: View::Beside([70.0, 5.0, 14.0]), ..PLAIN },
    Sheet { name: "low", high: 3.0, ..PLAIN },
    Sheet { name: "trees", high: 2.8, view: View::Beside([150.0, 14.0, 13.0]), ..PLAIN },
    Sheet { name: "water", place: "lake", high: 2.5, view: View::Beside([30.0, 12.0, 16.0]), ..PLAIN },
    Sheet { name: "evening", hour: 19.0, ..PLAIN },
];

/// How to draw them.
struct Look {
    size: [usize; 2],
    quality: Quality,
    every: bool,
    calm: bool,
    mass: f32,
}

fn film(sheet: &Sheet, folder: &Path, look: &Look) -> Result<(), Box<dyn Error>> {
    let Look { size: [across, down], quality, every, calm, mass } = *look;
    let assets = Path::new("assets");
    let mut game = Game::with_luck(assets, 0)?;
    let mut renderer = Renderer::for_pictures([across, down].map(|x| x as u32), assets, &game.scene, quality.into())?;
    let island = game.scene.island.clone();
    let place = island.place(sheet.place).ok_or("no such place")?;
    let size = size_of(mass);
    let pace = f64::from((size / 9.81).sqrt());
    let land = game.land.clone();
    let ground = |at: DVec3| {
        let bare = f64::from(island.height(at.x, at.z)).max(island.water(at.x, at.z).unwrap_or(f32::MIN).into());
        land.trunks.top(at, 9.0).map_or(bare, |top| top.max(bare))
    };
    // The nearest water that is wide enough.
    let around = |many: i32, apart: f64| {
        (0..many).map(move |i| DQuat::from_rotation_y(f64::from(i) * 2.4) * DVec3::NEG_Z * (f64::from(i).sqrt() * apart))
    };
    let wet = |at: DVec3| around(60, 9.0).all(|off| island.water(at.x + off.x, at.z + off.z).is_some());
    // The nearest crown with others around it. Its top is what the dragon flies above.
    let top = |at: DVec3| land.trunks.top(at, 9.0);
    let wood = |at: DVec3| around(20, 9.0).all(|off| top(at + off).is_some());
    let place = match sheet.name {
        "trees" => around(4000, 25.0).map(|off| place + off).find(|at| wood(*at)).ok_or("no wood")?,
        "water" => around(4000, 25.0).map(|off| place + off).find(|at| wet(*at)).ok_or("no water")?,
        _ => place,
    };
    // It flies north, and dodges above the place itself. It comes down to there from above.
    let start = place + DVec3::Z * (BEFORE * 9.0 * f64::from((9.81 * size).sqrt()));
    let high = ground(place) + f64::from(sheet.high * size);
    let above = if sheet.high < 10.0 { 14.0 * f64::from(size) } else { 0.0 };
    game.send(Command::SetMass(mass));
    game.send(Command::Move(start.with_y(high + 200.0)));
    game.send(Command::SetHour(sheet.hour));
    game.pass(TICK);
    let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.0);
    eye.pitch = -0.08;
    let mut sheets = vec![0u8; across * ACROSS * down * AT.len().div_ceil(ACROSS) * 4];
    let (mut next, mut costs, mut from) = (0, Vec::new(), None);
    let mut begins = i32::MAX;
    for tick in 0.. {
        if tick == 60 {
            game.send(Command::Move(start.with_y(high + above)));
        }
        let flies = game.pass(0.0);
        let me = game.me(&flies).ok_or("no dragon")?;
        let low = ((me.pose.position.y - ground(me.pose.position)) / f64::from(size)) as f32 - sheet.high;
        let sinks = if sheet.high < 10.0 { (-0.07 * low).clamp(-0.5, 0.2) } else { 0.0 };
        game.steer(Steer { aim: Vec3::new(0.0, sinks, -1.0).normalize(), walk: Vec3::ZERO, ahead: 1.0, up: 0.0, burst: false });
        let there = sheet.high > 10.0 || low < 0.6;
        if begins == i32::MAX && tick >= 60 + (BEFORE / TICK) as i32 && there {
            begins = tick + 1;
        }
        if tick > 60 * 15 {
            return Err(format!("{}: it never gets there", sheet.name).into());
        }
        if tick == begins {
            game.send(Command::Snap(sheet.way));
        }
        let shown = game.pass(TICK);
        let mut dragons = game.dragons(TICK as f32, &shown);
        game.spin(&shown, &dragons);
        let me = game.me(&shown).ok_or("no dragon")?;
        if tick == begins - 1 {
            from = Some((me.pose.position, me.velocity.as_dvec3()));
        }
        game.felt.drain(..).for_each(|felt| eye.hit(felt.way, felt.hard));
        game.dodged.take().into_iter().for_each(|way| eye.dodge(way));
        let seen = eye.look(&Followed::new(Some(me)), &island, TICK);
        let Some((at, velocity)) = from else { continue };
        let since = f64::from(tick - begins) * TICK;
        let camera = match sheet.view {
            View::Player => seen,
            View::Beside([right, up, far]) => {
                let middle = at + velocity * (since + TICK) - DVec3::Z * f64::from(size);
                let yaw = right.to_radians() + std::f32::consts::PI;
                let mut camera = Camera { eye: middle, yaw, pitch: -up.to_radians(), roll: 0.0, view: Camera::VIEW };
                camera.eye -= (camera.ahead() * far * size).as_dvec3();
                camera.eye.y = camera.eye.y.max(ground(camera.eye) + 1.0);
                camera
            }
        };
        dragons.extend(game.family(TICK as f32, camera.eye));
        let animals = game.animals(TICK as f32, &shown, &dragons, camera.eye);
        renderer.rings(&game.rings);
        if !calm {
            renderer.dust(&game.dust);
            renderer.trails(&game.trails);
        }
        renderer.draw(&Frame {
            camera,
            hour: shown.hour,
            time: shown.time,
            weather: &game.weather,
            dragons: &dragons,
            animals: &animals,
            fish: &[],
            fires: &[],
            burns: Some(&game.burns),
            signs: &[],
            text: &[],
        });
        renderer.wait();
        let times = renderer.last_times();
        costs.push(times.iter().find(|(name, _)| *name == "water").map_or(0.0, |time| time.1));
        if every {
            picture::write(&folder.join(format!("{}/{:03}.png", sheet.name, tick - begins + 1)), across, down, 4, &renderer.picture().1)?;
        }
        if since + 1e-6 >= AT[next] * pace / f64::from((size_of(ADULT) / 9.81).sqrt()) {
            let pixels = renderer.picture().1;
            let (x, y) = (next % ACROSS * across, next / ACROSS * down);
            for (row, line) in pixels.chunks(across * 4).enumerate() {
                sheets[((y + row) * across * ACROSS + x) * 4..][..line.len()].copy_from_slice(line);
            }
            next += 1;
            if next == AT.len() {
                break;
            }
        }
    }
    let path = folder.join(sheet.name).with_extension("png");
    picture::write(&path, across * ACROSS, down * AT.len().div_ceil(ACROSS), 4, &sheets)?;
    // The first ones are not measured yet.
    costs.drain(..8.min(costs.len()));
    costs.sort_by(f32::total_cmp);
    let share = |share: f32| costs[((costs.len() - 1) as f32 * share) as usize];
    println!("{}: water and air took {:.2} ms, and at most {:.2} ms", path.display(), share(0.5), share(1.0));
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut words = std::env::args().skip(1);
    let folder = PathBuf::from(words.next().ok_or("Where should the pictures go?")?);
    let words: Vec<String> = words.collect();
    let has = |name: &str| words.iter().any(|word| word == name);
    let quality = if has("low_quality") { Quality::Low } else { Quality::High };
    let mass = if has("young") { HATCHLING } else { ADULT };
    let size = if has("full") { FULL } else { SIZE };
    let look = Look { size, quality, every: has("every"), calm: has("calm"), mass };
    let names: Vec<_> = words.iter().filter(|word| !["every", "low_quality", "young", "full", "calm"].contains(&word.as_str())).collect();
    if let Some(name) = names.iter().find(|name| SHEETS.iter().all(|sheet| sheet.name != name.as_str())) {
        return Err(format!("no sheet is called {name}").into());
    }
    for sheet in SHEETS.iter().filter(|sheet| names.is_empty() || names.iter().any(|name| *name == sheet.name)) {
        film(sheet, &folder, &look)?;
    }
    Ok(())
}
