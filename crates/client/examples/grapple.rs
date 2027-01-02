//! Sheets of pictures of two dragons that hold each other, in the air and on the ground. This runs the game as it is, only
//! without its window, and with a second player.
//!
//!     cargo run --release -p client --example grapple -- <folder> [name]...
//!
//! Without names, it makes all sheets. `low` draws them on Low instead of High, `every` writes each picture on its own as
//! well, and `numbers` only says how the two move, and draws nothing.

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

use dragon_core::{PlayerId, TICK};
use glam::{DVec3, Vec3};
use protocol::{Command, Dragon, Order, Snapshot, Steer};
use render::{Camera, Frame, Quality, Renderer};

use duel::Duel;
use eye::{Eye, Followed};
use game::Game;
use hotbar::Hotbar;
use keys::Keys;
use tuning::AbilityName;

const SIZE: [usize; 2] = [800, 500];
const ACROSS: usize = 3;
const OTHER: PlayerId = PlayerId(2);

enum View {
    /// As in the game.
    Player,
    /// Beside the two: degrees to the right of straight ahead of the other one, degrees up, and metres away.
    Beside([f32; 3]),
}

struct Sheet {
    name: &'static str,
    view: View,
    /// Metres above the ground, or none on it.
    high: Option<f64>,
    /// Whether the other one comes towards it.
    front: bool,
    /// How heavy they are, compared with an adult.
    masses: [f32; 2],
    /// Seconds since it took hold.
    at: [f64; 9],
    /// When the other one throws itself aside, when it bites from then on, and when it lets go.
    jerks: f64,
    bites: f64,
    leaves: f64,
    /// When it rakes the other one.
    rakes: f64,
}

const LONG: [f64; 9] = [-0.4, -0.05, 0.15, 0.35, 0.6, 1.0, 1.6, 2.3, 3.0];
const PLAIN: Sheet = Sheet {
    name: "",
    view: View::Player,
    high: Some(90.0),
    front: false,
    masses: [1.0; 2],
    at: LONG,
    jerks: 1e9,
    bites: 1e9,
    leaves: 1e9,
    rakes: 1e9,
};

/// A hatchling and an adult, and the other way around.
const YOUNG_FIRST: [f32; 2] = [0.127, 1.0];
const OLD_FIRST: [f32; 2] = [1.0, 0.127];

/// A rake from its beginning on, with claws that come down after about half a second.
const RAKES: [f64; 9] = [1.0, 1.2, 1.35, 1.46, 1.53, 1.60, 1.70, 1.90, 2.3];
const RAKE: Sheet = Sheet { at: RAKES, rakes: 1.0, ..PLAIN };

const SHEETS: [Sheet; 27] = [
    Sheet { name: "rake", view: View::Beside([80.0, 8.0, 22.0]), ..RAKE },
    Sheet { name: "rake-close", view: View::Beside([55.0, 12.0, 14.0]), ..RAKE },
    Sheet { name: "rake-marks", view: View::Beside([140.0, 38.0, 7.5]), at: [1.5, 1.6, 1.7, 1.8, 2.0, 2.3, 2.6, 3.0, 3.5], ..RAKE },
    Sheet { name: "rake-player", ..RAKE },
    Sheet { name: "rake-ground", view: View::Beside([80.0, 7.0, 18.0]), high: None, ..RAKE },
    Sheet { name: "rake-ground-player", high: None, ..RAKE },
    Sheet { name: "rake-small", view: View::Beside([80.0, 8.0, 20.0]), masses: [0.2, 1.0], ..RAKE },
    Sheet { name: "rake-big", view: View::Beside([80.0, 8.0, 27.0]), masses: OLD_FIRST, ..RAKE },
    Sheet { name: "back", view: View::Beside([80.0, 8.0, 27.0]), bites: 0.8, ..PLAIN },
    Sheet { name: "back-close", view: View::Beside([125.0, 22.0, 16.0]), bites: 0.8, ..PLAIN },
    Sheet { name: "back-player", bites: 0.8, ..PLAIN },
    Sheet { name: "front", view: View::Beside([80.0, 4.0, 27.0]), front: true, bites: 1.2, high: Some(140.0), ..PLAIN },
    Sheet { name: "front-player", front: true, bites: 1.2, high: Some(140.0), ..PLAIN },
    Sheet { name: "ground-back", view: View::Beside([80.0, 7.0, 21.0]), high: None, bites: 0.8, ..PLAIN },
    Sheet { name: "ground-player", high: None, bites: 0.8, ..PLAIN },
    Sheet { name: "ground-front", view: View::Beside([80.0, 5.0, 21.0]), high: None, front: true, bites: 1.2, ..PLAIN },
    Sheet { name: "ground-front-player", high: None, front: true, bites: 1.2, ..PLAIN },
    Sheet { name: "small", view: View::Beside([80.0, 8.0, 24.0]), masses: [0.2, 1.0], bites: 0.8, ..PLAIN },
    Sheet { name: "small-player", masses: [0.2, 1.0], bites: 0.8, ..PLAIN },
    Sheet { name: "small-ground", view: View::Beside([80.0, 7.0, 21.0]), masses: YOUNG_FIRST, high: None, bites: 0.8, ..PLAIN },
    Sheet { name: "big", view: View::Beside([80.0, 8.0, 27.0]), masses: OLD_FIRST, bites: 0.8, ..PLAIN },
    Sheet { name: "big-player", masses: OLD_FIRST, bites: 0.8, ..PLAIN },
    Sheet { name: "big-ground", view: View::Beside([80.0, 7.0, 21.0]), masses: OLD_FIRST, high: None, bites: 0.8, ..PLAIN },
    Sheet {
        name: "big-front",
        view: View::Beside([80.0, 4.0, 27.0]),
        masses: OLD_FIRST,
        front: true,
        bites: 1.2,
        high: Some(140.0),
        ..PLAIN
    },
    Sheet {
        name: "big-ground-front",
        view: View::Beside([80.0, 5.0, 21.0]),
        masses: OLD_FIRST,
        high: None,
        front: true,
        bites: 1.2,
        ..PLAIN
    },
    Sheet { name: "small-front-player", masses: YOUNG_FIRST, front: true, bites: 1.2, high: Some(140.0), ..PLAIN },
    Sheet {
        name: "leaves",
        view: View::Beside([80.0, 8.0, 30.0]),
        jerks: 0.5,
        leaves: 1.2,
        at: [0.45, 0.6, 0.8, 1.15, 1.3, 1.5, 1.7, 2.0, 2.5],
        ..PLAIN
    },
];

fn beside(at: DVec3, way: Vec3, [right, up, far]: [f32; 3]) -> Camera {
    let yaw = way.x.atan2(-way.z) + right.to_radians() + std::f32::consts::PI;
    let mut camera = Camera { eye: at, yaw, pitch: -up.to_radians(), roll: 0.0, view: Camera::VIEW };
    camera.eye -= (camera.ahead() * far).as_dvec3();
    camera
}

fn pair(shown: &Snapshot) -> Option<[&Dragon; 2]> {
    Some([shown.of(PlayerId(1))?, shown.of(OTHER)?])
}

fn film(sheet: &Sheet, folder: &Path, quality: Quality, every: bool, draws: bool) -> Result<(), Box<dyn Error>> {
    let assets = Path::new("assets");
    let mut game = Game::with_luck(assets, 0)?;
    let mut renderer =
        if draws { Some(Renderer::for_pictures(SIZE.map(|x| x as u32), assets, &game.scene, quality.into())?) } else { None };
    let island = game.scene.island.clone();
    let start = island.place("meadow").ok_or("no such place")? + DVec3::Z * 20.0;
    let ground = |at: DVec3| f64::from(island.height(at.x, at.z)).max(island.water(at.x, at.z).unwrap_or(f32::MIN).into());
    let adult = flight::anatomy::ADULT;
    let sizes = sheet.masses.map(|mass| f64::from(flight::anatomy::size_of(mass * adult)));
    let other = |game: &mut Game, command: Command| game.link.send(Order { player: OTHER, command });
    let north = DVec3::NEG_Z;
    // Far enough for both to be on their way.
    let far = match (sheet.high, sheet.front) {
        (Some(_), true) => 130.0,
        (Some(_), false) => 14.0,
        (None, true) => 11.0,
        (None, false) => 9.5,
    };
    let before = if sheet.high.is_some() { 1.2 } else { 2.0 };
    game.send(Command::SetMass(sheet.masses[0] * adult));
    other(&mut game, Command::Join);
    other(&mut game, Command::SetMass(sheet.masses[1] * adult));
    game.send(Command::SetHour(10.0));
    game.pass(TICK);
    // `Move` keeps the way that a dragon looks, so the second one turns first if it has to.
    let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.0);
    eye.pitch = -0.14;
    // What the player has on the screen.
    let (mut bar, mut duel) = (Hotbar::new(&game.defs, &game.numbers), Duel::new(game.defs.hint_times));
    let (keys, rules) = (Keys::new(&game.defs), abilities::Rules::of(&game.defs, &game.numbers));
    let screen = SIZE.map(|x| x as f32);
    let mut held: Option<i32> = None;
    let mut sheets = vec![0u8; SIZE[0] * ACROSS * SIZE[1] * sheet.at.len().div_ceil(ACROSS) * 4];
    let (mut next, mut pictures) = (0, Vec::new());
    let mut last: Option<(DVec3, Vec3)> = None;
    let mut worst = (0.0f32, 0.0f32);
    // How deep a head or a body is in the ground, in metres.
    let mut buried = [0.0f32; 2];
    for tick in 0.. {
        let time = f64::from(tick) * TICK;
        let shown = game.pass(0.0);
        let Some([me, foe]) = pair(&shown) else {
            game.pass(TICK);
            continue;
        };
        let since = held.map_or(-1e9, |held| f64::from(tick - held) * TICK);
        let settled = time - 3.0;
        // On the ground they turn while they walk.
        let turns = if sheet.high.is_none() && settled < -0.3 { 0.35 } else { 0.0 };
        let way = if sheet.front { Vec3::Z } else { Vec3::NEG_Z };
        if tick == 5 || tick == 175 {
            let place = |along: f64| {
                let at = start - north * 60.0 * f64::from(u8::from(sheet.high.is_some())) + north * along;
                at.with_y(ground(at) + sheet.high.unwrap_or(2.05 * sizes[0].max(sizes[1])))
            };
            game.send(Command::Move(place(0.0)));
            other(&mut game, Command::Move(place(far)));
        }
        let to = (foe.pose.position - me.pose.position).as_vec3();
        // Whoever hangs on goes along with the other one.
        let steer = match (sheet.high.is_some(), held.is_some()) {
            (_, false) if settled < 0.0 => Steer { aim: Vec3::NEG_Z, walk: Vec3::NEG_Z * turns, ..Default::default() },
            (true, false) if !sheet.front => {
                let aim = (to + foe.pose.ahead() * -1.0 + Vec3::Y * 2.6).normalize();
                Steer { aim, ahead: 1.0, burst: settled > 0.0, ..Default::default() }
            }
            (true, false) => Steer { aim: to.normalize(), ahead: 0.5, ..Default::default() },
            (true, true) => Steer { aim: Vec3::NEG_Z, ahead: 0.6, ..Default::default() },
            (false, false) => Steer { aim: to.normalize(), walk: to.with_y(0.0).normalize() * 0.9, ..Default::default() },
            (false, true) => Steer { aim: Vec3::NEG_Z, ..Default::default() },
        };
        game.steer(steer);
        let theirs = match sheet.high {
            Some(_) if sheet.front && held.is_none() && settled > 0.0 => Steer { aim: -to.normalize(), ahead: 0.5, ..Default::default() },
            Some(_) => Steer { aim: way, ahead: 0.6, ..Default::default() },
            None => {
                let shoves = if held.is_some() && since < 2.0 { 0.25 } else { 0.0 };
                Steer { aim: way, walk: way * (turns + shoves), ..Default::default() }
            }
        };
        other(&mut game, Command::Steer(theirs));
        if settled > before - 1.2 {
            game.hunt(since < sheet.leaves);
        }
        game.bite(held.is_some() && since > sheet.bites);
        game.send(Command::Swipe(held.is_some() && (0.0..0.1).contains(&(since - sheet.rakes))));
        if held.is_some() && (since - sheet.jerks).abs() < 0.5 * TICK {
            other(&mut game, Command::Snap(Vec3::X));
        }
        let old = shown;
        let shown = game.pass(TICK);
        let Some([me, foe]) = pair(&shown) else { continue };
        if held.is_none() && me.fight.clinch.is_some() {
            held = Some(tick);
            println!("{}: {:?} at {time:.2} s", sheet.name, me.fight.clinch.map(|clinch| clinch.side));
        }
        if let (Some(_), Some([a, b])) = (held, pair(&old)) {
            for (now, old) in [(me, a), (foe, b)] {
                let moved = (now.pose.position - old.pose.position).as_vec3() / TICK as f32;
                let anatomy = flight::Anatomy::new(now.mass);
                let places = now.pose.places(&anatomy);
                let who = usize::from(now.id == foe.id);
                for bump in &anatomy.bumps {
                    let at = now.pose.position + places.point(bump.body, bump.at).as_dvec3();
                    buried[who] = buried[who].max((ground(at) - at.y) as f32 + bump.radius);
                }
                worst.0 = worst.0.max((moved - now.velocity).length().min((moved - old.velocity).length()));
                worst.1 = worst.1.max(now.pose.turn.angle_between(old.pose.turn) / TICK as f32);
            }
        }
        if tick % 15 == 0 && held.is_some() && !draws {
            let nose = |dragon: &Dragon| dragon.pose.ahead().y.asin().to_degrees();
            println!(
                "{since:.2} s: {:.1} m apart, {:.0} m/s, falls {:.1}, noses {:.0} and {:.0}, left {:.2}, reserve {:.2}, life {:.2}, {}",
                (me.pose.position - foe.pose.position).length(),
                foe.velocity.length(),
                -foe.velocity.y,
                nose(me),
                nose(foe),
                me.fight.clinch.map_or(0.0, |clinch| clinch.left),
                me.reserve,
                foe.fight.life,
                if me.fight.clinch.is_some() { "holds" } else { "free" }
            );
        }
        let mut dragons = game.dragons(TICK as f32, &shown);
        let followed = Followed::new(Some(me));
        eye.wrestle(Some(me), &shown, TICK as f32);
        eye.glance(None, &followed, TICK as f32);
        game.felt.drain(..).for_each(|felt| eye.hit(felt.way, felt.hard));
        let seen = eye.look(&followed, &island, TICK);
        let since = held.map_or((settled - before).min(-0.02), |held| f64::from(tick - held) * TICK);
        let middle = me.pose.position.midpoint(foe.pose.position);
        let ahead = last.map_or(foe.pose.ahead(), |last| last.1).with_y(0.0).normalize();
        // It keeps the way that it had when the two met.
        last = Some((middle, if held.is_some() { ahead } else { foe.pose.ahead() }));
        if held.is_none() && settled > 12.0 {
            return Err(format!("{}: they never meet, and are {:.1} m apart", sheet.name, to.length()).into());
        }
        if since > sheet.at[sheet.at.len() - 1] + 0.1 {
            break;
        }
        let clinch = me.fight.clinch;
        duel.wrestles(clinch, keys.key_of(AbilityName::Dodge), keys.key_of(AbilityName::Bite));
        duel.follow(Some(me), Some(foe), TICK as f32);
        let states = Some((me, abilities::states(&rules, &keys.slots, me, &shown, None, 1.0)));
        bar.follow(states.as_ref(), TICK as f32);
        let Some(renderer) = &mut renderer else { continue };
        if settled < -0.5 {
            continue;
        }
        // Only the back of the one that was raked.
        let (middle, ahead) = if sheet.name == "rake-marks" { (foe.pose.position, foe.pose.ahead()) } else { (middle, ahead) };
        let mut camera = match sheet.view {
            View::Player => seen,
            View::Beside(look) => beside(middle + (ahead * 2.0).as_dvec3() + DVec3::Y * 1.0, ahead, look),
        };
        camera.eye.y = camera.eye.y.max(ground(camera.eye) + 1.2);
        let fires = game.fires(&shown, &dragons);
        game.throws(&shown, &dragons);
        dragons.extend(game.family(TICK as f32, camera.eye));
        let animals = game.animals(TICK as f32, &shown, &dragons, camera.eye);
        renderer.rings(&game.rings);
        renderer.dust(&game.dust);
        renderer.wounds(game.wounds(&shown, &dragons));
        renderer.balls(&game.balls);
        let (mut signs, mut text, mut tiles) = (Vec::new(), Vec::new(), Vec::new());
        if matches!(sheet.view, View::Player) {
            bar.draw(screen, states.as_ref(), None);
            signs.append(&mut bar.signs);
            tiles.append(&mut bar.tiles);
            text.append(&mut bar.lines);
            text.extend(duel.lines(screen, bar.top));
        }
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
            signs: &signs,
            text: &text,
        };
        renderer.draw_with_tiles(&frame, &tiles);
        renderer.wait();
        if every && held.is_some() && tick % 3 == 0 {
            picture::write(&folder.join(format!("{}/{tick:04}.png", sheet.name)), SIZE[0], SIZE[1], 4, &renderer.picture().1)?;
        }
        // What was before they met is only known when they do.
        if held.is_none() && tick % 3 == 0 {
            pictures.push((tick, renderer.picture().1));
            if pictures.len() > 12 {
                pictures.remove(0);
            }
        }
        while next < sheet.at.len() && held.is_some() && since + 1e-6 >= sheet.at[next] {
            let now;
            let pixels = if sheet.at[next] < 0.0 {
                let aim = held.unwrap_or(tick) + (sheet.at[next] / TICK) as i32;
                &pictures.iter().min_by_key(|(tick, _)| (tick - aim).abs()).ok_or("no pictures before that")?.1
            } else {
                now = renderer.picture().1;
                &now
            };
            let (x, y) = (next % ACROSS * SIZE[0], next / ACROSS * SIZE[1]);
            for (row, line) in pixels.chunks(SIZE[0] * 4).enumerate() {
                sheets[((y + row) * SIZE[0] * ACROSS + x) * 4..][..line.len()].copy_from_slice(line);
            }
            next += 1;
        }
    }
    println!("{}: at most {:.1} m/s beside its own speed, {:.1} rad/s, and {buried:.2?} m in the ground", sheet.name, worst.0, worst.1);
    if draws {
        let path = folder.join(sheet.name).with_extension("png");
        picture::write(&path, SIZE[0] * ACROSS, SIZE[1] * sheet.at.len().div_ceil(ACROSS), 4, &sheets)?;
        println!("{}", path.display());
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut words = std::env::args().skip(1);
    let folder = PathBuf::from(words.next().ok_or("Where should the pictures go?")?);
    let words: Vec<String> = words.collect();
    let has = |what: &str| words.iter().any(|word| word == what);
    let quality = if has("low") { Quality::Low } else { Quality::High };
    let names: Vec<_> = words.iter().filter(|word| !["every", "low", "numbers"].contains(&word.as_str())).collect();
    if let Some(name) = names.iter().find(|name| SHEETS.iter().all(|sheet| sheet.name != name.as_str())) {
        return Err(format!("no sheet is called {name}").into());
    }
    for sheet in SHEETS.iter().filter(|sheet| names.is_empty() || names.iter().any(|name| *name == sheet.name)) {
        if let Err(error) = film(sheet, &folder, quality, has("every"), !has("numbers")) {
            println!("{error}");
        }
    }
    Ok(())
}
