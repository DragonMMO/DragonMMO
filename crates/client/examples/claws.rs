//! Sheets of pictures of a dragon that swipes with its claws, alone or at another one. This runs the game as it is, only
//! without its window. For a rake from the back of another dragon see `grapple`.
//!
//!     cargo run --release -p client --example claws -- <folder> [name]...
//!
//! Without names, it makes all sheets. `low` draws them on Low instead of High, `every` writes each picture on its own as
//! well.

#[allow(unused)]
#[path = "../src/abilities.rs"]
mod abilities;
#[allow(unused)]
#[path = "../src/badges.rs"]
mod badges;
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
#[allow(unused)]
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

use dragon_core::{PlayerId, TICK};
use glam::{DVec3, Vec3};
use protocol::{Command, Order, Steer};
use render::{Camera, Frame, Quality, Renderer};

use eye::{Eye, Followed};
use game::Game;

const SIZE: [usize; 2] = [720, 540];
const ACROSS: usize = 4;
const OTHER: PlayerId = PlayerId(2);

struct Sheet {
    name: &'static str,
    /// Degrees to the right of straight ahead, degrees up, and sizes away. None is as in the game.
    view: Option<[f32; 3]>,
    /// Metres above the ground, or none on it.
    high: Option<f64>,
    /// How heavy they are, compared with an adult. Without a second one it is alone.
    masses: [f32; 2],
    /// Where the other one is, in sizes of the first one: to the right, up and ahead, and where it looks, in degrees to the
    /// left of the first one.
    other: [f64; 3],
    looks: f32,
    /// How fast it goes, from 0 to 1.
    goes: f32,
    /// Seconds from one picture to the next.
    each: f64,
    /// Seconds since the key was pressed at the first picture.
    from: f64,
}

const PLAIN: Sheet = Sheet {
    name: "",
    view: Some([35.0, 8.0, 7.5]),
    high: None,
    masses: [1.0, 0.0],
    other: [0.0; 3],
    looks: 180.0,
    goes: 0.0,
    each: 0.07,
    from: 0.0,
};
const FACES: [f64; 3] = [0.0, 0.0, 7.6];

const SHEETS: [Sheet; 15] = [
    Sheet { name: "front", ..PLAIN },
    Sheet { name: "side", view: Some([90.0, 6.0, 8.0]), ..PLAIN },
    Sheet { name: "behind", view: Some([215.0, 14.0, 8.0]), ..PLAIN },
    Sheet { name: "player", view: None, ..PLAIN },
    Sheet { name: "twice", each: 0.18, ..PLAIN },
    Sheet { name: "young", masses: [0.127, 0.0], each: 0.05, ..PLAIN },
    Sheet { name: "walk", goes: 0.5, ..PLAIN },
    Sheet { name: "air", high: Some(90.0), goes: 1.0, view: Some([35.0, -6.0, 8.5]), ..PLAIN },
    Sheet { name: "air-side", high: Some(90.0), goes: 1.0, view: Some([90.0, 2.0, 9.5]), ..PLAIN },
    Sheet { name: "air-player", high: Some(90.0), goes: 1.0, view: None, ..PLAIN },
    Sheet { name: "hit", masses: [1.0, 1.0], other: FACES, view: Some([75.0, 8.0, 11.0]), ..PLAIN },
    Sheet { name: "hit-close", masses: [1.0, 1.0], other: FACES, view: Some([150.0, 16.0, 7.5]), ..PLAIN },
    Sheet { name: "marks", masses: [1.0, 1.0], other: FACES, view: Some([-100.0, 12.0, 5.0]), each: 0.5, from: 0.6, ..PLAIN },
    Sheet { name: "marks-near", masses: [1.0, 1.0], other: FACES, view: Some([-100.0, 12.0, 2.3]), each: 0.5, from: 0.6, ..PLAIN },
    Sheet { name: "hit-player", masses: [1.0, 1.0], other: FACES, view: None, ..PLAIN },
];

fn beside(at: DVec3, way: Vec3, [right, up, far]: [f32; 3]) -> Camera {
    let yaw = way.x.atan2(-way.z) + right.to_radians() + std::f32::consts::PI;
    let mut camera = Camera { eye: at, yaw, pitch: -up.to_radians(), roll: 0.0, view: Camera::VIEW };
    camera.eye -= (camera.ahead() * far).as_dvec3();
    camera
}

fn film(sheet: &Sheet, folder: &Path, quality: Quality, every: bool) -> Result<(), Box<dyn Error>> {
    let assets = Path::new("assets");
    let mut game = Game::with_luck(assets, 0)?;
    let mut renderer = Renderer::for_pictures(SIZE.map(|x| x as u32), assets, &game.scene, quality.into())?;
    let island = game.scene.island.clone();
    let ground = |at: DVec3| f64::from(island.height(at.x, at.z)).max(island.water(at.x, at.z).unwrap_or(f32::MIN).into());
    let adult = flight::anatomy::ADULT;
    let size = f64::from(flight::anatomy::size_of(sheet.masses[0] * adult));
    let start = island.place("meadow").ok_or("no such place")? + DVec3::Z * 20.0;
    let two = sheet.masses[1] > 0.0;
    let ahead = Vec3::NEG_Z;
    let looks = glam::Quat::from_rotation_y(sheet.looks.to_radians()) * ahead;
    game.send(Command::SetMass(sheet.masses[0] * adult));
    game.send(Command::SetHour(10.0));
    if two {
        game.link.send(Order { player: OTHER, command: Command::Join });
        game.link.send(Order { player: OTHER, command: Command::SetMass(sheet.masses[1] * adult) });
    }
    game.pass(TICK);
    let other = |game: &mut Game, command: Command| game.link.send(Order { player: OTHER, command });
    let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.0);
    eye.pitch = -0.14;
    let begins = 3.0;
    let count = 12;
    let mut sheets = vec![0u8; SIZE[0] * ACROSS * SIZE[1] * usize::div_ceil(count, ACROSS) * 4];
    let mut next = 0;
    let mut worst = 0.0f32;
    let mut last: Option<[Vec3; 2]> = None;
    for tick in 0.. {
        let time = f64::from(tick) * TICK - begins;
        let walks = if time < -1.2 && sheet.high.is_none() { 0.35 } else { 0.0 };
        if tick == 3 || tick == 100 {
            let to = |off: DVec3, stand: f64| {
                let at = start + off;
                at.with_y(ground(at) + sheet.high.map_or(stand, |high| high + off.y))
            };
            game.send(Command::Move(to(DVec3::ZERO, 2.05 * size)));
            if two {
                let theirs = f64::from(flight::anatomy::size_of(sheet.masses[1] * adult));
                other(&mut game, Command::Move(to(DVec3::new(sheet.other[0], sheet.other[1], -sheet.other[2]) * size, 2.05 * theirs)));
            }
        }
        let flies = sheet.high.is_some();
        // On the ground they turn while they walk.
        let goes = if flies { Vec3::ZERO } else { ahead * f32::max(walks, sheet.goes) };
        game.steer(Steer { aim: ahead, walk: goes, ahead: if flies { sheet.goes } else { 0.0 }, ..Default::default() });
        let walk = if flies { Vec3::ZERO } else { looks * walks };
        other(&mut game, Command::Steer(Steer { aim: looks, walk, ahead: if flies { sheet.goes } else { 0.0 }, ..Default::default() }));
        let presses = time >= -1e-6 && (["twice", "marks", "marks-near"].contains(&sheet.name) || time < 0.1);
        game.send(Command::Swipe(presses));
        let shown = game.pass(TICK);
        let mut dragons = game.dragons(TICK as f32, &shown);
        let Some(me) = game.me(&shown) else { continue };
        // How fast the paws move, as the body sees it.
        let paws = [0, 1].map(|leg| me.pose.turn.inverse() * me.pose.feet[leg].at);
        if let Some(last) = last.replace(paws).filter(|_| time > 0.0) {
            let fast = (0..2).map(|leg| paws[leg].distance(last[leg]) / TICK as f32).fold(0.0, f32::max);
            worst = worst.max(fast);
        }
        let followed = Followed::new(Some(me));
        eye.glance(None, &followed, TICK as f32);
        game.felt.drain(..).for_each(|felt| eye.hit(felt.way, felt.hard));
        let seen = eye.look(&followed, &island, TICK);
        if time < -0.5 {
            continue;
        }
        let middle = me.pose.position + (me.pose.ahead() * (1.6 * size as f32)).as_dvec3() + DVec3::Y * 0.2 * size;
        let middle = if two { me.pose.position.lerp(shown.of(OTHER).ok_or("nobody is there")?.pose.position, 0.5) } else { middle };
        let struck = shown.of(OTHER).and_then(|other| Some(other.pose.position + other.fight.blow?.at.as_dvec3()));
        let middle = struck.filter(|_| sheet.name == "marks-near").unwrap_or(middle);
        let way = me.pose.ahead().with_y(0.0).normalize();
        let mut camera = sheet.view.map_or(seen, |[right, up, far]| beside(middle, way, [right, up, far * size as f32]));
        camera.eye.y = camera.eye.y.max(ground(camera.eye) + 0.5);
        let fires = game.fires(&shown, &dragons);
        game.throws(&shown, &dragons);
        dragons.extend(game.family(TICK as f32, camera.eye));
        let animals = game.animals(TICK as f32, &shown, &dragons, camera.eye);
        renderer.rings(&game.rings);
        renderer.dust(&game.dust);
        renderer.wounds(game.wounds(&shown, &dragons));
        renderer.balls(&game.balls);
        let frame = Frame {
            camera,
            hour: shown.hour,
            time: shown.time,
            weather: &game.weather,
            dragons: &dragons,
            animals: &animals,
            fish: &[],
            fires: &fires,
            burns: Some(&game.burns),
            signs: &[],
            text: &[],
        };
        renderer.draw(&frame);
        renderer.wait();
        if every && time >= -0.05 {
            picture::write(&folder.join(format!("{}/{tick:04}.png", sheet.name)), SIZE[0], SIZE[1], 4, &renderer.picture().1)?;
        }
        if time + 1e-6 >= sheet.from + sheet.each * next as f64 {
            let pixels = renderer.picture().1;
            let (x, y) = (next % ACROSS * SIZE[0], next / ACROSS * SIZE[1]);
            for (row, line) in pixels.chunks(SIZE[0] * 4).enumerate() {
                sheets[((y + row) * SIZE[0] * ACROSS + x) * 4..][..line.len()].copy_from_slice(line);
            }
            next += 1;
            if next == count {
                break;
            }
        }
    }
    let blow = game.pass(0.0).of(OTHER).and_then(|other| other.fight.blow);
    println!("{}: paws go up to {:.1} sizes in a second, {blow:?}", sheet.name, worst / size as f32);
    let path = folder.join(sheet.name).with_extension("png");
    picture::write(&path, SIZE[0] * ACROSS, SIZE[1] * usize::div_ceil(count, ACROSS), 4, &sheets)?;
    println!("{}", path.display());
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut words = std::env::args().skip(1);
    let folder = PathBuf::from(words.next().ok_or("Where should the pictures go?")?);
    let words: Vec<String> = words.collect();
    let has = |what: &str| words.iter().any(|word| word == what);
    let quality = if has("low") { Quality::Low } else { Quality::High };
    let names: Vec<_> = words.iter().filter(|word| !["every", "low"].contains(&word.as_str())).collect();
    if let Some(name) = names.iter().find(|name| SHEETS.iter().all(|sheet| sheet.name != name.as_str())) {
        return Err(format!("no sheet is called {name}").into());
    }
    for sheet in SHEETS.iter().filter(|sheet| names.is_empty() || names.iter().any(|name| *name == sheet.name)) {
        film(sheet, &folder, quality, has("every"))?;
    }
    Ok(())
}
