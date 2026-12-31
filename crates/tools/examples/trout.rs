//! Films trout as a sheet of pictures, one after the other. Either in the air, where one sees how they move, or in
//! the water of the island, where they live.
//! Run it from the project folder:
//! cargo run --release -p tools --example trout -- sheet.png swim|turn|start|leap [side|top|front]
//! cargo run --release -p tools --example trout -- sheet.png shoal=0 [hour] [above|under|bank] [cruise|hold|rise|leap|flee]
#[path = "../src/picture.rs"]
mod picture;

use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use dragon_core::{EntityId, PlayerId, TICK};
use flight::Mind;
use glam::{DVec3, Quat, Vec3};
use protocol::trout::{Doing, Trout};
use protocol::{Command, Order};
use render::{Camera, Frame, Renderer, Rings, Scene};
use sim::{Land, Numbers, Reflexes, Simulation};
use world::island::Island;
use world::skin::Skin;
use world::trunks::Trunks;

const SIZE: [u32; 2] = [640, 400];
const ACROSS: usize = 4;
const DOWN: usize = 3;

fn main() -> Result<(), Box<dyn Error>> {
    let words: Vec<_> = std::env::args().skip(1).collect();
    let word = |i: usize| words.get(i).map(String::as_str);
    let file = word(0).ok_or("Which file?")?;
    let what = word(1).ok_or("Which scene?")?;
    let assets = Path::new("assets");
    let island = Arc::new(Island::load(&assets.join("island"))?);
    let nature: Arc<world::nature::Nature> = Arc::new(world::read_text(assets.join("data/nature.ron"))?);
    let scene = Scene { island: island.clone(), nature: nature.clone() };
    let mut renderer = Renderer::for_pictures(SIZE, assets, &scene, render::Quality::High.into())?;
    let weather: world::wind::Weather = world::read_text(assets.join("data/weather.ron"))?;
    let rig = rig::trout::Rig::new(&Skin::load(assets.join("models/trout.skin"))?)?;
    let mut motions: HashMap<EntityId, rig::trout::Motion> = HashMap::new();
    let mut rings = Rings::default();
    let [width, height] = SIZE.map(|side| side as usize);
    let mut sheet = vec![0u8; width * ACROSS * height * DOWN * 4];

    // The ticks to show, and the trout and the camera at each of them.
    let mut film: Vec<(Vec<Trout>, Camera)> = Vec::new();
    let (first, every, hour);
    let look = |eye: DVec3, at: DVec3, view: f32| {
        let way = (at - eye).as_vec3().normalize();
        Camera { eye, yaw: way.x.atan2(-way.z), pitch: way.y.clamp(-1.0, 1.0).asin(), roll: 0.0, view }
    };
    if let Some(number) = what.strip_prefix("shoal=") {
        hour = word(2).map_or(Ok(10.0), str::parse::<f32>)?;
        let (view, wanted) = (word(3).unwrap_or("above"), word(4).unwrap_or("cruise"));
        let mut numbers = Numbers::read(&assets.join("data"))?;
        numbers.shoals.shoals = vec![numbers.shoals.shoals.get(number.parse::<usize>()?).ok_or("no such shoal")?.clone()];
        numbers.flocks.flocks.clear();
        let land = Land { island: island.clone(), trunks: Arc::new(Trunks::new(&island, &nature)) };
        let mind = Reflexes(Arc::new(Mind::load(assets.join("data/flight.mind"))?));
        let mut sim = Simulation::new(land, mind, numbers);
        let order = |command| Order { player: PlayerId(1), command };
        sim.step(&[order(Command::Join), order(Command::SetHour(hour))]);
        (0..600).for_each(|_| sim.step(&[]));
        let is = |trout: &Trout| match wanted {
            "hold" => trout.doing == Doing::Hold,
            "rise" => trout.doing == Doing::Rise,
            "leap" => trout.doing == Doing::Leap,
            "flee" => trout.doing == Doing::Flee,
            _ => trout.doing == Doing::Cruise && trout.pace > 0.2,
        };
        if wanted == "flee" {
            let at = sim.snapshot().trout[0].position;
            sim.step(&[order(Command::Move(at + DVec3::new(9.0, 12.0, 6.0)))]);
        }
        // A few ticks before it does that.
        let mut past = Vec::new();
        let who = loop {
            sim.step(&[]);
            let now = sim.snapshot();
            let found = now.trout.iter().find(|trout| is(trout)).map(|trout| trout.id);
            past.push(now.trout);
            if let Some(id) = found {
                break id;
            }
            if past.len() > 60 * 60 * 30 {
                return Err("nobody does that".into());
            }
        };
        every = match wanted {
            "leap" => 5,
            "flee" => 4,
            "rise" => 12,
            _ => 10,
        };
        for _ in 0..every * (ACROSS * DOWN) {
            sim.step(&[]);
            past.push(sim.snapshot().trout);
        }
        let start = past.len().saturating_sub(every * (ACROSS * DOWN) + 90);
        first = past.len() - start - every * (ACROSS * DOWN);
        let one = |all: &[Trout]| all.iter().find(|trout| trout.id == who).cloned().expect("it lives");
        let begin = one(&past[start + first]);
        let mut middle = begin.position;
        for now in &past[start..] {
            let trout = one(now);
            let level = trout.position.y + f64::from(trout.deep);
            middle = middle.lerp(trout.position, 0.08);
            let side = (Quat::from_rotation_y(-begin.yaw) * Vec3::X).as_dvec3();
            let camera = match view {
                "under" => {
                    let eye = middle + side * 1.1 + DVec3::Y * 0.12;
                    look(eye.with_y(eye.y.min(level - 0.12).max(island.height(eye.x, eye.z).into())), middle, 0.8)
                }
                "bank" => look((middle + side * 4.0).with_y(level + 1.7), middle.with_y(level), 0.7),
                "far" => look((middle + side * 9.0).with_y(level + 7.0), middle.with_y(level), 0.9),
                _ => look((middle + side * 0.9).with_y(level + 2.4), middle, 0.7),
            };
            film.push((now.clone(), camera));
        }
    } else {
        hour = 10.0;
        let place = island.place("meadow").ok_or("no meadow")?;
        let at = DVec3::new(place.x, f64::from(island.height(place.x, place.z)) + 6.0, place.z);
        let mut trout =
            Trout { id: EntityId(4), length: 0.5, position: at, yaw: 0.0, pitch: 0.0, pace: 0.6, doing: Doing::Cruise, deep: 1.0 };
        first = 90;
        every = match what {
            "swim" => 5,
            "turn" => 8,
            _ => 3,
        };
        for tick in 0..first + every * ACROSS * DOWN {
            let t = tick as f32 - first as f32;
            let spin = match what {
                "turn" if t > 0.0 => 1.6,
                "start" if (0.0..14.0).contains(&t) => 11.0,
                _ => 0.0,
            };
            if what == "start" && t > 0.0 {
                (trout.doing, trout.pace) = (Doing::Flee, (trout.pace + 22.0 * TICK as f32).min(3.4));
            }
            if what == "leap" {
                (trout.doing, trout.deep) = (Doing::Leap, if t > 0.0 { -0.3 } else { 0.5 });
                (trout.pace, trout.pitch) = (3.0, (0.95 - 0.055 * t).clamp(-0.95, 0.95));
            }
            trout.yaw += spin * TICK as f32;
            let eye = match word(2).unwrap_or("side") {
                "top" => DVec3::new(0.01, 0.95, 0.0),
                "front" => DVec3::new(0.35, 0.15, -0.8),
                _ => DVec3::new(0.95, 0.05, 0.0),
            };
            film.push((vec![trout.clone()], look(at + eye, at, 0.65)));
        }
    }

    renderer.cut();
    for (tick, (all, camera)) in film.iter().enumerate() {
        let time = 50.0 + tick as f64 * TICK;
        rings.pass(time);
        let show = |trout: &Trout| {
            if let Some((at, wide, strong)) = rig::trout::ripples(trout) {
                rings.splash(trout.id.0, at, wide, strong, time);
            }
            let shown = rig.show(trout, motions.entry(trout.id).or_default(), TICK as f32);
            render::Animal { id: shown.id, at: shown.at, young: 0.0, female: false, dress: None, toasted: 0.0, bones: shown.bones }
        };
        let trout: Vec<_> = all.iter().map(show).collect();
        renderer.rings(&rings);
        renderer.draw(&Frame {
            camera: *camera,
            hour,
            time,
            weather: &weather,
            dragons: &[],
            sheep: &[],
            deer: &[],
            trout: &trout,
            fires: &[],
            burns: None,
            signs: &[],
            text: &[],
        });
        if tick >= first && (tick - first).is_multiple_of(every) {
            let shown = (tick - first) / every;
            let (_, pixels) = renderer.picture();
            let (left, top) = (shown % ACROSS * width, shown / ACROSS * height);
            for (y, row) in pixels.chunks_exact(width * 4).enumerate() {
                let from = ((top + y) * width * ACROSS + left) * 4;
                sheet[from..from + width * 4].copy_from_slice(row);
            }
        }
    }
    picture::write(Path::new(file), width * ACROSS, height * DOWN, 4, &sheet)?;
    println!("{file}: every {every} ticks");
    Ok(())
}
