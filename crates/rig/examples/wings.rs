//! Measures how far the drawn wings go into ground, cliffs and water while a dragon flies low, turns there and
//! follows cliffs, all over the island. It also says how far it leans over, and how fast it slides to the side.
//!
//! cargo run --release -p rig --example wings [kind]

use std::path::Path;
use std::time::Instant;

use dragon_core::TICK;
use dragon_core::glam::{DVec3, Quat, Vec3, Vec3A};
use flight::anatomy::{ADULT, HATCHLING};
use flight::pilot::unit;
use flight::{Anatomy, Dragon, Mode, Poses, Steer};
use rig::{Figure, Motion, Rig};
use world::island::Island;
use world::skin::Skin;
use world::trunks::Trunks;

#[path = "../../sim/src/place.rs"]
#[allow(dead_code)]
mod place;

/// The bones of the right wing whose ends show how far it reaches, and those ends in the model at rest.
const ENDS: [(&str, Vec3A); 13] = [
    ("wing_forearm", Vec3A::new(1.450, 2.920, 0.420)),
    ("wing_hand", Vec3A::new(3.050, 3.500, -0.720)),
    ("wing_f1_02", Vec3A::new(3.210, 3.620, 0.852)),
    ("wing_f1_03", Vec3A::new(3.300, 3.437, 2.183)),
    ("wing_f1_03", Vec3A::new(3.210, 2.920, 3.550)),
    ("wing_f2_03", Vec3A::new(4.601, 3.752, 2.003)),
    ("wing_f2_03", Vec3A::new(5.010, 3.170, 3.420)),
    ("wing_f3_02", Vec3A::new(4.404, 4.109, 0.315)),
    ("wing_f3_03", Vec3A::new(5.628, 4.057, 1.259)),
    ("wing_f3_03", Vec3A::new(6.480, 3.490, 2.580)),
    ("wing_f4_02", Vec3A::new(4.761, 4.311, -0.508)),
    ("wing_f4_03", Vec3A::new(6.217, 4.348, 0.201)),
    ("wing_f4_03", Vec3A::new(7.380, 3.870, 1.420)),
];

/// Metres from a point in rock, ground or water to the open air, and 0 for one that is there.
fn deep(island: &Island, p: DVec3) -> f32 {
    if island.in_cave(p) {
        return 0.0;
    }
    let (height, water) = island.height_and_water(p.x, p.z);
    let mut ground = (f64::from(height) - p.y) as f32 * island.normal(p.x, p.z).y;
    if ground > 0.5 {
        // In a cliff the shortest way out is to the side.
        let out = |far: f64| {
            (0..12).any(|k| {
                let (sin, cos) = (f64::from(k) * std::f64::consts::TAU / 12.0).sin_cos();
                f64::from(island.height(p.x + far * cos, p.z + far * sin)) < p.y
            })
        };
        ground = (1..40).map(|i| 0.5 * f64::from(i)).find(|&far| out(far)).map_or(ground, |far| ground.min(far as f32));
    }
    let wet = water.map_or(0.0, |level| (f64::from(level) - p.y) as f32);
    let crags = island.crags_at(p.x, p.z).filter(|(_, [low, high])| p.y > low.y && p.y < high.y).map(|(crag, _)| -crag.rock(p));
    crags.fold(ground.max(wet), f32::max).max(0.0)
}

#[derive(Clone, Copy, Default)]
struct Sums {
    ticks: usize,
    /// Those in which a wing is deeper than a hand's width, and the sum and the most of how deep, in sizes.
    cuts: usize,
    sum: f32,
    most: f32,
    /// Ticks in which it leans more than 50 degrees, the most, and those in which it slides sideways.
    leans: usize,
    lean: f32,
    slides: usize,
    slide: f32,
    /// Bumps into something.
    hits: usize,
    /// Ticks in which it tumbles, and those of them in which a wing is that deep. The numbers above leave them out.
    limp: usize,
    dug: usize,
    /// How far the wings are open on average.
    open: f32,
    micros: f64,
}

impl Sums {
    fn add(self, other: Self) -> Self {
        Self {
            ticks: self.ticks + other.ticks,
            cuts: self.cuts + other.cuts,
            sum: self.sum + other.sum,
            most: self.most.max(other.most),
            leans: self.leans + other.leans,
            lean: self.lean.max(other.lean),
            slides: self.slides + other.slides,
            slide: self.slide.max(other.slide),
            hits: self.hits + other.hits,
            limp: self.limp + other.limp,
            dug: self.dug + other.dug,
            open: self.open + other.open,
            micros: self.micros + other.micros,
        }
    }
}

/// Where a trial begins, which way it flies, and what it is told after so many seconds.
struct Trial {
    at: DVec3,
    way: Vec3,
    steer: Box<dyn Fn(f32) -> Steer + Sync + Send>,
    seconds: f32,
}

const KINDS: [&str; 7] = ["low turns", "cliffs", "crags", "hover sides", "flight sides", "landing", "anywhere"];

fn part(i: usize, x: f64) -> f64 {
    (i as f64 * x + 0.37).fract()
}

fn turned(way: Vec3, yaw: f32) -> Vec3 {
    Quat::from_rotation_y(yaw) * way
}

fn trial(island: &Island, anatomy: &Anatomy, kind: &str, i: usize) -> Option<Trial> {
    let size = f64::from(anatomy.size);
    let somewhere = |k: usize| {
        let k = i * 997 + k;
        DVec3::new((part(k, 0.732_050_8) - 0.5) * 6400.0, 0.0, (part(k, 0.549_700_4) - 0.5) * 6400.0)
    };
    let height = |p: DVec3| f64::from(island.height(p.x, p.z));
    let over = |p: DVec3| height(p).max(island.water(p.x, p.z).map_or(f64::MIN, f64::from));
    let yaw = part(i, 0.618_034) as f32 * std::f32::consts::TAU;
    let way = turned(Vec3::NEG_Z, yaw);
    let luck = part(i, 0.414_214) as f32;
    let slow = anatomy.size.sqrt();
    Some(match kind {
        "low turns" => {
            let at = (0..400).map(somewhere).find(|p| height(*p) > 2.0 && island.normal(p.x, p.z).y > 0.93)?;
            let long = 1.5 + 1.5 * luck;
            // Down to the ground, and around again and again.
            let steer = move |t: f32| {
                let turns = (t / (long * slow)) as usize;
                let yaw = (1..=turns)
                    .map(|k| if (i + k).is_multiple_of(3) { -1.0 } else { 1.0 } * (1.4 + 1.5 * part(i + 31 * k, 0.732) as f32))
                    .sum();
                Steer { aim: (turned(way, yaw) - Vec3::Y * 0.12).normalize(), ahead: 1.0, burst: i.is_multiple_of(4), ..Default::default() }
            };
            Trial { at: at.with_y(over(at) + 7.0 * size), way, steer: Box::new(steer), seconds: 14.0 }
        }
        "cliffs" => {
            // Where the ground rises by more than it is far.
            let wall = |p: &DVec3| {
                let up = island.normal(p.x, p.z).with_y(0.0).normalize_or_zero().as_dvec3() * -14.0;
                height(*p + up) - height(*p - up) > 45.0
            };
            let foot = (0..60000).map(somewhere).find(wall)?;
            let out = island.normal(foot.x, foot.z).with_y(0.0).normalize();
            let side = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
            let along = out.cross(Vec3::Y) * side;
            // Along the cliff, and a little towards it. As it bends, the player follows.
            let into = 0.05 + 0.25 * luck;
            let aim = (along - out * into).normalize();
            let at = foot + (out * (5.0 + 4.0 * luck) * anatomy.size).as_dvec3();
            let steer = move |_| Steer { aim, ahead: 1.0, ..Default::default() };
            Trial { at: at.with_y(height(foot).max(over(at) + 6.0 * size)), way: along, steer: Box::new(steer), seconds: 7.0 }
        }
        "crags" => {
            let tall: Vec<_> = island.info.crags.iter().filter(|crag| crag.top - crag.foot > 5.0).collect();
            let crag = tall.get(i % tall.len().max(1))?;
            let [low, high] = crag.bounds();
            let middle = low.lerp(high, 0.5);
            let reach = 0.5 * (high.x - low.x).max(high.z - low.z) + f64::from(4.0 + 3.0 * luck) * size;
            let at = middle - (way * reach as f32).as_dvec3();
            let at = at.with_y((f64::from(crag.top) - 3.0 * size).max(over(at) + 4.0 * size));
            // Around it, always with the rock at its side.
            let steer = move |t: f32| {
                let turn = t * 0.16 * (110.0 / reach) as f32;
                Steer { aim: turned(turned(way, 1.35), -turn), ahead: 0.8, ..Default::default() }
            };
            Trial { at, way: turned(way, 1.57), steer: Box::new(steer), seconds: 7.0 }
        }
        "hover sides" => {
            let at = (0..400).map(somewhere).find(|p| height(*p) > 2.0)?;
            let steer = move |t: f32| {
                let side = [0.0, 1.0, 0.0, -1.0][(t / (2.0 * slow)) as usize % 4];
                Steer { aim: way, walk: way.cross(Vec3::Y) * side, ..Default::default() }
            };
            Trial { at: at.with_y(over(at) + 40.0 * size), way, steer: Box::new(steer), seconds: 14.0 }
        }
        "flight sides" => {
            let at = (0..400).map(somewhere).find(|p| height(*p) > 2.0)?;
            let steer = move |t: f32| {
                let k = (t / (2.0 * slow)) as usize;
                let side = [0.0, 1.0, 0.0, -1.0][k % 4];
                Steer { aim: way, walk: way.cross(Vec3::Y) * side, ahead: f32::from(k % 8 < 4), ..Default::default() }
            };
            Trial { at: at.with_y(over(at) + 60.0 * size), way, steer: Box::new(steer), seconds: 14.0 }
        }
        "landing" => {
            let at = (0..400).map(somewhere).find(|p| height(*p) > 2.0 && island.normal(p.x, p.z).y > 0.8)?;
            let steer = move |t: f32| Steer { aim: way, ahead: f32::from(t < 1.5), up: -f32::from(t > 1.0), ..Default::default() };
            Trial { at: at.with_y(over(at) + 9.0 * size), way, steer: Box::new(steer), seconds: 12.0 }
        }
        _ => {
            let at = somewhere(1);
            let steer = move |t: f32| {
                let k = (t / (3.0 * slow)) as usize;
                let yaw = (0..k).map(|k| 4.0 * part(i + 17 * k, 0.732) as f32 - 2.0).sum();
                let aim = turned(way, yaw) + Vec3::Y * (0.9 * part(i + 7 * k, 0.55) as f32 - 0.6);
                Steer { aim: aim.normalize(), ahead: 1.0, burst: k.is_multiple_of(5), ..Default::default() }
            };
            Trial { at: at.with_y(over(at) + 12.0 * size), way, steer: Box::new(steer), seconds: 25.0 }
        }
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let only = std::env::args().nth(1);
    let island = std::sync::Arc::new(Island::load(Path::new("assets/island"))?);
    let trunks = Trunks::new(&island, &world::nature::Nature::read(Path::new("assets/data"))?);
    let poses: Poses = Poses::new(&defs::Definitions::read(std::path::Path::new("assets/data"))?);
    let skin = Skin::load("assets/models/dragon.skin")?;
    let rig = Rig::new(&skin.bones)?;
    let find = |name: String| skin.bones.iter().position(|bone| bone.name == name).expect("a bone of the wing");
    let ends: Vec<(usize, Vec3A)> = ["R", "L"]
        .iter()
        .flat_map(|side| {
            ENDS.map(|(name, at)| (find(format!("{name}.{side}")), if *side == "R" { at } else { at * Vec3A::new(-1.0, 1.0, 1.0) }))
        })
        .collect();
    println!("{:>13} {:>6} | in rock: ticks  mean  most | lean > 50°  most | slides  most | hits | limp  in rock | open | µs", "", "kg");
    for kind in KINDS.iter().filter(|kind| only.as_ref().is_none_or(|only| kind.contains(only.as_str()))) {
        for mass in [HATCHLING, 0.5 * ADULT, ADULT] {
            let anatomy = Anatomy::new(mass);
            let one = |i: usize| -> Option<Sums> {
                let trial = trial(&island, &anatomy, kind, i)?;
                let unit = unit(&anatomy);
                let speed = if *kind == "hover sides" { 0.0 } else { 7.5 };
                let turn = Quat::from_rotation_y((-trial.way.x).atan2(-trial.way.z));
                let mut dragon = Dragon::flying(trial.at, trial.way * (speed * unit), turn);
                let mut motion = Motion::default();
                let mut sums = Sums::default();
                for tick in 0..(trial.seconds * anatomy.size.sqrt() * 60.0) as usize {
                    let t = tick as f32 * TICK as f32;
                    let goal = (trial.steer)(t).goal(&dragon, &anatomy, &poses.feel);
                    let caved = island.in_cave(dragon.position);
                    let place = place::Place { island: &island, trunks: &trunks, at: dragon.position, caved };
                    let from = Instant::now();
                    dragon.soar(&anatomy, &poses, &place, &goal);
                    sums.micros += from.elapsed().as_secs_f64() * 1e6;
                    let pose = dragon.pose();
                    let bones = rig.bones(&anatomy, &Figure::default(), &pose, &mut motion, TICK as f32);
                    if dragon.mode != Mode::Air {
                        if *kind == "landing" {
                            break;
                        }
                        continue;
                    }
                    // The first moments belong to the way it was put there.
                    if t < 0.8 * anatomy.size.sqrt() {
                        continue;
                    }
                    sums.hits += usize::from(dragon.hit > 0.3 * unit);
                    let into = ends.iter().map(|&(bone, at)| {
                        let young = Vec3A::from(skin.bones[bone].young - skin.bones[bone].at) * anatomy.young();
                        deep(&island, dragon.position + Vec3::from(bones[bone].transform_point3a(at + young)).as_dvec3())
                    });
                    let into = into.fold(0.0, f32::max) / anatomy.size;
                    if dragon.crash.tumbles() {
                        sums.limp += 1;
                        sums.dug += usize::from(into > 0.08);
                        continue;
                    }
                    sums.ticks += 1;
                    sums.open += 0.5 * (dragon.open[0] + dragon.open[1]);
                    if into > 0.08 {
                        sums.cuts += 1;
                        sums.sum += into;
                        sums.most = sums.most.max(into);
                    }
                    let lean = (dragon.turn * Vec3::X).y.clamp(-1.0, 1.0).asin().abs().to_degrees();
                    sums.leans += usize::from(lean > 50.0);
                    sums.lean = sums.lean.max(lean);
                    let nose = dragon.ahead().with_y(0.0).normalize_or_zero();
                    let slide = dragon.velocity.with_y(0.0).dot(nose.cross(Vec3::Y)).abs() / unit;
                    sums.slides += usize::from(slide > 1.0);
                    sums.slide = sums.slide.max(slide);
                }
                Some(sums)
            };
            const THREADS: usize = 24;
            let sums = std::thread::scope(|s| {
                let one = &one;
                let threads: Vec<_> = (0..THREADS)
                    .map(|k| s.spawn(move || (k..96).step_by(THREADS).filter_map(one).fold(Sums::default(), Sums::add)))
                    .collect();
                threads.into_iter().map(|thread| thread.join().unwrap()).fold(Sums::default(), Sums::add)
            });
            let share = |x: usize| 100.0 * x as f32 / sums.ticks.max(1) as f32;
            println!(
                "{kind:>13} {mass:>6.0} | {:>13.1}% {:>5.2} {:>5.2} | {:>8.1}% {:>5.0}° | {:>5.1}% {:>5.2} | {:>4} | {:>4.1}% {:>6.1}% | {:.2} | {:.1}",
                share(sums.cuts),
                sums.sum / sums.cuts.max(1) as f32,
                sums.most,
                share(sums.leans),
                sums.lean,
                share(sums.slides),
                sums.slide,
                sums.hits,
                100.0 * sums.limp as f32 / (sums.ticks + sums.limp).max(1) as f32,
                100.0 * sums.dug as f32 / sums.limp.max(1) as f32,
                sums.open / sums.ticks.max(1) as f32,
                sums.micros / (sums.ticks + sums.limp).max(1) as f64,
            );
        }
    }
    Ok(())
}
