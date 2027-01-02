//! Looks for things that pop in. The camera stands still, and only the place that detail is chosen
//! from flies on. What changes between two pictures then is a change of detail and nothing else.

use std::error::Error;
use std::path::Path;

use defs::{Definitions, Weather};
use render::{Camera, Frame, Quality, Renderer, Scene, Settings};

use crate::compare::{self, compare};
use crate::speed;

const SIZE: [u32; 2] = [1280, 720];
/// Places along the way, and steps at each of them.
const PLACES: usize = 60;
const STEPS: usize = 5;
/// Frames in a row that are compared to find flicker.
const FLICKER: usize = 9;
/// Metres of a step: one frame of a fast glide.
const STEP: f64 = 0.7;

/// The mean colour of each square.
fn squares(pixels: &[u8]) -> Vec<[f32; 3]> {
    compare::squares(SIZE.map(|x| x as usize), pixels)
}

/// Metres above the ground up to which a place belongs to a range. The last one has no end.
const HEIGHTS: [f64; 3] = [10.0, 50.0, 200.0];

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

/// A frame with nothing but the land.
fn still(camera: Camera, time: f64, weather: &Weather) -> Frame<'_> {
    Frame {
        camera,
        hour: 10.0,
        time,
        weather,
        dragons: &[],
        sheep: &[],
        deer: &[],
        trout: &[],
        fires: &[],
        burns: None,
        signs: &[],
        text: &[],
    }
}

fn fly(folder: Option<&Path>, quality: Quality, scene: &Scene) -> Result<(), Box<dyn Error>> {
    let weather = Definitions::read(Path::new("assets/data"))?.weather;
    let settings = Settings { budget: 0.0, ..quality.into() };
    let full = settings.scale;
    let mut renderer = Renderer::for_pictures(SIZE, Path::new("assets"), scene, settings)?;
    let mut all = Vec::new();
    let mut slow = Vec::new();
    // How much two pictures differ at most if nothing changed.
    let mut noise = 0.0;
    // How much single pixels and whole squares change from frame to frame while nothing moves.
    let mut flicker = Vec::new();
    for place in 0..PLACES {
        let camera = speed::camera(&scene.island, (place as f64 + 0.5) / PLACES as f64);
        let above = camera.eye.y - f64::from(scene.island.height(camera.eye.x, camera.eye.z)).max(0.0);
        let range = HEIGHTS.iter().filter(|&&height| above > height).count();
        let mut time = 100.0;
        let mut take = |renderer: &mut Renderer, ahead: f64, frames: usize, moving: bool| {
            renderer.choose_detail_from(Some(camera.eye + camera.ahead().as_dvec3() * ahead));
            for _ in 0..frames {
                time += if moving { 1.0 / 60.0 } else { 0.0 };
                renderer.draw(&still(camera, time, &weather));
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
        let mut shots = Vec::new();
        for _ in 0..FLICKER {
            renderer.draw(&still(camera, time, &weather));
            shots.push(renderer.picture().1);
        }
        let change = |pair: &[Vec<u8>]| {
            let all: u64 = pair[0].iter().zip(&pair[1]).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
            // A quarter of the numbers is opacity, which never changes.
            (all as f64 / (pair[0].len() / 4 * 3) as f64, compare(&squares(&pair[0]), &squares(&pair[1])).1)
        };
        let (pixels, most) = shots.windows(2).map(change).fold((0.0, 0.0f32), |(sum, most), one| (sum + one.0, most.max(one.1)));
        flicker.push((pixels / (FLICKER - 1) as f64, most, place));
        // A card that is suddenly too slow gets fewer pixels. What does one see in a tenth of a second?
        // Here the picture must not start anew, because it does not in the game.
        renderer.choose_scale(full * 0.92);
        for _ in 0..6 {
            renderer.draw(&still(camera, time, &weather));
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
    flicker.sort_by(|a, b| b.1.total_cmp(&a.1));
    println!(
        "  from frame to frame, pixels change by {:.3} of 255, and squares by at most {:.1} at place {}",
        flicker.iter().map(|one| one.0).sum::<f64>() / flicker.len() as f64,
        flicker[0].1,
        flicker[0].2
    );
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (i, (seen, most, _, place, step, before, after, changes)) in all.iter().take(8).chain(&slow[..2]).enumerate() {
        println!("  place {place:2} step {step}: {:.3} % of the picture, at most {most:.0} of 255", seen * 100.0);
        let Some(folder) = folder else { continue };
        let [width, height] = SIZE.map(|x| x as usize);
        let marked = compare::marked([width, height], after, changes);
        for (name, pixels) in [("a", before), ("b", after), ("c", &marked)] {
            compare::write(&folder.join(format!("{i:02}{name}.png")), [width, height], pixels)?;
        }
    }
    Ok(())
}
