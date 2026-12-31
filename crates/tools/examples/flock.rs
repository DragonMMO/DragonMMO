//! Films one that lives in a flock as a sheet of pictures, one after the other, with a ewe ahead of it to compare.
//! Run it from the project folder:
//! cargo run --release -p tools --example flock -- sheet.png ram|ewe|lamb|deer graze|walk|trot|run|watch|hang|eaten|lie [side|front|back|above] [toasted]
#[path = "../src/picture.rs"]
mod picture;

use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use dragon_core::{EntityId, TICK};
use flight::Limb;
use glam::{DVec3, Quat, Vec3};
use protocol::sheep::{Doing, Kind, Loose, Sheep};
use render::{Camera, Frame, Renderer, Scene};
use rig::sheep::{Motion, Rigs};
use world::island::Island;

const SIZE: [u32; 2] = [560, 420];
const ACROSS: usize = 4;
const DOWN: usize = 2;
/// Ticks before the first picture.
const FIRST: usize = 150;

fn main() -> Result<(), Box<dyn Error>> {
    let words: Vec<_> = std::env::args().skip(1).collect();
    let word = |i: usize| words.get(i).map(String::as_str);
    let file = word(0).ok_or("Which file?")?;
    let kind = match word(1).ok_or("Which kind?")? {
        "ram" => Kind::Ram,
        "ewe" => Kind::Ewe,
        "lamb" => Kind::Lamb,
        "deer" => Kind::Deer,
        _ => return Err("no such kind".into()),
    };
    let what = word(2).unwrap_or("walk");
    let toasted = words.get(3..).and_then(|rest| rest.iter().find_map(|word| word.parse::<f32>().ok())).unwrap_or(0.0);
    let (doing, pace, every) = match what {
        "graze" => (Doing::Graze, 0.0, 20),
        "walk" => (Doing::Walk, 0.9, 6),
        "trot" => (Doing::Walk, 2.4, 4),
        "run" => (Doing::Flee, 9.5, 2),
        "watch" => (Doing::Watch, 0.0, 20),
        _ => (Doing::Flee, 0.0, 10),
    };

    let assets = Path::new("assets");
    let island = Arc::new(Island::load(&assets.join("island"))?);
    let scene = Scene { island: island.clone(), nature: Arc::new(world::read_text(assets.join("data/nature.ron"))?) };
    let mut renderer = Renderer::for_pictures(SIZE, assets, &scene, render::Quality::High.into())?;
    let weather: world::wind::Weather = world::read_text(assets.join("data/weather.ron"))?;
    let rigs = Rigs::load(&assets.join("models"))?;
    // Clear of the grass, because that would hide the hooves.
    let place = island.place("beach").ok_or("no beach")?;
    let floor = |p: DVec3| if what == "hang" || what == "eaten" { p.y - 50.0 } else { island.floor(p + DVec3::Y) };
    let high = if what == "hang" || what == "eaten" { 12.0 } else { 0.0 };

    let one = |id: u64, kind: Kind, ahead: f64| Sheep {
        id: EntityId(id),
        kind,
        position: place - DVec3::Z * ahead,
        yaw: 0.0,
        pace,
        doing,
        gaze: if what == "watch" { Vec3::new(0.8, 0.25, -0.6).normalize() } else { Vec3::ZERO },
        loose: None,
        toasted,
    };
    let mut both = [one(3, kind, 0.0), one(8, Kind::Ewe, 1.9)];
    let mut motions = [Motion::default(), Motion::default()];
    let [width, height] = SIZE.map(|side| side as usize);
    let mut sheet = vec![0u8; width * ACROSS * height * DOWN * 4];
    renderer.cut();
    let count = ACROSS * DOWN;
    for tick in 0..FIRST + every * count {
        let time = 50.0 + tick as f64 * TICK;
        let part = tick.saturating_sub(FIRST) as f32 / (every * (count - 1)) as f32;
        for sheep in &mut both {
            sheep.position.z -= f64::from(pace) * TICK;
            sheep.position.y = island.floor(sheep.position + DVec3::Y) + high;
            let held = Some((EntityId(1), if what == "eaten" { Limb::Jaws } else { Limb::Right }));
            sheep.loose = match what {
                "hang" => Some(Loose { turn: Quat::IDENTITY, velocity: Vec3::ZERO, held, alive: part < 0.4, gone: 0.0 }),
                "eaten" => Some(Loose { turn: Quat::IDENTITY, velocity: Vec3::ZERO, held, alive: false, gone: part.min(1.0) }),
                "lie" => {
                    sheep.position.y += f64::from(sheep.kind.thick());
                    Some(Loose { turn: Quat::from_rotation_z(-1.57), velocity: Vec3::ZERO, held: None, alive: false, gone: 0.0 })
                }
                _ => None,
            };
        }
        let mut shown = both.iter().zip(&mut motions).map(|(sheep, motion)| {
            let shown = rigs.of(sheep.kind).show(sheep, motion, TICK as f32, None, floor);
            render::Animal {
                id: shown.id,
                at: shown.at,
                young: shown.young,
                female: shown.female,
                dress: None,
                toasted,
                bones: shown.bones,
            }
        });
        let (own, ewe) = (shown.next().ok_or("nobody")?, shown.next().ok_or("no ewe")?);
        let (sheep, deer) = if kind == Kind::Deer { (vec![ewe], vec![own]) } else { (vec![own, ewe], vec![]) };
        let middle = both[0].position.lerp(both[1].position, 0.42) + DVec3::Y * 0.65;
        let way = match word(3).unwrap_or("side") {
            "front" => DVec3::new(2.6, 0.5, -4.4),
            "back" => DVec3::new(2.6, 0.7, 4.0),
            "above" => DVec3::new(1.2, 3.6, 0.6),
            _ => DVec3::new(5.0, 0.4, 0.0),
        };
        let eye = middle + way;
        let look = (middle - eye).as_vec3().normalize();
        let camera = Camera { eye, yaw: look.x.atan2(-look.z), pitch: look.y.asin(), roll: 0.0, view: 0.62 };
        renderer.draw(&Frame {
            camera,
            hour: 10.0,
            time,
            weather: &weather,
            dragons: &[],
            sheep: &sheep,
            deer: &deer,
            trout: &[],
            fires: &[],
            burns: None,
            signs: &[],
            text: &[],
        });
        if tick >= FIRST && (tick - FIRST).is_multiple_of(every) {
            let shown = (tick - FIRST) / every;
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
