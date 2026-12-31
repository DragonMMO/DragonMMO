//! Writes down what a player would see and hear, without a window, a graphics card or a sound card: where the camera
//! is, the symbols in the world, the hints, the hotbar and every sound. It is for comparing old code with new code on
//! the same PC, like the example `record` in `sim`.
//!
//!     cargo run --release -p client --example look -- <assets> <file>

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
#[path = "../src/hotbar.rs"]
mod hotbar;
#[allow(unused)]
#[path = "../src/keys.rs"]
mod keys;
#[allow(unused)]
#[path = "../src/link.rs"]
mod link;
#[allow(unused)]
#[path = "../src/marks.rs"]
mod marks;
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
use std::fmt::Write;
use std::path::Path;
use std::sync::Arc;

use dragon_core::TICK;
use glam::{DVec3, Vec3};
use protocol::{Command, Mode, Snapshot, Steer};
use winit::keyboard::KeyCode;

use eye::{Eye, Followed};
use game::Game;
use hints::Hints;
use hotbar::Hotbar;
use keys::{Held, Keys};
use marks::Marks;

const SIZE: [f32; 2] = [1600.0, 900.0];
/// Pictures, 60 in a second.
const FRAMES: u32 = 9000;

/// What the hand on the mouse and the keyboard does.
fn hands(game: &mut Game, eye: &mut Eye, held: &mut Held, frame: u32) {
    let mut key = |key, on: bool| held.set(key, on);
    let part = frame % 3000;
    key(KeyCode::KeyW, (60..1500).contains(&part) || part > 2300);
    key(KeyCode::Space, (100..200).contains(&part) || (1500..1560).contains(&part));
    key(KeyCode::ShiftLeft, (400..700).contains(&part));
    key(KeyCode::KeyA, (800..900).contains(&part));
    key(KeyCode::ControlLeft, (1700..2300).contains(&part));
    key(KeyCode::KeyE, part % 1000 > 300 && part % 1000 < 900);
    if part % 300 < 60 {
        eye.turn(f64::from(part % 7) * 3.0, if part % 600 < 300 { 1.5 } else { -1.5 });
    }
    match part {
        950 => eye.look_around(true),
        1100 => eye.look_around(false),
        1200 | 1210 => eye.wheel(2.0),
        1400 => eye.wheel(-3.0),
        2000 => game.breathe(true),
        2250 => game.breathe(false),
        2400 => game.call(),
        2500 => eye.free = Some(eye::Followed::new(None).at + DVec3::Y * 200.0),
        2600 => eye.free = None,
        _ => {}
    }
}

/// Flies over the nearest sheep until it has one, carries it for some seconds, and then eats it or drops it.
fn hunts(game: &mut Game, shown: &Snapshot, eye: &mut Eye, held: &mut Held, carried: &mut u32) {
    let Some(me) = game.me(shown) else { return };
    held.set(KeyCode::KeyW, true);
    if shown.sheep.iter().any(|sheep| sheep.held_by(me.id).is_some()) {
        *carried += 1;
        eye.pitch = 0.1;
        held.set(KeyCode::KeyE, *carried > 500);
        if *carried == 400 && me.mass < 1000.0 {
            game.send(Command::Drop);
        }
        return;
    }
    *carried = 0;
    let at = me.pose.position;
    let near = |a: &&protocol::Sheep, b: &&protocol::Sheep| a.position.distance(at).total_cmp(&b.position.distance(at));
    let Some(sheep) = shown.sheep.iter().min_by(near) else { return };
    let to = (sheep.middle() - at).as_vec3();
    (eye.yaw, eye.pitch) = (to.x.atan2(-to.z), (to.y.atan2(to.with_y(0.0).length()) - 0.1).clamp(-1.4, 1.4));
    held.set(KeyCode::KeyE, true);
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [assets, file] = &args[..] else { return Err("look <assets> <file>".into()) };
    let mut game = Game::new(Path::new(assets))?;
    let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.4);
    let (mut held, mut hints, mut hotbar, mut marks) = (
        Held::new(Arc::new(Keys::new(&game.defs))),
        Hints::new(&game.defs, &game.numbers),
        Hotbar::new(&game.defs),
        Marks::new(game.defs.flock_mark),
    );
    let mut out = String::new();
    let seconds = TICK;
    let (mut flies, mut carried, mut before) = (false, 0, game.pass(0.0));
    let island = game.scene.island.clone();
    // Beside a flock, on the way to it in the air, and as a hatchling in the lake.
    let near = |x: f64, z: f64, high: f64| DVec3::new(x, f64::from(island.height(x, z)) + high, z);
    let lake = &island.info.lake;
    for frame in 0..FRAMES {
        match frame {
            0 => game.send(Command::Move(near(1000.0, 880.0, 1.0))),
            3000 => game.send(Command::Move(near(-1000.0, 1700.0, 50.0))),
            6000 => {
                game.send(Command::SetMass(625.0));
                game.send(Command::Move(DVec3::new(lake.middle[0].into(), lake.level.into(), lake.middle[1].into())));
                game.send(Command::SetHour(22.0));
            }
            _ => {}
        }
        hands(&mut game, &mut eye, &mut held, frame);
        if (3060..5400).contains(&frame) {
            hunts(&mut game, &before, &mut eye, &mut held, &mut carried);
        }
        game.hunt(held.does(tuning::Action::Hunt));
        let wish = held.wish();
        if eye.free.is_some() {
            eye.fly(wish, held.fast(), seconds);
            game.steer(Steer { aim: eye.aim(0.0).with_y(0.0), ..Default::default() });
        } else {
            let share = if held.slow() && !flies { 0.4 } else { 1.0 };
            let (aim, walk) = (eye.aim(0.0), eye.walk(wish) * share);
            game.steer(Steer { aim, walk, ahead: wish.z * share, up: wish.y, burst: held.fast() && wish != Vec3::ZERO });
        }
        let shown = game.pass(seconds);
        let mut dragons = game.dragons(seconds as f32, &shown);
        let me = game.me(&shown);
        flies = me.is_some_and(|dragon| dragon.pose.mode == Mode::Air);
        let prey = me.filter(|me| me.hunts && !flies).and_then(|me| shown.sheep.iter().find(|sheep| Some(sheep.id) == me.prey));
        let followed = Followed::new(me);
        eye.follow(prey.map(|sheep| sheep.middle()), &followed, seconds as f32);
        let holds = me.and_then(|me| shown.sheep.iter().find_map(|sheep| sheep.held_by(me.id)));
        eye.glance(holds, &followed, seconds as f32);
        hints.follow(me, &shown, game.hunts(), seconds as f32);
        let camera = eye.look(&followed, &island, seconds);
        dragons.extend(game.family(seconds as f32, camera.eye));
        let fires = game.fires(&shown, &dragons);
        let sheep = game.sheep(seconds as f32, &shown, &dragons, camera.eye);
        let heard = sound::written(&mut game, &shown, camera, eye.free.is_some(), &fires);
        let steers = game.me(&shown).filter(|_| eye.free.is_none());
        marks.follow(steers, &shown, &camera, SIZE[0] / SIZE[1], |at| island.hides(camera.eye, at), seconds as f32);
        let (signs, words) = marks.draw(&camera, SIZE);
        hotbar.draw(SIZE, steers, &held, Some([700.0, 800.0]), holds.is_some());
        let lines = hints.lines(SIZE, hotbar.top);
        writeln!(out, "{frame} {camera:?}")?;
        let bar = (&hotbar.tiles, &hotbar.signs, &hotbar.lines);
        writeln!(out, "  {signs:?} {words:?} {lines:?} {bar:?} {heard}")?;
        before = shown;
        let bones = |animals: &[render::Animal]| animals.iter().map(|one| one.bones.len() as f32 + bone(one)).sum::<f32>();
        writeln!(out, "  bones {:?} {:?}, {} fires", bones(&dragons), bones(&sheep), fires.len())?;
    }
    std::fs::write(file, out)?;
    Ok(())
}

/// All numbers of a pose in one.
fn bone(animal: &render::Animal) -> f32 {
    animal.bones.iter().flat_map(|bone| bone.to_cols_array()).enumerate().map(|(i, x)| x * (1.0 + i as f32 * 0.001)).sum()
}
