//! Films an animal as a sheet of pictures, one after the other, with a ewe ahead of it to compare.
//! Run it from the project folder:
//! cargo run --release -p tools --example herd -- sheet.png sheep|deer|... male|female|young graze|walk|trot|run|watch|hang|eaten|lie [side|front|back|above] [toasted]
#[path = "../src/picture.rs"]
mod picture;

use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use defs::FormName;
use dragon_core::{EntityId, TICK};
use flight::Limb;
use glam::{DVec3, Quat, Vec3};
use protocol::Animal;
use protocol::animal::{Doing, Loose};
use render::{Camera, Frame, Renderer, Scene};
use rig::cast::Shown;
use rig::creatures::Rigs;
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
    let name = word(1).ok_or("Which creature?")?;
    let form = match word(2).unwrap_or("male") {
        "male" => FormName::Male,
        "female" => FormName::Female,
        "young" => FormName::Young,
        _ => return Err("It is male, female or young.".into()),
    };
    let what = word(3).unwrap_or("walk");
    let toasted = words.get(4..).and_then(|rest| rest.iter().find_map(|word| word.parse::<f32>().ok())).unwrap_or(0.0);
    let (doing, pace, every) = match what {
        "graze" => (Doing::Graze, 0.0, 20),
        "walk" => (Doing::Walk, 0.9, 6),
        "trot" => (Doing::Walk, 2.4, 4),
        "run" => (Doing::Flee, 9.5, 2),
        "watch" => (Doing::Watch, 0.0, 20),
        _ => (Doing::Flee, 0.0, 10),
    };

    let assets = Path::new("assets");
    let numbers = defs::Definitions::read(&assets.join("data"))?;
    let island = Arc::new(Island::load(&assets.join("island"))?);
    let scene = Scene { island: island.clone(), nature: Arc::new(world::nature::Nature::new(&numbers)) };
    let mut renderer = Renderer::for_pictures(SIZE, assets, &scene, render::Quality::High.into())?;
    let creature = numbers.creature(name).ok_or("There is no such creature.")?;
    let sheep = numbers.creature("sheep").ok_or("no sheep")?;
    let mut rigs = Rigs::new(assets, &numbers.creatures);
    // Clear of the grass, because that would hide the hooves.
    let place = island.place("beach").ok_or("no beach")?;
    let floor = |p: DVec3| if what == "hang" || what == "eaten" { p.y - 50.0 } else { island.floor(p + DVec3::Y) };
    let high = if what == "hang" || what == "eaten" { 12.0 } else { 0.0 };

    let one = |id: u64, creature: u32, form: FormName, ahead: f64| Animal {
        id: EntityId(id),
        creature,
        form,
        position: place - DVec3::Z * ahead,
        yaw: 0.0,
        pace,
        doing,
        gaze: if what == "watch" { Vec3::new(0.8, 0.25, -0.6).normalize() } else { Vec3::ZERO },
        loose: None,
        toasted,
    };
    let mut both = [one(3, creature, form, 0.0), one(8, sheep, FormName::Female, 1.9)];
    let mut motions = HashMap::new();
    let [width, height] = SIZE.map(|side| side as usize);
    let mut sheet = vec![0u8; width * ACROSS * height * DOWN * 4];
    renderer.cut();
    let count = ACROSS * DOWN;
    for tick in 0..FIRST + every * count {
        let time = 50.0 + tick as f64 * TICK;
        let part = tick.saturating_sub(FIRST) as f32 / (every * (count - 1)) as f32;
        for animal in &mut both {
            animal.position.z -= f64::from(pace) * TICK;
            animal.position.y = island.floor(animal.position + DVec3::Y) + high;
            let held = Some((EntityId(1), if what == "eaten" { Limb::Jaws } else { Limb::Right }));
            animal.loose = match what {
                "hang" => Some(Loose { turn: Quat::IDENTITY, velocity: Vec3::ZERO, held, alive: part < 0.4, gone: 0.0 }),
                "eaten" => Some(Loose { turn: Quat::IDENTITY, velocity: Vec3::ZERO, held, alive: false, gone: part.min(1.0) }),
                "lie" => {
                    animal.position.y += f64::from(animal.body(&numbers.creatures).to_skin);
                    Some(Loose { turn: Quat::from_rotation_z(-1.57), velocity: Vec3::ZERO, held: None, alive: false, gone: 0.0 })
                }
                _ => None,
            };
        }
        let shown = rigs.show(&both, &mut motions, place, TICK as f32, |_| None, floor);
        let drawn = |shown: Shown| {
            let Shown { id, at, young, female, dress, toasted, bones } = shown;
            render::Animal { id, at, young, female, dress, toasted, bones }
        };
        let animals: Vec<_> = shown.into_iter().map(|(creature, same)| (creature, same.into_iter().map(drawn).collect())).collect();
        let middle = both[0].position.lerp(both[1].position, 0.42) + DVec3::Y * 0.65;
        let way = match word(4).unwrap_or("side") {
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
            weather: &numbers.weather,
            dragons: &[],
            animals: &animals,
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
