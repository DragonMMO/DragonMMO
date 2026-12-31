//! Sheets of pictures of a dragon that walks, leaps, flies and lands, by the real simulation.

use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use dragon_core::PlayerId;
use flight::{Anatomy, Mind, Poses, Style};
use glam::{DVec3, Quat, Vec3};
use protocol::{Command, Order, Steer};
use render::{Camera, Frame, Renderer};
use rig::{Motion, Rig};
use sim::{Land, Reflexes, Simulation};
use world::island::Island;
use world::skin::Skin;
use world::trunks::Trunks;
use world::wind::Weather;

use crate::{picture, shots};

const ME: PlayerId = PlayerId(1);
const SIZE: [u32; 2] = [560, 400];
const ACROSS: usize = 4;
const DOWN: usize = 3;

/// What a dragon does for how many seconds. Seconds are those of a dragon of the size of the model.
struct Scene {
    name: &'static str,
    place: &'static str,
    /// Metres above the ground, for a dragon of the size of the model.
    high: f64,
    /// Seconds before the first picture.
    before: f32,
    /// Seconds from the first picture to the last one.
    long: f32,
    /// Where the camera is: degrees to the right of straight ahead, degrees up, and sizes away.
    camera: [f32; 3],
    /// What it is told after so many seconds.
    steer: fn(f32) -> Steer,
}

const NORTH: Vec3 = Vec3::NEG_Z;

fn ground(walk: Vec3, burst: bool, up: f32) -> Steer {
    Steer { aim: NORTH, walk, ahead: 1.0, up, burst }
}

fn air(aim: Vec3, ahead: f32, up: f32, burst: bool) -> Steer {
    Steer { aim, walk: Vec3::ZERO, ahead, up, burst }
}

const SCENES: &[Scene] = &[
    Scene {
        name: "stand",
        place: "meadow",
        high: 0.0,
        before: 2.0,
        long: 6.0,
        camera: [50.0, 12.0, 11.0],
        steer: |_| ground(Vec3::ZERO, false, 0.0),
    },
    // The camera looks at its head.
    Scene {
        name: "face",
        place: "meadow",
        high: 0.0,
        before: 2.0,
        long: 9.0,
        camera: [35.0, 12.0, 4.5],
        steer: |_| ground(Vec3::ZERO, false, 0.0),
    },
    Scene {
        name: "walk",
        place: "meadow",
        high: 0.0,
        before: 3.0,
        long: 2.2,
        camera: [80.0, 8.0, 11.0],
        steer: |_| ground(NORTH * 0.4, false, 0.0),
    },
    Scene {
        name: "trot",
        place: "meadow",
        high: 0.0,
        before: 3.0,
        long: 1.2,
        camera: [80.0, 8.0, 11.0],
        steer: |_| ground(NORTH, false, 0.0),
    },
    Scene {
        name: "run",
        place: "meadow",
        high: 0.0,
        before: 4.0,
        long: 1.0,
        camera: [80.0, 8.0, 11.0],
        steer: |_| ground(NORTH, true, 0.0),
    },
    Scene {
        name: "leap",
        place: "meadow",
        high: 0.0,
        before: 2.0,
        long: 4.0,
        camera: [70.0, 5.0, 17.0],
        steer: |t| ground(Vec3::ZERO, true, f32::from(t > 2.0)),
    },
    Scene {
        name: "start",
        place: "meadow",
        high: 0.0,
        before: 3.8,
        long: 4.0,
        camera: [70.0, 5.0, 17.0],
        steer: |t| ground(NORTH, true, f32::from(t > 4.0)),
    },
    Scene {
        name: "flap",
        place: "cliffs",
        high: 250.0,
        before: 4.0,
        long: 1.4,
        camera: [60.0, 12.0, 15.0],
        steer: |_| air(NORTH, 1.0, 1.0, true),
    },
    Scene {
        name: "side",
        place: "cliffs",
        high: 250.0,
        before: 4.0,
        long: 1.15,
        camera: [90.0, 2.0, 24.0],
        steer: |_| air(NORTH, 1.0, 1.0, true),
    },
    Scene {
        name: "front",
        place: "cliffs",
        high: 250.0,
        before: 4.0,
        long: 1.15,
        camera: [0.0, 3.0, 24.0],
        steer: |_| air(NORTH, 1.0, 1.0, true),
    },
    Scene {
        name: "top",
        place: "cliffs",
        high: 250.0,
        before: 4.0,
        long: 1.15,
        camera: [90.0, 88.0, 24.0],
        steer: |_| air(NORTH, 1.0, 1.0, true),
    },
    Scene {
        name: "glide",
        place: "cliffs",
        high: 250.0,
        before: 5.0,
        long: 4.0,
        camera: [140.0, 15.0, 15.0],
        steer: |_| air(NORTH, 0.0, 0.0, false),
    },
    Scene {
        name: "below",
        place: "cliffs",
        high: 250.0,
        before: 5.0,
        long: 2.0,
        camera: [150.0, -35.0, 14.0],
        steer: |_| air(NORTH, 0.0, 0.0, false),
    },
    Scene {
        name: "turn",
        place: "cliffs",
        high: 250.0,
        before: 4.0,
        long: 6.0,
        camera: [180.0, 15.0, 17.0],
        steer: |t| air(if t < 4.5 { NORTH } else { Vec3::Z }, 0.0, 0.0, false),
    },
    Scene {
        name: "dive",
        place: "cliffs",
        high: 400.0,
        before: 3.8,
        long: 6.6,
        camera: [100.0, 5.0, 17.0],
        steer: |t| air(if (4.0..8.0).contains(&t) { Vec3::new(0.0, -0.9, -0.5) } else { NORTH }, 0.0, 0.0, false),
    },
    // Around a corner into the dive with all its strength, and up again.
    Scene {
        name: "carve",
        place: "cliffs",
        high: 400.0,
        before: 3.8,
        long: 8.4,
        camera: [140.0, 12.0, 17.0],
        steer: |t| match t {
            ..4.0 => air(NORTH, 0.0, 0.0, false),
            4.0..8.0 => air(Vec3::new(-0.6, -0.8, 0.3), 1.0, 0.0, true),
            _ => air(Vec3::NEG_X, 0.0, 1.0, false),
        },
    },
    // The same dive as the player sees it.
    Scene {
        name: "swoop",
        place: "cliffs",
        high: 400.0,
        before: 3.8,
        long: 6.6,
        camera: [170.0, 25.0, 13.0],
        steer: |t| air(if (4.0..8.0).contains(&t) { Vec3::new(0.0, -0.9, -0.5) } else { NORTH }, 0.0, 0.0, false),
    },
    Scene {
        name: "land",
        place: "meadow",
        high: 7.0,
        before: 1.6,
        long: 5.5,
        camera: [70.0, 6.0, 17.0],
        steer: |_| air(NORTH, 0.0, -1.0, false),
    },
    Scene {
        name: "swim",
        place: "lake",
        high: 0.5,
        before: 5.0,
        long: 3.0,
        camera: [70.0, 12.0, 13.0],
        steer: |_| ground(NORTH, false, -1.0),
    },
];

/// The nearest place that is deeper than so many metres.
fn deep(island: &Island, from: DVec3, metres: f32) -> Option<DVec3> {
    (0..4000)
        .map(|i| from + DVec3::new((f64::from(i) * 0.3).cos(), 0.0, (f64::from(i) * 0.3).sin()) * f64::from(i) * 0.1)
        .find(|p| island.water(p.x, p.z).is_some_and(|level| level - island.height(p.x, p.z) > metres))
}

pub fn make(folder: &Path, mass: f32, names: &[String]) -> Result<(), Box<dyn Error>> {
    let scene = shots::scene()?;
    let weather: Weather = world::read_text("assets/data/weather.ron")?;
    let skin = Skin::load("assets/models/dragon.skin")?;
    let rig = Rig::new(&skin.bones)?;
    let mind = Reflexes(Arc::new(Mind::load("assets/data/flight.mind")?));
    let poses = world::read_text::<Poses>("assets/data/poses.ron")?.check()?;
    let flocks: sim::Flocks = world::read_text("assets/data/sheep.ron")?;
    // The word "reflexes" among the scenes films the other way to fly.
    let style = if names.iter().any(|name| name == "reflexes") { Style::Reflexes } else { Style::Poses };
    let names: Vec<_> = names.iter().filter(|name| *name != "reflexes").collect();
    let mut renderer = Renderer::for_pictures(SIZE, Path::new("assets"), &scene, render::Quality::High.into())?;
    let anatomy = Anatomy::new(mass);
    let slow = anatomy.size.sqrt();
    for scene_now in SCENES.iter().filter(|scene| names.is_empty() || names.iter().any(|name| *name == scene.name)) {
        let trunks = Arc::new(Trunks::new(&scene.island, &scene.nature));
        let land = Land { island: scene.island.clone(), trunks };
        let start = sim::Start { mass, place: "nest".into() };
        let mut simulation = Simulation::new(land, weather.clone(), mind.clone(), poses.clone(), start, flocks.clone());
        let order = |command| Order { player: ME, command };
        let place = scene.island.place(scene_now.place).ok_or("no such place")?;
        let place = if scene_now.name == "swim" { deep(&scene.island, place, 2.5 * anatomy.size).ok_or("no deep water")? } else { place };
        let floor = scene.island.floor(place + DVec3::Y * 3.0).max(f64::from(scene.island.water(place.x, place.z).unwrap_or(f32::MIN)));
        let at = place.with_y(floor + scene_now.high * f64::from(anatomy.size) + f64::from(anatomy.stand));
        simulation.step(&[order(Command::Join), order(Command::SetStyle(style))]);
        simulation.step(&[order(Command::Steer((scene_now.steer)(0.0)))]);
        simulation.step(&[order(Command::Move(at))]);
        let mut motion = Motion::default();
        let count = ACROSS * DOWN;
        let [width, height] = SIZE.map(|x| x as usize);
        let mut sheet = vec![0u8; width * ACROSS * height * DOWN * 4];
        let ticks = ((scene_now.before + scene_now.long) * slow * 60.0) as usize;
        let first = (scene_now.before * slow * 60.0) as usize;
        let (mut shown, mut middle) = (0, at);
        renderer.cut();
        for tick in 0..=ticks {
            let steer = (scene_now.steer)(tick as f32 / 60.0 / slow);
            simulation.step(&[order(Command::Steer(steer))]);
            let snapshot = simulation.snapshot();
            let dragon = snapshot.of(ME).ok_or("the dragon is gone")?;
            let pose = &dragon.pose;
            let bones = rig.bones(&anatomy, false, pose, &mut motion, 1.0 / 60.0);
            if tick + 40 < first {
                middle = pose.position;
                continue;
            }
            middle = middle.lerp(pose.position + dragon.velocity.as_dvec3() / 60.0, 0.2) + dragon.velocity.as_dvec3() / 60.0 * 0.8;
            let [right, up, far] = scene_now.camera;
            let way = Quat::from_rotation_y(-right.to_radians()) * Quat::from_rotation_x(up.to_radians()) * NORTH;
            let seen = if scene_now.name == "face" {
                let (skull, moved) = skin.bones.iter().zip(&bones).find(|(bone, _)| bone.name == "head").ok_or("no head")?;
                pose.position + moved.transform_point3(skull.at.lerp(skull.young, anatomy.young())).as_dvec3()
            } else {
                middle
            };
            let mut eye = seen + (way * far * anatomy.size).as_dvec3();
            eye.y = eye.y.max(scene.island.floor(eye + DVec3::Y * 5.0) + 0.4 * f64::from(anatomy.size));
            let look = (seen - eye).as_vec3().normalize();
            let camera = Camera { eye, yaw: look.x.atan2(-look.z), pitch: look.y.asin(), roll: 0.0, view: 0.7 };
            let dragons = [render::Animal { id: 1, at: pose.position, young: anatomy.young(), female: false, bones }];
            renderer.draw(&Frame {
                camera,
                hour: snapshot.hour,
                time: snapshot.time,
                weather: &weather,
                dragons: &dragons,
                sheep: &[],
                text: &[],
            });
            if tick >= first && shown < count && tick - first >= shown * (ticks - first) / (count - 1) {
                let (_, pixels) = renderer.picture();
                let (left, top) = (shown % ACROSS * width, shown / ACROSS * height);
                for (y, row) in pixels.chunks_exact(width * 4).enumerate() {
                    let from = ((top + y) * width * ACROSS + left) * 4;
                    sheet[from..from + width * 4].copy_from_slice(row);
                }
                shown += 1;
            }
            if tick % 30 == 0 && tick >= first {
                let v = dragon.velocity;
                println!(
                    "  {:5.2} s {:?} {:5.1} m/s, {:+.1} up, pitch {:3.0}, feet {:?}",
                    tick as f32 / 60.0,
                    pose.mode,
                    v.length(),
                    v.y,
                    pose.ahead().y.asin().to_degrees(),
                    pose.feet.map(|foot| foot.down as u8)
                );
            }
        }
        let path = folder.join(format!("{}_{mass}.png", scene_now.name));
        picture::write(&path, width * ACROSS, height * DOWN, 4, &sheet)?;
        println!("{}", path.display());
    }
    Ok(())
}
