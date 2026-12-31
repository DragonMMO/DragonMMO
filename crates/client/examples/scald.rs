//! Sheets of pictures of a dragon whose breath hits another one. This runs the game as it is, only without its window.
//!
//!     cargo run --release -p client --example scald -- <folder> [name]...
//!
//! Without names, it makes all sheets. `low` draws them on Low instead of High. `every` writes each picture on its own as
//! well, and says where the flames flicker. It also says how many milliseconds the card took for the fire in each picture.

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

use dragon_core::{PlayerId, TICK};
use flight::Anatomy;
use flight::anatomy::{ADULT, HATCHLING, size_of};
use glam::{DVec3, Vec3};
use protocol::{Command, Order, Snapshot, Steer};
use render::{Camera, Frame, Quality, Renderer};
use sim::breath::Mouth;

use eye::{Eye, Followed};
use game::Game;

const SIZE: [usize; 2] = [800, 500];
const ACROSS: usize = 3;
/// Seconds until it breathes, and until it stops.
const BEFORE: f64 = 3.0;
const BREATHES: f64 = 2.6;
const OTHER: PlayerId = PlayerId(2);

/// From where one sees it.
enum View {
    /// As in the game, with the one that breathes or with the one that burns.
    Player(bool),
    /// Beside the one that burns: degrees to the right of straight ahead, degrees up, and sizes away.
    Beside([f32; 3]),
}

struct Sheet {
    name: &'static str,
    mass: [f32; 2],
    /// Where the other one is, in sizes of the first one: to the right, up and ahead. On the ground both stand.
    off: [f32; 3],
    stands: bool,
    view: View,
    /// Seconds since the breath began.
    at: [f64; 9],
    hour: f32,
}

const PLAIN: Sheet = Sheet {
    name: "",
    mass: [ADULT; 2],
    off: [0.0, -1.0, 13.0],
    stands: false,
    view: View::Player(false),
    at: [0.15, 0.3, 0.45, 0.7, 1.0, 1.5, 2.2, 3.0, 4.5],
    hour: 10.0,
};

/// Pictures right after each other.
const FRAMES: [f64; 9] = [1.40, 1.417, 1.434, 1.45, 1.467, 1.484, 1.50, 1.517, 1.534];

const SHEETS: [Sheet; 12] = [
    Sheet { name: "frames", off: [2.8, -1.0, 13.0], view: View::Beside([145.0, 12.0, 11.0]), at: FRAMES, ..PLAIN },
    Sheet { name: "chase", ..PLAIN },
    Sheet { name: "far", off: [5.0, 4.0, 22.0], ..PLAIN },
    Sheet { name: "below", off: [2.0, -4.0, 11.0], ..PLAIN },
    Sheet { name: "beside", view: View::Beside([80.0, 8.0, 11.0]), ..PLAIN },
    Sheet { name: "above", off: [0.0, -7.0, 8.0], view: View::Beside([100.0, 20.0, 12.0]), ..PLAIN },
    Sheet { name: "wing", off: [2.8, -1.0, 13.0], view: View::Beside([145.0, 12.0, 11.0]), ..PLAIN },
    Sheet { name: "burns", view: View::Beside([60.0, 10.0, 9.0]), at: [2.0, 2.6, 2.62, 2.64, 3.0, 4.0, 5.0, 6.5, 8.0], ..PLAIN },
    Sheet { name: "victim", view: View::Player(true), ..PLAIN },
    Sheet { name: "night", view: View::Beside([115.0, 8.0, 14.0]), hour: 23.0, ..PLAIN },
    Sheet { name: "ground", off: [0.0, 0.0, 9.0], stands: true, view: View::Beside([75.0, 8.0, 12.0]), ..PLAIN },
    Sheet { name: "young", mass: [HATCHLING; 2], view: View::Beside([95.0, 8.0, 10.0]), ..PLAIN },
];

/// A camera that looks at a place from so many degrees to the right of a way, degrees up, and metres away.
fn beside(at: DVec3, way: Vec3, [right, up, far]: [f32; 3]) -> Camera {
    let yaw = way.x.atan2(-way.z) + right.to_radians() + std::f32::consts::PI;
    let mut camera = Camera { eye: at, yaw, pitch: -up.to_radians(), roll: 0.0, view: Camera::VIEW };
    camera.eye -= (camera.ahead() * far).as_dvec3();
    camera
}

/// How many pixels show flames.
fn glow(pixels: &[u8]) -> f32 {
    let part = |x: f32, from: f32, to: f32| ((x - from) / (to - from)).clamp(0.0, 1.0);
    let one = |pixel: &[u8]| part(f32::from(pixel[0]) - f32::from(pixel[2]), 110.0, 170.0) * part(f32::from(pixel[0]), 170.0, 220.0);
    pixels.chunks(4).map(one).sum()
}

fn film(sheet: &Sheet, folder: &Path, quality: Quality, every: bool) -> Result<(), Box<dyn Error>> {
    let assets = Path::new("assets");
    let mut game = Game::new(assets)?;
    let mut renderer = Renderer::for_pictures(SIZE.map(|x| x as u32), assets, &game.scene, quality.into())?;
    let island = game.scene.island.clone();
    let place = island.place("meadow").ok_or("no such place")?;
    let size = size_of(sheet.mass[0]);
    let high = if sheet.stands { 0.5 } else { 60.0 };
    let start = place.with_y(island.floor(place + DVec3::Y * 3.0) + high) + if sheet.stands { DVec3::ZERO } else { DVec3::Z * 60.0 };
    let [right, up, ahead] = sheet.off.map(|x| f64::from(x * size));
    let there = start + DVec3::new(right, up, -ahead);
    let there = if sheet.stands { there.with_y(island.floor(there + DVec3::Y * 3.0) + 0.5) } else { there };
    let other = |game: &mut Game, command| game.link.send(Order { player: OTHER, command });
    other(&mut game, Command::Join);
    game.pass(TICK);
    game.send(Command::SetMass(sheet.mass[0]));
    other(&mut game, Command::SetMass(sheet.mass[1]));
    game.send(Command::SetHour(sheet.hour));
    let glide = Steer { aim: Vec3::NEG_Z, walk: Vec3::ZERO, ahead: if sheet.stands { 0.0 } else { 1.0 }, up: 0.0, burst: false };
    let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.0);
    let mut sheets = vec![0u8; SIZE[0] * ACROSS * SIZE[1] * sheet.at.len().div_ceil(ACROSS) * 4];
    let (mut next, mut costs, mut glows) = (0, Vec::new(), Vec::new());
    for tick in 0.. {
        let since = f64::from(tick) * TICK - BEFORE;
        // They glide next to each other for a moment, until both are as fast as they stay.
        if tick == 2 || (tick == ((BEFORE - 0.5) / TICK) as i32 && !sheet.stands) {
            game.send(Command::Move(start));
            other(&mut game, Command::Move(there));
        }
        let shown: Snapshot = game.pass(0.0);
        let find = |shown: &Snapshot, player| shown.dragons.iter().find(|dragon| dragon.player == Some(player)).cloned();
        let (me, foe) = (game.me(&shown).ok_or("no dragon")?.clone(), find(&shown, OTHER).ok_or("no other dragon")?);
        let mouth = Mouth::new(&me.pose, &Anatomy::new(me.mass), me.velocity).at;
        // Fire falls a little on the way.
        if sheet.stands && tick == 60 {
            // Nobody turns on the spot, so the other one comes to where it looks.
            let ahead = (me.pose.turn * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::NEG_Z);
            let there = me.pose.position + (ahead * sheet.off[2] * size).as_dvec3();
            other(&mut game, Command::Move(there.with_y(island.floor(there + DVec3::Y * 3.0) + 0.5)));
        }
        let to = (foe.pose.position - mouth).as_vec3();
        let to = (to + Vec3::Y * 0.02 * to.length()).normalize_or(Vec3::NEG_Z);
        game.steer(if since > -0.4 { Steer { aim: to, ..glide } } else { glide });
        other(&mut game, Command::Steer(glide));
        game.breathe((0.0..BREATHES).contains(&since));
        let shown = game.pass(TICK);
        let mut dragons = game.dragons(TICK as f32, &shown);
        let (me, foe) = (game.me(&shown).ok_or("no dragon")?.clone(), find(&shown, OTHER).ok_or("no other dragon")?);
        let followed = Followed::new(Some(if matches!(sheet.view, View::Player(true)) { &foe } else { &me }));
        game.felt.drain(..).for_each(|felt| eye.hit(felt.way, felt.hard));
        // A player looks where the fire goes.
        eye.pitch = to.y.asin().clamp(-1.0, 0.3) - 0.1;
        eye.yaw = to.x.atan2(-to.z);
        eye.watch(matches!(sheet.view, View::Player(false)).then_some(foe.pose.position), 1.0);
        let seen = eye.look(&followed, &island, TICK);
        let fires = game.fires(&shown, &dragons);
        game.throws(&shown, &dragons);
        game.blaze(&shown, &dragons);
        let mut camera = match sheet.view {
            View::Player(_) => seen,
            View::Beside([right, up, far]) => beside(foe.pose.position, Vec3::NEG_Z, [right, up, far * size]),
        };
        let ground = island.floor(camera.eye + DVec3::Y * 3.0);
        camera.eye.y = camera.eye.y.max(ground + 0.8);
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
        let flames = renderer.last_times().iter().find(|(name, _)| *name == "flames").map_or(0.0, |time| time.1);
        costs.push(flames);
        if every && since > 0.0 {
            let pixels = renderer.picture().1;
            glows.push((tick, glow(&pixels)));
            picture::write(&folder.join(format!("{}/{tick:04}.png", sheet.name)), SIZE[0], SIZE[1], 4, &pixels)?;
        }
        if since + 1e-6 >= sheet.at[next] {
            let pixels = renderer.picture().1;
            let (x, y) = (next % ACROSS * SIZE[0], next / ACROSS * SIZE[1]);
            for (row, line) in pixels.chunks(SIZE[0] * 4).enumerate() {
                sheets[((y + row) * SIZE[0] * ACROSS + x) * 4..][..line.len()].copy_from_slice(line);
            }
            next += 1;
            if next == sheet.at.len() {
                println!("{}: {:.0} % of its health is left", sheet.name, foe.fight.life * 100.0);
                break;
            }
        }
    }
    // How far each picture is off the middle of those next to it.
    let mut jumps: Vec<(f32, i32)> = (glows.windows(3))
        .map(|near| {
            let middle = (near[0].1 + near[2].1) / 2.0;
            ((near[1].1 - middle).abs() / middle.max(3000.0), near[1].0)
        })
        .collect();
    jumps.sort_by(|a, b| b.0.total_cmp(&a.0));
    if !jumps.is_empty() {
        let mean = jumps.iter().map(|jump| jump.0).sum::<f32>() / jumps.len() as f32;
        println!("{}: flames jump by {:.1} % as a mean, and the most in {:.3?}", sheet.name, mean * 100.0, &jumps[..6]);
    }
    let path = folder.join(sheet.name).with_extension("png");
    picture::write(&path, SIZE[0] * ACROSS, SIZE[1] * sheet.at.len().div_ceil(ACROSS), 4, &sheets)?;
    let most = costs.iter().copied().fold(0.0, f32::max);
    println!("{}: {:.2} ms at most and {:.2} ms as a mean for fire", path.display(), most, costs.iter().sum::<f32>() / costs.len() as f32);
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut words = std::env::args().skip(1);
    let folder = PathBuf::from(words.next().ok_or("Where should the pictures go?")?);
    let words: Vec<String> = words.collect();
    let every = words.iter().any(|word| word == "every");
    let quality = if words.iter().any(|word| word == "low") { Quality::Low } else { Quality::High };
    let names: Vec<_> = words.iter().filter(|word| !["every", "low"].contains(&word.as_str())).collect();
    if let Some(name) = names.iter().find(|name| SHEETS.iter().all(|sheet| sheet.name != name.as_str())) {
        return Err(format!("no sheet is called {name}").into());
    }
    for sheet in SHEETS.iter().filter(|sheet| names.is_empty() || names.iter().any(|name| *name == sheet.name)) {
        film(sheet, &folder, quality, every)?;
    }
    Ok(())
}
