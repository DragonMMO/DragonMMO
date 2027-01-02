//! A flight around the island that is always the same, to measure what each pass costs.

use std::error::Error;
use std::f32::consts::FRAC_PI_2;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use defs::Definitions;
use glam::DVec3;
use render::{Camera, Frame, Quality, Renderer, Settings};
use world::island::Island;

const FRAMES: usize = 2400;

/// East, metres above the ground, and south.
const WAY: &[[f64; 3]] = &[
    // From the nest along the sea cliffs, and up the red canyon.
    [-2800.0, 90.0, -1190.0],
    [-3050.0, 60.0, -500.0],
    [-2950.0, 90.0, 600.0],
    [-2500.0, 120.0, 1600.0],
    [-1760.0, 60.0, 2900.0],
    [-1650.0, 50.0, 2300.0],
    [-1300.0, 200.0, 1650.0],
    // Through the woods to the meadow and the lake, close to the ground.
    [-300.0, 60.0, 900.0],
    [600.0, 12.0, 1000.0],
    [980.0, 4.0, 860.0],
    [985.0, 14.0, 700.0],
    [600.0, 30.0, 500.0],
    [265.0, 6.0, 330.0],
    [300.0, 25.0, -450.0],
    // Between the rock needles, and over the sea into the fjord.
    [1300.0, 60.0, -1300.0],
    [1800.0, 30.0, -1850.0],
    [1500.0, 120.0, -2500.0],
    [-300.0, 60.0, -3300.0],
    [-900.0, 40.0, -2700.0],
    [-950.0, 60.0, -1900.0],
    // Over the summit through the clouds, with a look back at everything.
    [-646.0, 250.0, -780.0],
    [500.0, 1500.0, 600.0],
    [2600.0, 1300.0, 2600.0],
];

/// The camera at a share of the way.
pub fn camera(island: &Island, t: f64) -> Camera {
    let at = |t: f64| {
        let x = t.clamp(0.0, 1.0) * (WAY.len() - 1) as f64;
        let i = (x as usize).min(WAY.len() - 2);
        let f = x - i as f64;
        let p = |i: isize| {
            let [x, up, z] = WAY[i.clamp(0, WAY.len() as isize - 1) as usize];
            DVec3::new(x, up, z)
        };
        let i = i as isize;
        let (a, b, c, d) = (p(i - 1), p(i), p(i + 1), p(i + 2));
        let q = b + (c - a) * 0.5 * f + (a - b * 2.5 + c * 2.0 - d * 0.5) * f * f + (b * 1.5 - a * 0.5 - c * 1.5 + d * 0.5) * f * f * f;
        DVec3::new(q.x, f64::from(island.height(q.x, q.z)).max(0.0) + q.y.max(3.0), q.z)
    };
    let eye = at(t);
    // At the end it looks back at the whole island.
    let ahead = if t > 0.95 { DVec3::new(-300.0, 200.0, 0.0) - eye } else { at(t + 0.02) - eye };
    let flat = ahead.x.hypot(ahead.z);
    Camera { eye, yaw: ahead.x.atan2(-ahead.z) as f32, pitch: ahead.y.atan2(flat).clamp(-0.6, 0.6) as f32, roll: 0.0, view: Camera::VIEW }
}

/// Flies the same way at 60 m/s and lets the renderer choose its scale, as if this card were `slower`
/// times slower. That is done with a budget that is so many times smaller.
pub fn pace(slower: f32) -> Result<(), Box<dyn Error>> {
    const FRAMES: usize = 18_000;
    let scene = crate::shots::scene()?;
    let weather = Definitions::read(Path::new("assets/data"))?.weather;
    println!("As if this card were {slower} times slower, at 1920x1080 and 60 m/s, times in milliseconds");
    println!(
        "{:8} {:>7} {:>18} {:>7} {:>22} {:>7} {:>7}",
        "", "usual", "slowest twentieth", "worst", "frames under 16.7 ms", "scale", "least"
    );
    for quality in [Quality::High, Quality::Medium, Quality::Low] {
        let settings = Settings::from(quality);
        let mut renderer = Renderer::for_pictures([1920, 1080], Path::new("assets"), &scene, settings.clone())?;
        renderer.wait_for_land(false);
        renderer.change(Settings { budget: settings.budget / slower, ..settings });
        let (mut times, mut scales) = (Vec::new(), Vec::new());
        for i in 0..FRAMES + 200 {
            let t = i.saturating_sub(200) as f64 / FRAMES as f64;
            let time = 100.0 + i as f64 / 60.0;
            renderer.draw(&Frame {
                camera: camera(&scene.island, t),
                hour: 10.0,
                time,
                weather: &weather,
                dragons: &[],
                sheep: &[],
                deer: &[],
                trout: &[],
                fires: &[],
                burns: None,
                signs: &[],
                text: &[],
            });
            renderer.wait();
            // The first frames look for the scale.
            if i >= 200 {
                times.push(renderer.last_times().iter().map(|time| time.1).sum::<f32>() * slower);
                scales.push(renderer.scale());
            }
        }
        times.sort_by(f32::total_cmp);
        scales.sort_by(f32::total_cmp);
        let fast = times.partition_point(|&time| time < 16.7) as f32 / times.len() as f32;
        let at = |values: &[f32], share: f32| values[((values.len() - 1) as f32 * share) as usize];
        println!(
            "{:8} {:7.1} {:18.1} {:7.1} {:20.1} % {:7.2} {:7.2}",
            format!("{quality:?}"),
            at(&times, 0.5),
            at(&times, 0.95),
            at(&times, 1.0),
            fast * 100.0,
            at(&scales, 0.5),
            scales[0]
        );
    }
    Ok(())
}

/// Runs many copies of the game at once, each at 60 frames per second. When `copies` of them keep up,
/// a card with that share of this one's power does too. Unlike `pace`, nothing is calculated here.
pub fn together(copies: usize, quality: &str, hour: f32) -> Result<(), Box<dyn Error>> {
    println!("{copies} copies of the game at once on one card, {quality} at 1920x1080, each at 60 frames per second, hour {hour}");
    println!(
        "{:8} {:>10} {:>10} {:>18} {:>7} {:>16} {:>7} {:>7}",
        "", "frames/s", "usual ms", "slowest twentieth", "worst", "done in time", "scale", "least"
    );
    // All begin when the last one has loaded.
    let start = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() + 40_000 + 4000 * copies as u128;
    let children: Vec<_> = (0..copies)
        .map(|i| {
            let share = i as f64 / copies as f64;
            Command::new(std::env::current_exe()?)
                .args(["speed", "one", quality, &start.to_string(), &share.to_string(), &hour.to_string()])
                .stdout(Stdio::piped())
                .spawn()
        })
        .collect::<Result<_, _>>()?;
    for child in children {
        print!("{}", String::from_utf8_lossy(&child.wait_with_output()?.stdout));
    }
    Ok(())
}

/// One of the copies. It begins at a share of the way, so that all see different places. The drawing
/// scale follows the time until a frame is done, with all that the other copies do in between.
pub fn one(quality: &str, start: u128, share: f64, hour: f32) -> Result<(), Box<dyn Error>> {
    const SECONDS: f64 = 120.0;
    let quality = [Quality::High, Quality::Medium, Quality::Low]
        .into_iter()
        .find(|q| format!("{q:?}").eq_ignore_ascii_case(quality))
        .ok_or("the quality is high, medium or low")?;
    let scene = crate::shots::scene()?;
    let weather = Definitions::read(Path::new("assets/data"))?.weather;
    let mut renderer = Renderer::for_pictures([1920, 1080], Path::new("assets"), &scene, quality.into())?;
    renderer.wait_for_land(false);
    // Pictures always have the full scale, and the game does not.
    renderer.change(quality.into());
    let mut show = |t: f64| {
        let way = (share + t / 300.0).fract();
        let frame = Frame {
            camera: camera(&scene.island, way),
            hour,
            time: 100.0 + t,
            weather: &weather,
            dragons: &[],
            sheep: &[],
            deer: &[],
            trout: &[],
            fires: &[],
            burns: None,
            signs: &[],
            text: &[],
        };
        let start = Instant::now();
        renderer.draw(&frame);
        renderer.wait();
        renderer.took = Some(start.elapsed().as_secs_f32() * 1000.0);
        renderer.scale()
    };
    (0..30).for_each(|_| _ = show(0.0));
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    if now > start {
        return Err("loading took too long".into());
    }
    std::thread::sleep(Duration::from_millis((start - now) as u64));

    let begin = Instant::now();
    let tick = 1.0 / 60.0;
    let (mut times, mut scales) = (Vec::new(), Vec::new());
    // The first seconds look for the scale.
    let mut next = -5.0;
    while next < SECONDS {
        let due = next + 5.0;
        let early = due - begin.elapsed().as_secs_f64();
        if early > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(early));
        }
        let scale = show(due);
        let done = begin.elapsed().as_secs_f64();
        if next >= 0.0 {
            times.push(((done - due) * 1000.0) as f32);
            scales.push(scale);
        }
        // Who comes late misses a frame.
        next += tick * ((done - due) / tick).ceil().max(1.0);
    }
    let count = times.len();
    times.sort_by(f32::total_cmp);
    scales.sort_by(f32::total_cmp);
    let at = |values: &[f32], share: f32| values[((values.len() - 1) as f32 * share) as usize];
    println!(
        "from {:2.0} % {:10.1} {:10.1} {:18.1} {:7.1} {:14.1} % {:7.2} {:7.2}",
        share * 100.0,
        count as f64 / SECONDS,
        at(&times, 0.5),
        at(&times, 0.95),
        at(&times, 1.0),
        times.partition_point(|&time| time < 16.7) as f32 / count as f32 * 100.0,
        at(&scales, 0.5),
        scales[0]
    );
    Ok(())
}

/// Flies the same way once for each hour, because long shadows cost more than short ones.
pub fn hours() -> Result<(), Box<dyn Error>> {
    const FRAMES: usize = 600;
    let scene = crate::shots::scene()?;
    let weather = Definitions::read(Path::new("assets/data"))?.weather;
    let mut renderer = Renderer::for_pictures([1920, 1080], Path::new("assets"), &scene, Quality::High.into())?;
    renderer.wait_for_land(false);
    println!("High at 1920x1080 on {}, in milliseconds", renderer.card());
    println!("{:6} {:>7} {:>18} {:>7}           what costs most in the slowest twentieth", "hour", "usual", "slowest twentieth", "worst");
    for hour in [5.5, 6.0, 6.5, 7.0, 8.0, 10.0, 12.0, 15.0, 17.0, 18.0, 18.5, 19.0, 20.0, 0.0] {
        let mut all: Vec<(f32, Vec<(&str, f32)>)> = Vec::new();
        let mut at_most = (0.0, 0.0);
        for i in 0..FRAMES + 40 {
            let t = i.saturating_sub(40) as f64 / FRAMES as f64;
            let time = 100.0 + i as f64 / 60.0;
            renderer.draw(&Frame {
                camera: camera(&scene.island, t),
                hour,
                time,
                weather: &weather,
                dragons: &[],
                sheep: &[],
                deer: &[],
                trout: &[],
                fires: &[],
                burns: None,
                signs: &[],
                text: &[],
            });
            renderer.wait();
            if i >= 40 {
                let times = renderer.last_times().to_vec();
                let sum = times.iter().map(|time| time.1).sum();
                if sum > at_most.0 {
                    at_most = (sum, t);
                }
                all.push((sum, times));
            }
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let slow = &all[FRAMES * 19 / 20..];
        let mut passes: Vec<(&str, f32)> =
            (0..slow[0].1.len()).map(|i| (slow[0].1[i].0, slow.iter().map(|one| one.1[i].1).sum::<f32>() / slow.len() as f32)).collect();
        passes.sort_by(|a, b| b.1.total_cmp(&a.1));
        let most: Vec<String> = passes[..3].iter().map(|(name, time)| format!("{name} {time:.2}")).collect();
        println!(
            "{hour:6.1} {:7.2} {:18.2} {:7.2} at {:2.0} %   {}",
            all[FRAMES / 2].0,
            slow[0].0,
            at_most.0,
            at_most.1 * 100.0,
            most.join(", ")
        );
    }
    Ok(())
}

pub fn measure() -> Result<(), Box<dyn Error>> {
    let scene = crate::shots::scene()?;
    let weather = Definitions::read(Path::new("assets/data"))?.weather;
    for quality in [Quality::High, Quality::Medium, Quality::Low] {
        let mut renderer = Renderer::for_pictures([1920, 1080], Path::new("assets"), &scene, quality.into())?;
        renderer.wait_for_land(false);
        let mut passes: Vec<(&str, Vec<f32>)> = Vec::new();
        let (mut wholes, mut works) = (Vec::new(), Vec::new());
        let mut worst = (0.0, 0.0);
        // The first frames only warm up.
        for i in 0..FRAMES + 60 {
            let t = i.saturating_sub(60) as f64 / FRAMES as f64;
            let start = Instant::now();
            let time = 100.0 + i as f64 / 60.0;
            renderer.draw(&Frame {
                camera: camera(&scene.island, t),
                hour: 10.0,
                time,
                weather: &weather,
                dragons: &[],
                sheep: &[],
                deer: &[],
                trout: &[],
                fires: &[],
                burns: None,
                signs: &[],
                text: &[],
            });
            let work = start.elapsed().as_secs_f32() * 1000.0;
            renderer.wait();
            if i < 60 {
                continue;
            }
            works.push(work);
            let times = renderer.last_times();
            let whole = times.iter().map(|time| time.1).sum::<f32>();
            wholes.push(whole);
            if whole > worst.0 {
                worst = (whole, t);
            }
            for (j, &(name, time)) in times.iter().enumerate() {
                if passes.len() <= j {
                    passes.push((name, Vec::new()));
                }
                passes[j].1.push(time);
            }
        }
        let share = |values: &mut Vec<f32>, share: f32| {
            values.sort_by(f32::total_cmp);
            values[((values.len() - 1) as f32 * share) as usize]
        };
        println!("\n{quality:?} at 1920x1080 on {}, {FRAMES} frames, in milliseconds", renderer.card());
        println!("{:16} {:>7} {:>7}", "", "usual", "slowest twentieth");
        for (name, values) in &mut passes {
            println!("{name:16} {:7.2} {:7.2}", share(values, 0.5), share(values, 0.95));
        }
        println!(
            "{:16} {:7.2} {:7.2}   worst {:.2} at {:.0} % of the way",
            "all",
            share(&mut wholes, 0.5),
            share(&mut wholes, 0.95),
            worst.0,
            worst.1 * 100.0
        );
        println!("{:16} {:7.2} {:7.2}", "processor", share(&mut works, 0.5), share(&mut works, 0.95));
        let (names, held) = renderer.memory();
        let mb = |bytes: u64| bytes as f64 / 1e6;
        let largest: Vec<String> = names.iter().take(12).map(|(name, bytes)| format!("{name} {:.0}", mb(*bytes))).collect();
        println!("On the card {:.0} MB, held by the driver {:.0} MB", mb(names.iter().map(|one| one.1).sum()), mb(held));
        println!("  most of it: {}", largest.join(", "));
        println!("In memory {:.0} MB", ram().map_or(0.0, mb));
    }
    Ok(())
}

/// Flies over all land from west to east, faster than any dragon, and tells what is in memory on the way. The land
/// has to come in time, so this runs at 60 frames per second.
pub fn across() -> Result<(), Box<dyn Error>> {
    const PARTS: usize = 12;
    const FAST: f64 = 250.0;
    let scene = crate::shots::scene()?;
    let weather = Definitions::read(Path::new("assets/data"))?.weather;
    let ends = |at: world::tile::At| [f64::from(at.corner()[0]), f64::from(at.corner()[0] + at.side())];
    let all = scene.island.tiles.known().iter().filter(|known| known.at.scale == 0).map(|known| ends(known.at));
    let [west, east] = all.fold([f64::MAX, f64::MIN], |[west, east], [from, to]| [west.min(from), east.max(to)]);
    let mut renderer = Renderer::for_pictures([1920, 1080], Path::new("assets"), &scene, Quality::High.into())?;
    renderer.wait_for_land(false);
    println!("High at 1920x1080 on {}, {:.0} km at {FAST} m/s", renderer.card(), (east - west) / 1000.0);
    println!("{:>8} {:>8} {:>8} {:>16} {:>14} {:>14}", "metres", "card MB", "RAM MB", "trees and rocks", "picture ms", "processor ms");
    let frames = ((east - west) / FAST * 60.0) as usize;
    let begin = Instant::now();
    let mut up = 200.0;
    for part in 0..PARTS {
        let (mut pictures, mut works) = (0.0f32, 0.0f32);
        let mut x = west;
        for i in part * frames / PARTS..(part + 1) * frames / PARTS {
            x = west + i as f64 / 60.0 * FAST;
            // Softly over hills, and looking a little down.
            let ground = [0.0, 200.0, 400.0].map(|ahead| scene.island.height(x + ahead, 600.0));
            up += (f64::from(ground.into_iter().fold(0.0, f32::max)) + 120.0 - up) * 0.02;
            let start = Instant::now();
            renderer.draw(&Frame {
                camera: Camera { eye: DVec3::new(x, up, 600.0), yaw: FRAC_PI_2, pitch: -0.15, roll: 0.0, view: Camera::VIEW },
                hour: 10.0,
                time: 100.0 + i as f64 / 60.0,
                weather: &weather,
                dragons: &[],
                sheep: &[],
                deer: &[],
                trout: &[],
                fires: &[],
                burns: None,
                signs: &[],
                text: &[],
            });
            if i > 30 {
                works = works.max(start.elapsed().as_secs_f32() * 1000.0);
                pictures = pictures.max(renderer.last_times().iter().map(|time| time.1).sum());
            }
            std::thread::sleep(Duration::from_secs_f64(i as f64 / 60.0).saturating_sub(begin.elapsed()));
        }
        renderer.wait();
        let [(_, [wanted, there]), ..] = renderer.room();
        let (names, _) = renderer.memory();
        let mb = |bytes: u64| bytes as f64 / 1e6;
        println!(
            "{x:8.0} {:8.0} {:8.0} {:>16} {pictures:14.1} {works:14.1}",
            mb(names.iter().map(|one| one.1).sum()),
            ram().map_or(0.0, mb),
            format!("{there} of {wanted}"),
        );
    }
    let largest: Vec<String> =
        renderer.memory().0.iter().take(14).map(|(name, bytes)| format!("{name} {:.0}", *bytes as f64 / 1e6)).collect();
    println!("  most of it: {}", largest.join(", "));
    let (tiles, bytes, loaded) = scene.island.tiles.count();
    println!("  {tiles} tiles with {:.0} MB in memory, {loaded} loaded on the way", bytes as f64 / 1e6);
    Ok(())
}

/// Bytes of memory that this program uses now, if the system says so.
fn ram() -> Option<u64> {
    let digits = |text: &str| text.chars().filter(char::is_ascii_digit).collect::<String>().parse::<u64>().ok();
    if let Ok(text) = std::fs::read_to_string("/proc/self/status") {
        return digits(text.lines().find(|line| line.starts_with("VmRSS"))?).map(|kb| kb * 1024);
    }
    let filter = format!("pid eq {}", std::process::id());
    let out = Command::new("tasklist").args(["/fo", "csv", "/nh", "/fi", &filter]).output().ok()?;
    digits(String::from_utf8_lossy(&out.stdout).trim().rsplit("\",\"").next()?).map(|kb| kb * 1024)
}
