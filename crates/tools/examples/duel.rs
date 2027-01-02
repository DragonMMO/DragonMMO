//! Films a duel through the camera of the player, with everything on the screen. A mind flies for the player, or the
//! player only stands in that place and looks ahead.
//! Run it from the project folder: cargo run --release -p tools --example duel -- duel.mp4 [seconds] [number] [place]

// The modules of the client know the feature `developer`, and this program doesn't have it.
#![allow(unexpected_cfgs)]

#[path = "../../client/src/abilities.rs"]
mod abilities;
#[path = "../../client/src/arrow.rs"]
mod arrow;
#[path = "../../client/src/badges.rs"]
mod badges;
#[allow(dead_code)]
#[path = "../../client/src/duel.rs"]
mod duel;
#[allow(dead_code)]
#[path = "../../client/src/eye.rs"]
mod eye;
#[path = "../../client/src/health.rs"]
mod health;
#[allow(dead_code)]
#[path = "../../client/src/hints.rs"]
mod hints;
#[path = "../../client/src/hotbar.rs"]
mod hotbar;
#[allow(dead_code)]
#[path = "../../client/src/keys.rs"]
mod keys;
#[allow(dead_code)]
#[path = "../../client/src/symbols.rs"]
mod symbols;
#[allow(dead_code)]
#[path = "../../client/src/tuning.rs"]
mod tuning;

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;

use defs::Definitions;
use dragon_core::{PlayerId, TICK};
use flight::{Anatomy, Mind};
use glam::DVec3;
use protocol::{Command, Order, Steer};
use render::{Frame, Renderer, Scene};
use rig::{Figure, Motion, Rig};
use sim::{Land, Reflexes, Simulation};
use world::island::Island;
use world::skin::Skin;
use world::trunks::Trunks;

const ME: PlayerId = PlayerId(1);
const SIZE: [u32; 2] = [1280, 720];

fn main() -> Result<(), Box<dyn Error>> {
    let words: Vec<_> = std::env::args().skip(1).collect();
    let file = words.first().ok_or("Which file?")?;
    let seconds = words.get(1).map_or(Ok(40), |word| word.parse::<u32>())?;
    let number = words.get(2).map_or(Ok(0), |word| word.parse::<u32>())?;
    let assets = Path::new("assets");
    let island = Arc::new(Island::load(&assets.join("island"))?);
    let nature: world::nature::Nature = world::nature::Nature::read(&assets.join("data"))?;
    let land = Land { island: island.clone(), trunks: Arc::new(Trunks::new(&island, &nature)) };
    let mut numbers = Definitions::read(&assets.join("data"))?;
    let client = tuning::ClientDefinitions::read(&assets.join("data"))?;
    let (weather, mass) = (numbers.weather, numbers.new_dragon.new_mass);
    numbers.regions = Vec::new();
    let mut sim = Simulation::new(land, Reflexes(Arc::new(Mind::load(assets.join("data/flight.mind"))?)), numbers.clone());
    let order = |command| Order { player: ME, command };
    let place = words.get(3);
    let at = island.place(place.map_or("meadow", |place| place.as_str())).ok_or("There is no such place")?;
    let at = if place.is_some() { at.with_y(island.floor(at + DVec3::Y) + 1.0) } else { at + DVec3::Y * 90.0 };
    sim.step(&[order(Command::Join), order(Command::Move(at))]);
    for _ in 0..number {
        sim.step(&[]);
    }

    let scene = Scene { island: island.clone(), nature: nature.into() };
    let mut renderer = Renderer::for_pictures(SIZE, assets, &scene, render::Quality::High.into())?;
    let rig = Rig::new(&Skin::load("assets/models/dragon.skin")?.bones)?;
    let keys = keys::Keys::new(&client);
    let rules = abilities::Rules::of(&client, &numbers);
    let mut eye = eye::Eye::new(client.camera_feel, numbers.aiming, 0.0);
    let (mut duel, mut bar) = (duel::Duel::new(client.hint_times), hotbar::Hotbar::new(&client, &numbers));
    let mut motions = std::collections::HashMap::new();
    let mut encoder = std::process::Command::new("ffmpeg")
        .args(
            "-loglevel error -y -f rawvideo -pix_fmt rgba -r 60 -i - -pix_fmt yuv420p -crf 20 -preset fast -movflags +faststart"
                .split(' ')
                .fold(Vec::new(), |mut words: Vec<String>, word| {
                    if word == "-i" {
                        words.extend(["-s".into(), format!("{}x{}", SIZE[0], SIZE[1])]);
                    }
                    words.push(word.into());
                    words
                }),
        )
        .arg(file)
        .stdin(Stdio::piped())
        .spawn()?;
    let mut pipe = encoder.stdin.take().ok_or("ffmpeg takes no pictures")?;
    let mut arrow = arrow::Arrow::default();
    if place.is_some() {
        // It comes after a moment, to where the player looks.
        sim.step(&[order(Command::Steer(Steer { aim: eye.aim(0.0), ..Default::default() }))]);
    } else {
        // The player holds the key for looking around, and looks at the opponent.
        eye.look_around(true);
        sim.step(&[order(Command::Auto(true))]);
    }
    let calls = if place.is_some() { 60 } else { 0 };
    for tick in 0..seconds * 60 {
        if tick == calls {
            sim.step(&[order(Command::Duel(Some(mass)))]);
            duel.call(true, false);
        } else {
            sim.step(&[]);
        }
        let shown = sim.snapshot();
        let me = shown.of(ME);
        let foe = duel::Duel::foe(me, &shown);
        let followed = eye::Followed::new(me);
        duel.follow(me, foe, TICK as f32);
        let states = me.map(|me| (me, abilities::states(&rules, &keys.slots, me, &shown, None, 1.0)));
        bar.follow(states.as_ref(), TICK as f32);
        eye.watch(foe.map(|foe| foe.pose.position), duel.shake);
        eye.follow(None, &followed, TICK as f32);
        let camera = eye.look(&followed, &island, TICK);
        let target = arrow::Target::new(me, foe);
        arrow.follow(&camera, SIZE[0] as f32 / SIZE[1] as f32, target, TICK as f32);
        let flies = me.is_some_and(|me| me.pose.mode == protocol::Mode::Air);
        let near = target.is_some_and(|target| target.far < 40.0);
        duel.hint(arrow.lost(), eye.looks_around(), flies && near, keys.key_of(tuning::AbilityName::Dodge));
        // Somebody reads that, and does it.
        if place.is_some() && tick == 11 * 60 {
            eye.look_around(true);
        }
        let dragons: Vec<_> = (shown.dragons.iter())
            .map(|dragon| {
                let (anatomy, motion) = motions.entry(dragon.id).or_insert_with(|| (Anatomy::new(dragon.mass), Motion::default()));
                let bones = rig.bones(anatomy, &Figure::default(), &dragon.pose, motion, TICK as f32);
                render::Animal {
                    id: dragon.id.0,
                    at: dragon.pose.position,
                    young: anatomy.young(),
                    female: false,
                    dress: None,
                    toasted: 0.0,
                    bones,
                }
            })
            .collect();
        let size = SIZE.map(|side| side as f32);
        bar.draw(size, states.as_ref(), None);
        let (arrows, health) = arrow.draw(size);
        let signs = [&bar.signs[..], &arrows].concat();
        let tiles = [&bar.tiles[..], &health].concat();
        let text = [&bar.lines[..], &duel.lines(size, bar.top)].concat();
        let (hour, time) = (shown.hour, shown.time);
        let frame = Frame {
            camera,
            hour,
            time,
            weather: &weather,
            dragons: &dragons,
            animals: &[],
            fish: &[],
            fires: &[],
            burns: None,
            signs: &signs,
            text: &text,
        };
        renderer.draw_with_tiles(&frame, &tiles);
        pipe.write_all(&renderer.picture().1)?;
    }
    drop(pipe);
    if encoder.wait()?.success() { Ok(()) } else { Err("ffmpeg failed".into()) }
}
