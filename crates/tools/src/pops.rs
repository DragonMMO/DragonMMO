//! Looks for things that pop in. The camera stands still, and only the place that detail is chosen
//! from flies on. What changes between two pictures then is a change of detail and nothing else.

use std::error::Error;
use std::path::Path;

use rayon::prelude::*;
use render::{Frame, Quality, Renderer, Scene, Settings};
use world::wind::Weather;

use crate::{picture, speed};

const SIZE: [u32; 2] = [1280, 720];
/// Places along the way, and steps at each of them.
const PLACES: usize = 60;
const STEPS: usize = 5;
/// Metres of a step: one frame of a fast glide.
const STEP: f64 = 0.7;
/// Side of the squares that are compared, in pixels.
const BLOCK: usize = 8;
/// Change of a square, from 0 to 255, that the eye notices.
const SEEN: f32 = 5.0;

/// The mean colour of each square.
fn squares(pixels: &[u8]) -> Vec<[f32; 3]> {
    let [width, height] = SIZE.map(|x| x as usize);
    let across = width / BLOCK;
    (0..across * (height / BLOCK))
        .into_par_iter()
        .map(|i| {
            let mut sum = [0.0; 3];
            for y in 0..BLOCK {
                let from = ((i / across * BLOCK + y) * width + i % across * BLOCK) * 4;
                for pixel in pixels[from..from + BLOCK * 4].chunks(4) {
                    (0..3).for_each(|k| sum[k] += f32::from(pixel[k]));
                }
            }
            sum.map(|v| v / (BLOCK * BLOCK) as f32)
        })
        .collect()
}

/// Metres above the ground up to which a place belongs to a range. The last one has no end.
const HEIGHTS: [f64; 3] = [10.0, 50.0, 200.0];

/// Which share of the squares changed by more than the eye notices, how much at most, and all changes.
fn compare(old: &[[f32; 3]], new: &[[f32; 3]]) -> (f32, f32, Vec<f32>) {
    let changes: Vec<f32> = old.iter().zip(new).map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max)).collect();
    let seen = changes.iter().filter(|&&change| change > SEEN).count();
    (seen as f32 / changes.len() as f32, changes.iter().copied().fold(0.0, f32::max), changes)
}

/// Flies on High, Medium and Low. `folder` gets the worst places of each: before, after, and what changed.
pub fn find(folder: Option<&Path>) -> Result<(), Box<dyn Error>> {
    let scene = crate::shots::scene()?;
    for quality in [Quality::High, Quality::Medium, Quality::Low] {
        let folder = folder.map(|folder| folder.join(format!("{quality:?}")));
        if let Some(folder) = &folder {
            std::fs::create_dir_all(folder)?;
        }
        fly(folder.as_deref(), quality, &scene)?;
    }
    Ok(())
}

fn fly(folder: Option<&Path>, quality: Quality, scene: &Scene) -> Result<(), Box<dyn Error>> {
    let weather: Weather = world::read_text("assets/data/weather.ron")?;
    let settings = Settings { budget: 0.0, ..quality.into() };
    let full = settings.scale;
    let mut renderer = Renderer::for_pictures(SIZE, Path::new("assets"), scene, settings)?;
    let mut all = Vec::new();
    let mut slow = Vec::new();
    // How much two pictures differ at most if nothing changed.
    let mut noise = 0.0;
    for place in 0..PLACES {
        let camera = speed::camera(&scene.island, (place as f64 + 0.5) / PLACES as f64);
        let above = camera.eye.y - f64::from(scene.island.height(camera.eye.x, camera.eye.z)).max(0.0);
        let range = HEIGHTS.iter().filter(|&&height| above > height).count();
        let mut time = 100.0;
        let mut take = |renderer: &mut Renderer, ahead: f64, frames: usize, moving: bool| {
            renderer.choose_detail_from(Some(camera.eye + camera.ahead().as_dvec3() * ahead));
            for _ in 0..frames {
                time += if moving { 1.0 / 60.0 } else { 0.0 };
                renderer.draw(&Frame {
                    camera,
                    hour: 10.0,
                    time,
                    weather: &weather,
                    dragons: &[],
                    sheep: &[],
                    trout: &[],
                    fires: &[],
                    burns: None,
                    signs: &[],
                    text: &[],
                });
            }
            renderer.picture().1
        };
        take(&mut renderer, 0.0, 60, true);
        let same = take(&mut renderer, 0.0, 24, false);
        let mut before = take(&mut renderer, 0.0, 24, false);
        let mut old = squares(&before);
        noise = compare(&squares(&same), &old).1.max(noise);
        for step in 1..=STEPS {
            let after = take(&mut renderer, step as f64 * STEP, 24, false);
            let new = squares(&after);
            let (seen, most, changes) = compare(&old, &new);
            all.push((seen, most, range, place, step, before, after.clone(), changes));
            (before, old) = (after, new);
        }
        // A card that is suddenly too slow gets fewer pixels. What does one see in a tenth of a second?
        // Here the picture must not start anew, because it does not in the game.
        renderer.choose_scale(full * 0.92);
        for _ in 0..6 {
            renderer.draw(&Frame {
                camera,
                hour: 10.0,
                time,
                weather: &weather,
                dragons: &[],
                sheep: &[],
                trout: &[],
                fires: &[],
                burns: None,
                signs: &[],
                text: &[],
            });
        }
        let less = renderer.picture().1;
        let (seen, most, changes) = compare(&old, &squares(&less));
        slow.push((seen, most, HEIGHTS.len(), place, 0, before, less, changes));
        renderer.choose_scale(full);
    }
    let mean = |all: &mut dyn Iterator<Item = f32>| {
        let (sum, count) = all.fold((0.0, 0), |(sum, count), one| (sum + one, count + 1));
        (sum / count.max(1) as f32 * 100.0, count)
    };
    println!("\n{quality:?}: {:.4} % of the picture jumps in a usual step", mean(&mut all.iter().map(|one| one.0)).0);
    for range in 0..=HEIGHTS.len() {
        let (share, count) = mean(&mut all.iter().filter(|one| one.2 == range).map(|one| one.0));
        let worst = all.iter().filter(|one| one.2 == range).map(|one| one.0).fold(0.0, f32::max) * 100.0;
        let name = HEIGHTS.get(range).map_or(format!("over {} m", HEIGHTS[HEIGHTS.len() - 1]), |height| format!("up to {height} m"));
        println!("  {name:12} above the ground: {share:.4} %, at most {worst:.3} %, {count} steps");
    }
    slow.sort_by(|a, b| b.0.total_cmp(&a.0));
    let shares = mean(&mut slow.iter().map(|one| one.0)).0;
    println!(
        "  a tenth of a second after the scale sinks by 8 %: {shares:.3} %, at most {:.3} % at place {}",
        slow[0].0 * 100.0,
        slow[0].3
    );
    println!("  without a step, squares differ by at most {noise:.1} of 255");
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (i, (seen, most, _, place, step, before, after, changes)) in all.iter().take(8).chain(&slow[..2]).enumerate() {
        println!("  place {place:2} step {step}: {:.3} % of the picture, at most {most:.0} of 255", seen * 100.0);
        let Some(folder) = folder else { continue };
        let [width, height] = SIZE.map(|x| x as usize);
        let marked: Vec<u8> = (0..width * height * 4)
            .map(|k| {
                let (x, y) = (k / 4 % width, k / 4 / width);
                let change = changes[y / BLOCK * (width / BLOCK) + x / BLOCK];
                if change > SEEN && k % 4 == 0 { 255 } else { after[k] / if change > SEEN { 1 } else { 3 } }
            })
            .collect();
        for (name, pixels) in [("a", before), ("b", after), ("c", &marked)] {
            let opaque: Vec<u8> = pixels.chunks(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            picture::write(&folder.join(format!("{i:02}{name}.png")), width, height, 4, &opaque)?;
        }
    }
    Ok(())
}
