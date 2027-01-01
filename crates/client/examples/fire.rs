//! Pictures of fire at full size, as a player sees it and from close by. This runs the game as it is, only without its
//! window.
//!
//!     cargo run --release -p client --example fire -- <folder> [name]...
//!
//! Without names, it makes all of them. `low` and `medium` draw them like that instead of on High. `every` writes each
//! picture of the breath on its own as well, which is the only way to see flicker. It also says how many milliseconds the
//! card took for the flames, and for the whole picture.

#[allow(unused)]
#[path = "../src/eye.rs"]
mod eye;
#[allow(unused)]
#[path = "../src/game.rs"]
mod game;
#[allow(unused)]
#[path = "../src/link.rs"]
mod link;
#[path = "../../tools/src/picture.rs"]
mod picture;
#[allow(unused)]
#[path = "../src/sound/mod.rs"]
mod sound;
#[allow(unused)]
#[path = "../src/tuning.rs"]
mod tuning;

use std::error::Error;
use std::path::{Path, PathBuf};

use dragon_core::TICK;
use flight::Anatomy;
use flight::anatomy::{ADULT, HATCHLING, size_of};
use glam::{DVec3, Vec3};
use protocol::{Command, Steer};
use render::{Camera, Frame, Quality, Renderer};
use sim::breath::Mouth;

use eye::{Eye, Followed};
use game::Game;

const SIZE: [u32; 2] = [1920, 1080];
/// Seconds until it breathes.
const BEFORE: f64 = 2.5;
/// The middle of the largest forest, to the east and south.
const FOREST: [f64; 2] = [-2240.0, 2740.0];

enum View {
    /// As in the game.
    Player,
    /// A place so many sizes ahead of the mouth: degrees to the right of straight ahead, degrees up, and sizes away.
    Beside(f32, [f32; 3]),
}

struct Shot {
    name: &'static str,
    mass: f32,
    place: &'static str,
    /// Metres from that place to the east and south, and above the ground. It stands if that is 0.
    off: [f64; 3],
    /// How far down it breathes, as the sine of the angle.
    down: f32,
    /// Seconds that it breathes.
    breathes: f64,
    view: View,
    hour: f32,
    /// Seconds since the breath began.
    at: &'static [f64],
}

const PLAIN: Shot = Shot {
    name: "",
    mass: ADULT,
    place: "meadow",
    off: [0.0, 0.0, 0.0],
    down: 0.05,
    breathes: 3.0,
    view: View::Player,
    hour: 10.0,
    at: &[1.5],
};

const SHOTS: [Shot; 12] = [
    Shot { name: "behind", off: [0.0, 60.0, 45.0], down: 0.12, ..PLAIN },
    Shot { name: "side", view: View::Beside(11.0, [90.0, 5.0, 17.0]), ..PLAIN },
    Shot { name: "close", view: View::Beside(1.6, [75.0, 6.0, 4.0]), ..PLAIN },
    Shot { name: "front", view: View::Beside(8.0, [28.0, 6.0, 14.0]), ..PLAIN },
    Shot { name: "young", mass: HATCHLING, view: View::Beside(6.0, [100.0, 8.0, 12.0]), ..PLAIN },
    Shot { name: "dusk", off: [0.0, 60.0, 45.0], down: 0.12, hour: 20.6, ..PLAIN },
    Shot { name: "night", hour: 23.5, view: View::Beside(7.0, [120.0, 12.0, 20.0]), ..PLAIN },
    Shot { name: "night_behind", off: [0.0, 60.0, 30.0], down: 0.25, hour: 23.5, ..PLAIN },
    Shot {
        name: "meadow",
        off: [0.0, 60.0, 14.0],
        down: 0.35,
        view: View::Beside(16.0, [110.0, 16.0, 16.0]),
        at: &[2.0, 4.0, 7.0],
        ..PLAIN
    },
    Shot { name: "forest", place: "forest", off: [0.0, 0.0, 55.0], down: 0.5, at: &[1.6, 3.0], ..PLAIN },
    Shot {
        name: "trees",
        place: "forest",
        off: [0.0, 0.0, 50.0],
        down: 0.6,
        view: View::Beside(24.0, [60.0, 18.0, 26.0]),
        at: &[2.5, 5.0, 9.0],
        ..PLAIN
    },
    Shot {
        name: "night_trees",
        place: "forest",
        off: [0.0, 0.0, 50.0],
        down: 0.6,
        view: View::Beside(24.0, [60.0, 18.0, 26.0]),
        hour: 23.5,
        at: &[2.5, 5.0],
        ..PLAIN
    },
];

/// A camera that looks at a place from so many degrees to the right of a way, degrees up, and metres away.
fn beside(at: DVec3, way: Vec3, [right, up, far]: [f32; 3]) -> Camera {
    let yaw = way.x.atan2(-way.z) + right.to_radians() + std::f32::consts::PI;
    let mut camera = Camera { eye: at, yaw, pitch: -up.to_radians(), roll: 0.0, view: Camera::VIEW };
    camera.eye -= (camera.ahead() * far).as_dvec3();
    camera
}

fn take(shot: &Shot, folder: &Path, quality: Quality, every: bool) -> Result<(), Box<dyn Error>> {
    let assets = Path::new("assets");
    let mut game = Game::new(assets)?;
    let mut renderer = Renderer::for_pictures(SIZE, assets, &game.scene, quality.into())?;
    let island = game.scene.island.clone();
    let place = match shot.place {
        "forest" => DVec3::new(FOREST[0], 0.0, FOREST[1]),
        name => island.place(name).ok_or("no such place")?,
    };
    let size = size_of(shot.mass);
    let [east, south, high] = shot.off;
    let stands = high == 0.0;
    let start = place + DVec3::new(east, 0.0, south);
    let start = start.with_y(f64::from(island.height(start.x, start.z)) + high.max(0.5));
    game.pass(TICK);
    game.send(Command::SetMass(shot.mass));
    game.send(Command::SetHour(shot.hour));
    let glide = Steer { aim: Vec3::NEG_Z, walk: Vec3::ZERO, ahead: if stands { 0.0 } else { 1.0 }, up: 0.0, burst: false };
    let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.0);
    let (mut next, mut costs) = (0, Vec::new());
    let mut fixed: Option<Camera> = None;
    for tick in 0.. {
        let since = f64::from(tick) * TICK - BEFORE;
        // It glides for a moment, until it is as fast as it stays.
        if tick == 2 || (tick == ((BEFORE - 0.5) / TICK) as i32 && !stands) {
            game.send(Command::Move(start));
        }
        let shown = game.pass(0.0);
        let me = game.me(&shown).ok_or("no dragon")?.clone();
        // Nobody turns on the spot, so one that stands looks where it looked before.
        let ahead = if stands { (me.pose.turn * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::NEG_Z) } else { Vec3::NEG_Z };
        let to = (ahead * (1.0 - shot.down * shot.down).sqrt()).with_y(-shot.down);
        game.steer(if since > -0.4 { Steer { aim: to, ..glide } } else { Steer { aim: ahead, ..glide } });
        game.breathe((0.0..shot.breathes).contains(&since));
        let shown = game.pass(TICK);
        let mut dragons = game.dragons(TICK as f32, &shown);
        let me = game.me(&shown).ok_or("no dragon")?.clone();
        game.felt.drain(..).for_each(|felt| eye.hit(felt.way, felt.hard));
        eye.pitch = to.y.asin() - 0.05;
        eye.yaw = to.x.atan2(-to.z);
        let seen = eye.look(&Followed::new(Some(&me)), &island, TICK);
        let fires = game.fires(&shown, &dragons);
        game.throws(&shown, &dragons);
        game.blaze(&shown, &dragons);
        let mouth = Mouth::new(&me.pose, &Anatomy::new(me.mass), me.velocity).at;
        let mut camera = match shot.view {
            View::Player => seen,
            // Whoever watches what burns stays where the breath began.
            View::Beside(before, off) => {
                let far = off[2] * size;
                let new = beside(mouth + (to * before * size).as_dvec3(), ahead, [off[0], off[1], far]);
                if stands { new } else { *fixed.get_or_insert(new) }
            }
        };
        if since < 0.0 {
            fixed = None;
        }
        camera.eye.y = camera.eye.y.max(island.floor(camera.eye + DVec3::Y * 3.0) + 0.8);
        if since < -0.5 {
            continue;
        }
        dragons.extend(game.family(TICK as f32, camera.eye));
        renderer.rings(&game.rings);
        renderer.dust(&game.dust);
        renderer.balls(&game.balls);
        renderer.blazes(&game.blazes);
        renderer.draw(&Frame {
            camera,
            hour: shown.hour,
            time: shown.time,
            weather: &game.weather,
            dragons: &dragons,
            sheep: &[],
            deer: &[],
            trout: &[],
            fires: &fires,
            burns: Some(&game.burns),
            signs: &[],
            text: &[],
        });
        renderer.wait();
        let times = renderer.last_times();
        let flames = times.iter().find(|(name, _)| *name == "flames").map_or(0.0, |time| time.1);
        costs.push((flames, times.iter().map(|time| time.1).sum::<f32>()));
        if every && since > 0.0 {
            let pixels = renderer.picture().1;
            picture::write(&folder.join(format!("{}/{tick:04}.png", shot.name)), SIZE[0] as usize, SIZE[1] as usize, 4, &pixels)?;
        }
        if since + 1e-6 >= shot.at[next] {
            let number = if shot.at.len() > 1 { format!("_{}", next + 1) } else { String::new() };
            let path = folder.join(format!("{}{number}.png", shot.name));
            picture::write(&path, SIZE[0] as usize, SIZE[1] as usize, 4, &renderer.picture().1)?;
            next += 1;
            if next == shot.at.len() {
                break;
            }
        }
    }
    let sorted = |of: fn(&(f32, f32)) -> f32| {
        let mut all: Vec<f32> = costs.iter().map(of).collect();
        all.sort_by(f32::total_cmp);
        (all[all.len() / 2], all[all.len() * 19 / 20])
    };
    let (flames, all) = (sorted(|cost| cost.0), sorted(|cost| cost.1));
    println!("{:14} flames {:.2} ms, slowest twentieth {:.2}, whole picture {:.2} and {:.2}", shot.name, flames.0, flames.1, all.0, all.1);
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut words = std::env::args().skip(1);
    let folder = PathBuf::from(words.next().ok_or("Where should the pictures go?")?);
    let words: Vec<String> = words.collect();
    let has = |wanted: &str| words.iter().any(|word| word == wanted);
    let quality = match (has("low"), has("medium")) {
        (true, _) => Quality::Low,
        (_, true) => Quality::Medium,
        _ => Quality::High,
    };
    let names: Vec<_> = words.iter().filter(|word| !["every", "low", "medium"].contains(&word.as_str())).collect();
    if let Some(name) = names.iter().find(|name| SHOTS.iter().all(|shot| shot.name != name.as_str())) {
        return Err(format!("no picture is called {name}").into());
    }
    for shot in SHOTS.iter().filter(|shot| names.is_empty() || names.iter().any(|name| *name == shot.name)) {
        take(shot, &folder, quality, has("every"))?;
    }
    Ok(())
}
