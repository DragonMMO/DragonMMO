//! Sheets of pictures of a ball of fire: how a dragon throws it, how it flies, and how it bursts. This runs the game as
//! it is, only without its window.
//!
//!     cargo run --release -p client --example fireball -- <folder> [name]...
//!
//! Without names, it makes all sheets. `low` draws them on Low instead of High, and `half` throws balls that are only half
//! full. `every` writes each picture on its own as well, to look for flicker. It also says how many milliseconds the card
//! took for the fire in each picture.

#[allow(unused)]
#[path = "../src/badges.rs"]
mod badges;
#[allow(unused)]
#[path = "../src/eye.rs"]
mod eye;
#[allow(unused)]
#[path = "../src/game.rs"]
mod game;
#[allow(unused)]
#[path = "../src/hints.rs"]
mod hints;
#[allow(unused)]
#[path = "../src/link.rs"]
mod link;
#[allow(unused)]
#[path = "../src/marks.rs"]
mod marks;
#[path = "../../tools/src/picture.rs"]
mod picture;
#[allow(unused)]
#[path = "../src/sound/mod.rs"]
mod sound;
#[allow(unused)]
#[path = "../src/symbols.rs"]
mod symbols;
#[allow(unused)]
#[path = "../src/throw.rs"]
mod throw;
#[allow(unused)]
#[path = "../src/tuning.rs"]
mod tuning;

use std::error::Error;
use std::path::{Path, PathBuf};

use dragon_core::{PlayerId, TICK};
use glam::{DQuat, DVec3, Vec3};
use protocol::{Command, Order, Snapshot, Steer};
use render::{Camera, Frame, Quality, Renderer};

use eye::{Eye, Followed};
use game::Game;
use throw::{Aim, Sees};

const SIZE: [usize; 2] = [800, 500];
const ACROSS: usize = 3;
const OTHER: PlayerId = PlayerId(2);
/// Seconds that it flies until it throws.
const BEFORE: f64 = 2.5;

/// From where one sees it.
enum View {
    /// As in the game.
    Player,
    /// Beside the head: degrees to the right of straight ahead, degrees up, and metres away.
    Head([f32; 3]),
    /// The same beside the ball, or where it will be.
    Ball([f32; 3]),
    /// The same beside the place that it goes to.
    Goal([f32; 3]),
}

struct Sheet {
    name: &'static str,
    place: &'static str,
    /// Metres above the ground, and metres to the place that it throws at. That one is so high above the ground.
    high: f64,
    far: f64,
    above: f64,
    view: View,
    /// Whether the seconds count from the burst, and not from when the player lets go of the key. They pressed it up to a second
    /// and a half before that.
    burst: bool,
    at: [f64; 9],
    hour: f32,
}

const PLAIN: Sheet =
    Sheet { name: "", place: "meadow", high: 14.0, far: 70.0, above: 0.0, view: View::Player, burst: false, at: [0.0; 9], hour: 10.0 };

const SHEETS: [Sheet; 12] = [
    Sheet { name: "throw", view: View::Head([75.0, 4.0, 13.0]), at: [0.02, 0.08, 0.12, 0.16, 0.19, 0.22, 0.27, 0.32, 0.4], ..PLAIN },
    Sheet { name: "jaws", view: View::Head([35.0, 2.0, 4.5]), at: [-1.45, -1.35, -1.2, -1.0, -0.75, -0.5, -0.25, 0.0, 0.1], ..PLAIN },
    Sheet { name: "charge", view: View::Head([75.0, 4.0, 13.0]), at: [-1.5, -1.4, -1.2, -1.0, -0.8, -0.6, -0.4, -0.2, 0.0], ..PLAIN },
    Sheet { name: "player", high: 22.0, at: [-1.2, -0.4, 0.1, 0.22, 0.5, 0.9, 1.5, 2.2, 3.5], ..PLAIN },
    // Another dragon crosses the way, and the player puts the ring on the circle.
    Sheet { name: "lead", high: 90.0, above: 90.0, at: [-1.45, -1.3, -0.9, -0.4, 0.0, 0.3, 0.7, 1.0, 1.4], ..PLAIN },
    Sheet {
        name: "ball",
        far: 170.0,
        view: View::Ball([80.0, 6.0, 11.0]),
        at: [0.2, 0.24, 0.3, 0.36, 0.45, 0.6, 1.0, 1.02, 1.04],
        ..PLAIN
    },
    Sheet { name: "trail", far: 170.0, view: View::Goal([125.0, 9.0, 70.0]), at: [0.4, 0.6, 0.8, 1.1, 1.4, 1.7, 2.1, 2.6, 3.3], ..PLAIN },
    Sheet {
        name: "blast",
        view: View::Goal([80.0, 8.0, 26.0]),
        burst: true,
        at: [0.0, 0.03, 0.07, 0.12, 0.2, 0.35, 0.6, 1.0, 1.6],
        ..PLAIN
    },
    Sheet { name: "smoke", view: View::Goal([80.0, 6.0, 38.0]), burst: true, at: [0.5, 0.8, 1.1, 1.5, 2.0, 2.6, 3.2, 3.8, 4.5], ..PLAIN },
    Sheet {
        name: "night",
        view: View::Goal([110.0, 10.0, 45.0]),
        burst: true,
        at: [-0.25, -0.08, 0.02, 0.06, 0.15, 0.4, 0.8, 1.5, 3.0],
        hour: 23.0,
        ..PLAIN
    },
    Sheet {
        name: "water",
        place: "lake",
        view: View::Goal([80.0, 8.0, 30.0]),
        burst: true,
        at: [0.0, 0.05, 0.1, 0.2, 0.35, 0.6, 1.0, 1.6, 2.5],
        ..PLAIN
    },
    Sheet {
        name: "air",
        far: 90.0,
        above: 30.0,
        high: 60.0,
        view: View::Player,
        at: [0.1, 0.3, 0.7, 1.2, 2.2, 3.4, 4.2, 4.5, 5.2],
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

fn film(sheet: &Sheet, folder: &Path, quality: Quality, every: bool, share: f32) -> Result<(), Box<dyn Error>> {
    let assets = Path::new("assets");
    let mut game = Game::with_luck(assets, 0)?;
    let mut renderer = Renderer::for_pictures(SIZE.map(|x| x as u32), assets, &game.scene, quality.into())?;
    let island = game.scene.island.clone();
    let place = island.place(sheet.place).ok_or("no such place")?;
    let north = DVec3::NEG_Z;
    // Straight north, or to the nearest water that is wide enough.
    let around =
        |many: i32, apart: f64| (0..many).map(move |i| DQuat::from_rotation_y(f64::from(i) * 2.4) * north * (f64::from(i).sqrt() * apart));
    let wet = |at: DVec3| around(40, 8.0).all(|off| island.water(at.x + off.x, at.z + off.z).is_some());
    let start = match sheet.name {
        "water" => around(4000, 25.0).map(|off| place + off).find(|at| wet(*at)).ok_or("no water")? + DVec3::Z * 125.0,
        _ => place + DVec3::Z * 60.0,
    };
    let ground = |at: DVec3| f64::from(island.height(at.x, at.z)).max(island.water(at.x, at.z).unwrap_or(f32::MIN).into());
    let high = |at: DVec3| at.with_y(ground(at) + sheet.high);
    game.send(Command::Move(high(start) + DVec3::Y * 200.0));
    game.send(Command::SetHour(sheet.hour));
    game.pass(TICK);
    let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.0);
    // Into the sky if it throws at something in the air.
    eye.pitch = if sheet.above > 0.0 { 0.12 } else { -0.10 };
    let mut goal = None;
    let mut last: Option<Camera> = None;
    let (mut pressed, mut left, mut burst) = (None, None, None);
    let mut sheets = vec![0u8; SIZE[0] * ACROSS * SIZE[1] * sheet.at.len().div_ceil(ACROSS) * 4];
    let (mut next, mut costs) = (0, Vec::new());
    let (mut ring, mut hand, mut works) = (Aim::default(), [0.0; 2], vec![0.0]);
    for tick in 0.. {
        let time = tick as f64 * TICK;
        let shown: Snapshot = game.pass(0.0);
        let me = game.me(&shown).ok_or("no dragon")?;
        if tick == 60 {
            game.send(Command::Move(high(start)));
        }
        if sheet.name == "lead" {
            let mut other = |command: Command| game.link.send(Order { player: OTHER, command });
            if tick == 58 {
                [Command::Join, Command::SetMass(me.mass)].into_iter().for_each(&mut other);
                let aim = Vec3::new(0.85, 0.0, -0.5);
                other(Command::Steer(Steer { aim, ahead: 1.0, ..Default::default() }));
            } else if tick == 62 {
                other(Command::Move(me.pose.position + DVec3::new(-24.0, 20.0, -82.0)));
            }
        }
        let aim = goal.map_or(north, |goal: DVec3| (goal - me.pose.position).normalize()).as_vec3().with_y(0.0).normalize();
        // A player flies where the picture goes, and looks down before the throw.
        let looks = matches!(sheet.view, View::Player) && (sheet.above == 0.0 || sheet.name == "lead");
        if looks && sheet.name != "lead" && time >= 0.6 + BEFORE {
            eye.pitch = (eye.pitch - 0.8 * TICK as f32).max(-0.36);
        }
        let aim = if looks { eye.aim(0.0) } else { aim };
        game.steer(Steer { aim, walk: Vec3::ZERO, ahead: 0.6, up: 0.0, burst: false });
        if time >= 1.0 + BEFORE && goal.is_none() {
            let at = me.pose.position + north * sheet.far;
            goal = Some(at.with_y(ground(at) + sheet.above));
        }
        if time >= 1.0 + BEFORE + 0.1 {
            pressed.get_or_insert(tick);
            if left.is_none() && me.fight.hurls.length() > share - 1e-3 {
                left = Some(tick);
            }
            // A player throws it to where the ring is.
            let goal = if matches!(sheet.view, View::Player) { ring.place() } else { goal };
            game.hurl(goal.filter(|_| left.is_none()));
        }
        if burst.is_none() && !shown.balls.is_empty() {
            burst = Some(None);
        }
        if burst == Some(None) && shown.balls.is_empty() {
            burst = Some(Some(tick));
        }
        let before = shown.balls.first().cloned();
        let shown = game.pass(TICK);
        let mut dragons = game.dragons(TICK as f32, &shown);
        let me = game.me(&shown).ok_or("no dragon")?;
        let followed = Followed::new(Some(me));
        game.felt.drain(..).for_each(|felt| eye.hit(felt.way, felt.hard));
        let seen = eye.look(&followed, &island, TICK);
        let fires = game.fires(&shown, &dragons);
        game.throws(&shown, &dragons);
        game.blaze(&shown, &dragons);
        let head = me.pose.position + (me.pose.ahead() * 7.5 + Vec3::Y * 1.0).as_dvec3();
        let ahead = me.pose.ahead().with_y(0.0).normalize();
        let goal_way = goal.map_or(ahead, |goal| (goal - me.pose.position).as_vec3().with_y(0.0).normalize());
        let mut camera = match sheet.view {
            View::Player => seen,
            View::Head(look) => beside(head, ahead, look),
            View::Ball(look) => match shown.balls.first().or(before.as_ref()) {
                Some(ball) => beside(ball.at, ball.velocity.normalize(), look),
                None => last.unwrap_or_else(|| beside(head, ahead, look)),
            },
            View::Goal(look) => last.filter(|_| pressed.is_some()).unwrap_or_else(|| beside(goal.unwrap_or(head), goal_way, look)),
        };
        camera.eye.y = camera.eye.y.max(ground(camera.eye) + 1.2);
        last = Some(camera);
        if matches!(sheet.view, View::Player) {
            let sees = Sees { camera: &camera, over: eye.over(), me, shown: &shown, throws: game.throwing() };
            let begun = std::time::Instant::now();
            ring.follow((pressed.is_some() && left.is_none()).then_some(sees), TICK as f32);
            works.push(begun.elapsed().as_secs_f32() * 1000.0);
        }
        let signs = ring.draw(&camera, SIZE.map(|side| side as f32));
        // The hand on the mouse brings the ring to the circle.
        if let Some(circle) = signs.iter().find(|sign| sheet.name == "lead" && sign.path == symbols::LEAD) {
            let [x, y] = std::array::from_fn(|i| circle.at[i] + 0.5 * circle.size - 0.5 * SIZE[i] as f32);
            let radians = camera.view / SIZE[1] as f32;
            let off = [x * radians, -(y * radians + eye.over())];
            // It soon moves as fast as the circle does.
            hand = std::array::from_fn(|i| hand[i] + 0.05 * off[i]);
            eye.yaw += hand[0] + 0.4 * off[0];
            eye.pitch += hand[1] + 0.4 * off[1];
        }
        let Some(begun) = pressed else { continue };
        dragons.extend(game.family(TICK as f32, camera.eye));
        let animals = game.animals(TICK as f32, &shown, &dragons, camera.eye);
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
            animals: &animals,
            fish: &[],
            fires: &fires,
            burns: Some(&game.burns),
            signs: &signs,
            text: &[],
        });
        renderer.wait();
        let flames = renderer.last_times().iter().find(|(name, _)| *name == "flames").map_or(0.0, |time| time.1);
        costs.push(flames);
        // Until then nobody knows when that will be. An adult needs so long to charge it, and for the way.
        let lets_go = left.unwrap_or(begun + (1.5 * f64::from(share) / TICK) as i32 + 1);
        let from = if sheet.burst { burst.flatten() } else { Some(lets_go) };
        let guess = lets_go + ((0.2 + sheet.far / 78.0) / TICK) as i32;
        let since = f64::from(tick - from.unwrap_or(guess)) * TICK;
        if every && from.is_some() {
            picture::write(&folder.join(format!("{}/{tick:04}.png", sheet.name)), SIZE[0], SIZE[1], 4, &renderer.picture().1)?;
        }
        if since + 1e-6 >= sheet.at[next] && (from.is_some() || sheet.at[next] < 0.0) {
            let pixels = renderer.picture().1;
            let (x, y) = (next % ACROSS * SIZE[0], next / ACROSS * SIZE[1]);
            for (row, line) in pixels.chunks(SIZE[0] * 4).enumerate() {
                sheets[((y + row) * SIZE[0] * ACROSS + x) * 4..][..line.len()].copy_from_slice(line);
            }
            next += 1;
            if next == sheet.at.len() {
                break;
            }
        }
        if tick > 60 * 14 {
            return Err(format!("{}: it never came to second {}", sheet.name, sheet.at[next]).into());
        }
    }
    let path = folder.join(sheet.name).with_extension("png");
    picture::write(&path, SIZE[0] * ACROSS, SIZE[1] * sheet.at.len().div_ceil(ACROSS), 4, &sheets)?;
    let most = costs.iter().copied().fold(0.0, f32::max);
    println!("{}: {:.2} ms at most and {:.2} ms as a mean for fire", path.display(), most, costs.iter().sum::<f32>() / costs.len() as f32);
    works.sort_by(f32::total_cmp);
    println!("The ring took {:.2} ms at most, and {:.2} ms in the slowest twentieth", works[works.len() - 1], works[works.len() * 19 / 20]);
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut words = std::env::args().skip(1);
    let folder = PathBuf::from(words.next().ok_or("Where should the pictures go?")?);
    let words: Vec<String> = words.collect();
    let every = words.iter().any(|word| word == "every");
    let quality = if words.iter().any(|word| word == "low") { Quality::Low } else { Quality::High };
    let share = if words.iter().any(|word| word == "half") { 0.5 } else { 1.0 };
    let names: Vec<_> = words.iter().filter(|word| !["every", "low", "half"].contains(&word.as_str())).collect();
    if let Some(name) = names.iter().find(|name| SHEETS.iter().all(|sheet| sheet.name != name.as_str())) {
        return Err(format!("no sheet is called {name}").into());
    }
    for sheet in SHEETS.iter().filter(|sheet| names.is_empty() || names.iter().any(|name| *name == sheet.name)) {
        film(sheet, &folder, quality, every, share)?;
    }
    Ok(())
}
