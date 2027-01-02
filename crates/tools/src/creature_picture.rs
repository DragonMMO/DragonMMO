//! Takes the picture of a creature that stands in the bestiary, docs/site/bestiary.html: all its forms, side by side.

use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use defs::Definitions;
use dragon_core::{EntityId, TICK};
use glam::{DVec3, Vec3};
use protocol::Animal;
use protocol::animal::Doing;
use render::{Camera, Frame, Renderer, Scene};
use rig::cast::Shown;
use rig::creatures::Rigs;
use world::island::Island;

const SIZE: [u32; 2] = [800, 450];
/// Until all heads are up.
const TICKS: usize = 200;

pub fn take(name: &str, assets: &Path) -> Result<(), Box<dyn Error>> {
    let numbers = Definitions::read(&assets.join("data"))?;
    let creature = numbers.creature(name).ok_or_else(|| format!("there is no creature {name}"))?;
    let island = Arc::new(Island::load(&assets.join("island"))?);
    let scene = Scene { island: island.clone(), nature: Arc::new(world::nature::Nature::new(&numbers)) };
    let mut renderer = Renderer::for_pictures(SIZE, assets, &scene, render::Quality::High.into())?;
    let mut rigs = Rigs::new(assets, &numbers.creatures);
    // Clear of the grass, because that would hide the feet.
    let place = island.place("beach").ok_or("no beach")?;
    let floor = |at: DVec3| island.floor(at + DVec3::Y);

    let forms = &numbers.creatures[creature as usize].forms;
    let tallest = forms.iter().map(|form| f64::from(form.to_middle)).fold(0.0, f64::max);
    // The large ones stand behind, and none hides another.
    let mut order: Vec<_> = forms.iter().collect();
    order.sort_by(|a, b| b.size.total_cmp(&a.size));
    let apart = 1.9 * tallest;
    let animals: Vec<_> = order
        .iter()
        .enumerate()
        .map(|(i, form)| {
            let across = (i as f64 - 0.5 * (order.len() - 1) as f64) * apart;
            let mut position = place + DVec3::new(0.35 * across, 0.0, across);
            position.y = floor(position);
            let (yaw, gaze) = (0.35 + 0.12 * i as f32, Vec3::new(0.9, 0.05, -0.45 + 0.3 * i as f32).normalize());
            let id = EntityId(3 + 5 * i as u64);
            Animal { id, creature, form: form.form, position, yaw, pace: 0.0, doing: Doing::Watch, gaze, loose: None, toasted: 0.0 }
        })
        .collect();
    let middle = animals.iter().map(|animal| animal.position).sum::<DVec3>() / animals.len() as f64 + DVec3::Y * 0.95 * tallest;
    let wide = (order.len() - 1) as f64 * apart + 2.2 * tallest;
    let eye = middle + DVec3::new(0.95, 0.16, -0.25).normalize() * wide.max(3.9 * tallest) * 1.25;
    let look = (middle - eye).as_vec3().normalize();
    let camera = Camera { eye, yaw: look.x.atan2(-look.z), pitch: look.y.asin(), roll: 0.0, view: 0.5 };

    let mut motions = HashMap::new();
    renderer.cut();
    for tick in 0..TICKS {
        let drawn = |shown: Shown| {
            let Shown { id, at, young, female, dress, toasted, bones } = shown;
            render::Animal { id, at, young, female, dress, toasted, bones }
        };
        let shown = rigs.show(&animals, &mut motions, place, TICK as f32, |_| None, floor);
        let shown: Vec<_> = shown.into_iter().map(|(creature, same)| (creature, same.into_iter().map(drawn).collect())).collect();
        renderer.draw(&Frame {
            camera,
            hour: 9.0,
            time: 50.0 + tick as f64 * TICK,
            weather: &numbers.weather,
            dragons: &[],
            animals: &shown,
            trout: &[],
            fires: &[],
            burns: None,
            signs: &[],
            text: &[],
        });
    }
    let (_, pixels) = renderer.picture();
    let file = Path::new("docs/site/creatures").join(name).with_extension("jpg");
    std::fs::create_dir_all(file.parent().ok_or("no folder")?)?;
    // Small enough for Git, also with hundreds of them.
    let encoder = jpeg_encoder::Encoder::new_file(&file, 82)?;
    encoder.encode(&pixels, SIZE[0] as u16, SIZE[1] as u16, jpeg_encoder::ColorType::Rgba)?;
    println!("{}", file.display());
    Ok(())
}
