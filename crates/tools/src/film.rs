//! Sheets of pictures of a dragon that walks, leaps, flies and lands, by the real simulation.

use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use defs::{Definitions, FireBreath, NewDragon};
use dragon_core::{EntityId, PlayerId};
use flight::{Anatomy, Mind, Style};
use glam::{Affine3A, DVec3, Quat, Vec3, Vec3A};
use protocol::sheep::Kind;
use protocol::{Command, Order, Snapshot, Steer};
use render::{Camera, Fate, Frame, Renderer};
use rig::{Figure, Motion, Rig};
use sim::breath::Jets;
use sim::splash::Met;
use sim::{Land, Reflexes, Simulation};
use world::burns::Burns;
use world::island::Island;
use world::skin::Skin;
use world::trunks::Trunks;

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
    /// From when to when it breathes fire, and the hour of the day.
    fire: Option<[f32; 2]>,
    /// It goes for a sheep.
    hunt: Option<Hunt>,
    /// It is thirsty, stands so many sizes away from the water, and drinks from this second on.
    drink: Option<[f32; 2]>,
    /// It flies into something. All seconds of the scene count from there, and it wants to fly on level after that.
    strikes: bool,
    /// It starts so many sizes in front of a steep face of rock, and so many aside. North is the way there then.
    wall: Option<[f32; 2]>,
    hour: f32,
}

/// For a scene with a hunt, all seconds of the scene count from the catch. The dragon comes from the south.
#[derive(Clone, Copy)]
struct Hunt {
    /// Sizes from the middle of the flock.
    away: f32,
    /// What happens after the catch. Until the first of these, the player holds the key.
    then: &'static [(f32, Command)],
    /// How toasted the sheep are.
    toasted: f32,
    /// Whether the camera looks at the head.
    head: bool,
    /// Whether it looks straight ahead from the catch on, and the camera turns with its head.
    calm: bool,
}

const HUNT: Hunt = Hunt { away: 45.0, then: &[], toasted: 0.0, head: false, calm: false };

const PLAIN: Scene = Scene {
    name: "",
    place: "meadow",
    high: 0.0,
    before: 0.0,
    long: 0.0,
    camera: [0.0; 3],
    steer: |_| ground(Vec3::ZERO, false, 0.0),
    fire: None,
    hunt: None,
    drink: None,
    strikes: false,
    wall: None,
    hour: 10.0,
};

const NORTH: Vec3 = Vec3::NEG_Z;
/// Metres per second into something from which on it counts.
const STRIKES: f32 = 3.0;

fn ground(walk: Vec3, burst: bool, up: f32) -> Steer {
    Steer { aim: NORTH, walk, ahead: 1.0, up, burst }
}

/// It flies at first, so it brakes, and then it stands in the air.
fn stands(t: f32) -> Steer {
    air(NORTH, -f32::from(t < 1.6), 0.0, false)
}

fn air(aim: Vec3, ahead: f32, up: f32, burst: bool) -> Steer {
    Steer { aim, walk: Vec3::ZERO, ahead, up, burst }
}

/// Looks from one side to the other and back in 2.6 s.
fn swings(t: f32) -> Vec3 {
    let turn = 0.8 * ((t - 2.0).max(0.0) * std::f32::consts::TAU / 2.6).sin();
    Quat::from_rotation_y(-turn) * NORTH - 0.05 * Vec3::Y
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
        ..PLAIN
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
        ..PLAIN
    },
    Scene {
        name: "walk",
        place: "meadow",
        high: 0.0,
        before: 3.0,
        long: 2.2,
        camera: [80.0, 8.0, 11.0],
        steer: |_| ground(NORTH * 0.4, false, 0.0),
        ..PLAIN
    },
    Scene {
        name: "trot",
        place: "meadow",
        high: 0.0,
        before: 3.0,
        long: 1.2,
        camera: [80.0, 8.0, 11.0],
        steer: |_| ground(NORTH, false, 0.0),
        ..PLAIN
    },
    Scene {
        name: "run",
        place: "meadow",
        high: 0.0,
        before: 4.0,
        long: 1.0,
        camera: [80.0, 8.0, 11.0],
        steer: |_| ground(NORTH, true, 0.0),
        ..PLAIN
    },
    Scene {
        name: "leap",
        place: "meadow",
        high: 0.0,
        before: 2.0,
        long: 4.0,
        camera: [70.0, 5.0, 17.0],
        steer: |t| ground(Vec3::ZERO, true, f32::from(t > 2.0)),
        ..PLAIN
    },
    Scene {
        name: "start",
        place: "meadow",
        high: 0.0,
        before: 3.8,
        long: 4.0,
        camera: [70.0, 5.0, 17.0],
        steer: |t| ground(NORTH, true, f32::from(t > 4.0)),
        ..PLAIN
    },
    Scene {
        name: "flap",
        place: "cliffs",
        high: 250.0,
        before: 4.0,
        long: 1.4,
        camera: [60.0, 12.0, 15.0],
        steer: |_| air(NORTH, 1.0, 1.0, true),
        ..PLAIN
    },
    Scene {
        name: "side",
        place: "cliffs",
        high: 250.0,
        before: 4.0,
        long: 1.15,
        camera: [90.0, 2.0, 24.0],
        steer: |_| air(NORTH, 1.0, 1.0, true),
        ..PLAIN
    },
    Scene {
        name: "front",
        place: "cliffs",
        high: 250.0,
        before: 4.0,
        long: 1.15,
        camera: [0.0, 3.0, 24.0],
        steer: |_| air(NORTH, 1.0, 1.0, true),
        ..PLAIN
    },
    Scene {
        name: "top",
        place: "cliffs",
        high: 250.0,
        before: 4.0,
        long: 1.15,
        camera: [90.0, 88.0, 24.0],
        steer: |_| air(NORTH, 1.0, 1.0, true),
        ..PLAIN
    },
    Scene {
        name: "glide",
        place: "cliffs",
        high: 250.0,
        before: 5.0,
        long: 4.0,
        camera: [140.0, 15.0, 15.0],
        steer: |_| air(NORTH, 0.0, 0.0, false),
        ..PLAIN
    },
    Scene {
        name: "below",
        place: "cliffs",
        high: 250.0,
        before: 5.0,
        long: 2.0,
        camera: [150.0, -35.0, 14.0],
        steer: |_| air(NORTH, 0.0, 0.0, false),
        ..PLAIN
    },
    // It stands in the air, rises, sinks and goes to the side.
    Scene { name: "hover", place: "cliffs", high: 250.0, before: 9.0, long: 1.3, camera: [60.0, 6.0, 16.0], steer: stands, ..PLAIN },
    Scene {
        name: "rise",
        place: "cliffs",
        high: 250.0,
        before: 9.0,
        long: 3.0,
        camera: [60.0, 6.0, 16.0],
        steer: |t| Steer { up: f32::from(t > 9.2), ..stands(t) },
        ..PLAIN
    },
    Scene {
        name: "sink",
        place: "cliffs",
        high: 250.0,
        before: 9.0,
        long: 4.0,
        camera: [60.0, 6.0, 16.0],
        steer: |t| Steer { up: -f32::from(t > 9.2), ..stands(t) },
        ..PLAIN
    },
    Scene {
        name: "drift",
        place: "cliffs",
        high: 250.0,
        before: 9.0,
        long: 3.0,
        camera: [170.0, 8.0, 16.0],
        steer: |t| Steer { walk: Vec3::X * f32::from(t > 9.2), ..stands(t) },
        ..PLAIN
    },
    // Out of a hover into flight, out of flight into a glide, and with the brakes into a hover.
    Scene {
        name: "go",
        place: "cliffs",
        high: 250.0,
        before: 9.0,
        long: 3.6,
        camera: [70.0, 6.0, 18.0],
        steer: |t| if t > 9.2 { air(NORTH, 1.0, 0.0, false) } else { stands(t) },
        ..PLAIN
    },
    Scene {
        name: "release",
        place: "cliffs",
        high: 250.0,
        before: 5.0,
        long: 5.0,
        camera: [70.0, 6.0, 18.0],
        steer: |t| air(NORTH, f32::from(t < 5.2), 0.0, false),
        ..PLAIN
    },
    Scene {
        name: "halt",
        place: "cliffs",
        high: 250.0,
        before: 5.0,
        long: 3.6,
        camera: [70.0, 6.0, 18.0],
        steer: |t| air(NORTH, if t < 5.2 { 1.0 } else { -1.0 }, 0.0, false),
        ..PLAIN
    },
    Scene {
        name: "turn",
        place: "cliffs",
        high: 250.0,
        before: 4.0,
        long: 6.0,
        camera: [180.0, 15.0, 17.0],
        steer: |t| air(if t < 4.5 { NORTH } else { Vec3::Z }, 1.0, 0.0, false),
        ..PLAIN
    },
    // Sharply around, close to the ground.
    Scene {
        name: "low",
        place: "meadow",
        high: 7.0,
        before: 1.6,
        long: 5.0,
        camera: [180.0, 12.0, 17.0],
        steer: |t| air(Quat::from_rotation_y(1.1 * (t - 1.5).max(0.0)) * NORTH - 0.12 * Vec3::Y, 1.0, 0.0, false),
        ..PLAIN
    },
    // Along the face of the cliffs, and a little towards it.
    Scene {
        name: "cliff",
        place: "cliffs",
        high: 0.0,
        before: 0.8,
        long: 2.8,
        camera: [180.0, 14.0, 19.0],
        steer: |_| air(Vec3::new(0.12, 0.0, -1.0), 1.0, 0.0, false),
        ..PLAIN
    },
    // It stops in the air beside the cliffs, where only one wing has room to beat, drops, and flies off.
    Scene {
        name: "slip",
        place: "cliffs",
        before: 2.6,
        long: 4.6,
        camera: [180.0, 10.0, 17.0],
        steer: |t| air(NORTH, f32::from(t > 4.4), 0.0, false),
        ..PLAIN
    },
    // Onto its feet much too fast, flat and hard, then head first into the ground and the cliffs, and along them.
    Scene {
        name: "skid",
        high: 7.0,
        before: -0.45,
        long: 3.6,
        camera: [120.0, 10.0, 11.0],
        steer: |_| air(Vec3::new(0.0, -0.26, -0.966), 1.0, 0.0, false),
        strikes: true,
        ..PLAIN
    },
    Scene {
        name: "slam",
        high: 14.0,
        before: -0.4,
        long: 3.6,
        camera: [70.0, 10.0, 11.0],
        steer: |_| air(Vec3::new(0.0, -0.36, -0.93), 1.0, 0.0, false),
        strikes: true,
        ..PLAIN
    },
    Scene {
        name: "crash",
        high: 60.0,
        before: -0.1,
        long: 4.2,
        camera: [110.0, 12.0, 13.0],
        steer: |_| air(Vec3::new(0.0, -0.8, -0.6), 1.0, 0.0, false),
        strikes: true,
        ..PLAIN
    },
    Scene {
        name: "wall",
        place: "cliffs",
        wall: Some([30.0, 0.0]),
        before: -0.1,
        long: 3.0,
        camera: [140.0, 10.0, 15.0],
        steer: |_| air(NORTH, 1.0, 0.0, false),
        strikes: true,
        ..PLAIN
    },
    Scene {
        name: "graze",
        place: "cliffs",
        wall: Some([20.0, 40.0]),
        before: -0.2,
        long: 2.6,
        camera: [200.0, 14.0, 15.0],
        steer: |_| air(Vec3::new(0.894, 0.0, -0.447), 1.0, 0.0, false),
        strikes: true,
        ..PLAIN
    },
    // Into a tree, and into the lake.
    Scene {
        name: "tree",
        before: -0.1,
        long: 3.0,
        camera: [110.0, 10.0, 14.0],
        steer: |_| air(NORTH, 1.0, 0.0, false),
        strikes: true,
        ..PLAIN
    },
    Scene {
        name: "plunge",
        place: "lake",
        high: 40.0,
        before: -0.1,
        long: 2.6,
        camera: [110.0, 14.0, 15.0],
        steer: |_| air(Vec3::new(0.0, -0.8, -0.6), 1.0, 0.0, false),
        strikes: true,
        ..PLAIN
    },
    Scene {
        name: "dive",
        place: "cliffs",
        high: 400.0,
        before: 3.8,
        long: 6.6,
        camera: [100.0, 5.0, 17.0],
        steer: |t| air(if (4.0..8.0).contains(&t) { Vec3::new(0.0, -0.9, -0.5) } else { NORTH }, 1.0, 0.0, false),
        ..PLAIN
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
            ..4.0 => air(NORTH, 1.0, 0.0, false),
            4.0..8.0 => air(Vec3::new(-0.6, -0.8, 0.3), 1.0, 0.0, true),
            _ => air(Vec3::NEG_X, 1.0, 1.0, false),
        },
        ..PLAIN
    },
    // The same dive as the player sees it.
    Scene {
        name: "swoop",
        place: "cliffs",
        high: 400.0,
        before: 3.8,
        long: 6.6,
        camera: [170.0, 25.0, 13.0],
        steer: |t| air(if (4.0..8.0).contains(&t) { Vec3::new(0.0, -0.9, -0.5) } else { NORTH }, 1.0, 0.0, false),
        ..PLAIN
    },
    Scene {
        name: "land",
        place: "meadow",
        high: 14.0,
        before: 6.0,
        long: 5.0,
        camera: [70.0, 6.0, 17.0],
        steer: |t| air(NORTH, f32::from(t < 4.5), -f32::from(t >= 4.5), false),
        ..PLAIN
    },
    Scene {
        name: "swim",
        place: "lake",
        high: 0.5,
        before: 5.0,
        long: 3.0,
        camera: [70.0, 12.0, 13.0],
        steer: |_| ground(NORTH, false, -1.0),
        ..PLAIN
    },
    // It flies on with open claws, before it is above any sheep.
    Scene {
        name: "claws",
        high: 12.0,
        before: -2.4,
        long: 1.6,
        camera: [80.0, -14.0, 9.0],
        steer: |_| air(NORTH, 1.0, 0.0, false),
        hunt: Some(HUNT),
        ..PLAIN
    },
    // The player flies low over a sheep, and a paw takes it from the ground.
    Scene {
        name: "snatch",
        high: 12.0,
        before: -2.2,
        long: 4.4,
        camera: [80.0, 6.0, 12.0],
        steer: |_| air(NORTH, 1.0, 0.0, false),
        hunt: Some(HUNT),
        ..PLAIN
    },
    // The moment of the catch from close by.
    Scene {
        name: "grip",
        high: 12.0,
        before: -0.55,
        long: 1.1,
        camera: [62.0, 2.0, 6.5],
        steer: |_| air(NORTH, 1.0, 0.0, false),
        hunt: Some(HUNT),
        ..PLAIN
    },
    // The paw brings it to the jaws, and then it is gone.
    Scene {
        name: "meal",
        high: 12.0,
        before: 0.4,
        long: 4.4,
        camera: [75.0, 0.0, 7.5],
        steer: |_| air(NORTH, 1.0, 0.0, false),
        hunt: Some(Hunt { head: true, ..HUNT }),
        ..PLAIN
    },
    // Fire while it holds one: the paw hands it to the jaws. Then it tosses it up and snaps it out of the air.
    Scene {
        name: "toss",
        high: 14.0,
        before: 3.6,
        long: 4.4,
        camera: [80.0, 0.0, 9.5],
        steer: |_| air(NORTH, 1.0, 0.0, false),
        hunt: Some(Hunt {
            then: &[
                (0.2, Command::Hunt(false)),
                (0.8, Command::Breathe(true)),
                (3.4, Command::Breathe(false)),
                (4.6, Command::Drop),
                (4.8, Command::Hunt(true)),
            ],
            head: true,
            ..HUNT
        }),
        ..PLAIN
    },
    // On the ground its neck darts out.
    Scene {
        name: "strike",
        before: -1.1,
        long: 3.3,
        camera: [70.0, 7.0, 10.0],
        hunt: Some(Hunt { away: 11.0, toasted: 1.0, head: true, ..HUNT }),
        ..PLAIN
    },
    // Bites and swallowing from the side, on the ground. Then the whole neck, while the lump slides down.
    Scene {
        name: "chew",
        before: 0.2,
        long: 4.4,
        camera: [90.0, 3.0, 3.6],
        hunt: Some(Hunt { away: 11.0, head: true, calm: true, ..HUNT }),
        ..PLAIN
    },
    Scene {
        name: "throat",
        before: 1.9,
        long: 3.8,
        camera: [90.0, 3.0, 6.0],
        hunt: Some(Hunt { away: 11.0, head: true, calm: true, ..HUNT }),
        ..PLAIN
    },
    // From a few steps away to the shore of the lake: down, a few gulps, up to swallow, and down again.
    Scene { name: "drink", before: 1.9, long: 11.0, camera: [48.0, 7.0, 10.0], drink: Some([1.5, 2.0]), ..PLAIN },
    // The neck on its way down, and the lips in the water.
    Scene { name: "dip", before: 2.0, long: 2.2, camera: [70.0, 6.0, 7.8], drink: Some([0.3, 2.0]), ..PLAIN },
    Scene { name: "gulps", before: 3.6, long: 2.2, camera: [60.0, 10.0, 4.0], drink: Some([0.3, 2.0]), ..PLAIN },
    // From above, for the rings on the water.
    Scene { name: "rings", before: 3.2, long: 4.4, camera: [50.0, 24.0, 6.0], drink: Some([0.3, 2.0]), ..PLAIN },
    // While it swims.
    Scene {
        name: "sips",
        before: 7.4,
        long: 6.0,
        camera: [65.0, 12.0, 9.0],
        steer: |t| ground(Vec3::ZERO, false, -f32::from(t < 5.0)),
        drink: Some([-16.0, 6.0]),
        ..PLAIN
    },
    Scene { name: "swallow", before: 5.4, long: 4.4, camera: [62.0, 5.0, 7.0], drink: Some([0.3, 2.0]), ..PLAIN },
    // Breath over the meadow, from the first drop to the last smoke.
    Scene {
        name: "fire",
        before: 1.9,
        long: 5.5,
        camera: [75.0, 6.0, 24.0],
        steer: |_| Steer { aim: Vec3::new(0.0, -0.12, -1.0), ..ground(Vec3::ZERO, false, 0.0) },
        fire: Some([2.0, 5.5]),
        ..PLAIN
    },
    // The mouth from close by while it breathes.
    Scene {
        name: "jaws",
        before: 1.0,
        long: 2.6,
        camera: [62.0, 8.0, 5.0],
        steer: |_| Steer { aim: Vec3::new(0.0, -0.12, -1.0), ..ground(Vec3::ZERO, false, 0.0) },
        fire: Some([1.0, 2.8]),
        ..PLAIN
    },
    // Breath from side to side in flight, as the player sees it. The flame has to bend and stay whole.
    Scene {
        name: "sweep",
        high: 20.0,
        before: 3.0,
        long: 2.2,
        camera: [180.0, 16.0, 10.0],
        steer: |t| air(swings(t), 1.0, 0.0, false),
        fire: Some([1.0, 6.0]),
        ..PLAIN
    },
];

/// The nearest place that is deeper than so many metres.
fn deep(island: &Island, from: DVec3, metres: f32) -> Option<DVec3> {
    (0..4000)
        .map(|i| from + DVec3::new((f64::from(i) * 0.3).cos(), 0.0, (f64::from(i) * 0.3).sin()) * f64::from(i) * 0.1)
        .find(|p| island.water(p.x, p.z).is_some_and(|level| level - island.height(p.x, p.z) > metres))
}

/// So many metres west of the face of the nearest cliff that goes on for a while to the north, and halfway up.
fn face(island: &Island, from: DVec3, metres: f32) -> Option<DVec3> {
    let height = |p: DVec3| f64::from(island.height(p.x, p.z));
    let rises = |p: DVec3| height(p + DVec3::X * 16.0) - height(p - DVec3::X * 16.0);
    let long =
        |p: &DVec3| (0..10).all(|i| (-24..=24).step_by(8).any(|x| rises(*p + DVec3::new(f64::from(x), 0.0, -20.0 * f64::from(i))) > 34.0));
    let mut near = (0..400_000).map(|i| {
        let (sin, cos) = (f64::from(i) * 2.4).sin_cos();
        from + DVec3::new(cos, 0.0, sin) * 6.0 * f64::from(i).sqrt()
    });
    let foot = near.find(|p| rises(*p) > 34.0 && long(p))?;
    Some((foot - DVec3::X * f64::from(metres)).with_y(height(foot)))
}

/// Where a dragon of some size has to start in full flight to the north, so that it stops close beside a cliff in the
/// east, high above the ground, with nothing in its way.
fn stop(island: &Island, from: DVec3, size: f64) -> Option<DVec3> {
    /// Sizes that it needs to stop.
    const STOPS: f64 = 39.5;
    let height = |p: DVec3| f64::from(island.height(p.x, p.z));
    let place = |i: i32| {
        let (sin, cos) = (f64::from(i) * 2.4).sin_cos();
        let foot = from + DVec3::new(cos, 0.0, sin) * 5.0 * f64::from(i).sqrt();
        let high = height(foot);
        // The land so many sizes east of where it stops and so many before that, in sizes above it.
        let land = |east: f64, before: f64| (height(foot + DVec3::new(east - 4.0, 0.0, before) * size) - high) / size;
        let wall = [-5.0, -2.5, 0.0, 2.5, 5.0].into_iter().all(|z| land(5.5, z) > 3.0 && land(2.0, z) < -3.0) && land(0.0, 0.0) < -26.0;
        // Loose rocks count there too.
        let free = |i: i32| {
            let p = foot + DVec3::new(-3.0, 0.0, STOPS * f64::from(i) / 24.0) * size;
            island.floor(p.with_y(high + 3.0 * size)) < high - 5.0 * size
        };
        (wall && (0..=24).all(free)).then(|| (foot + DVec3::new(-4.0, 0.0, STOPS) * size).with_y(high))
    };
    (0..400_000).find_map(place)
}

/// A place so many metres in front of the steepest face of the mountains around a place, with nothing in the way, and the
/// way to that face.
fn bluff(land: &Land, around: DVec3, metres: f64, aside: f64) -> Option<(DVec3, DVec3)> {
    let island = &land.island;
    let height = |p: DVec3| f64::from(island.height(p.x, p.z));
    let place = |i: i32| {
        let (sin, cos) = (f64::from(i) * 2.4).sin_cos();
        let foot = around + DVec3::new(cos, 0.0, sin) * 9.0 * f64::from(i).sqrt();
        let up = island.normal(foot.x, foot.z);
        let out = up.with_y(0.0).normalize_or_zero().as_dvec3();
        let side = DVec3::new(-out.z, 0.0, out.x);
        // It is steep there for some metres in each way.
        let rises = |x: f64| height(foot - out * 9.0 + side * x) - height(foot + out * 9.0 + side * x);
        let steep = rises(0.0).min(rises(-12.0)).min(rises(12.0));
        if steep < 24.0 {
            return None;
        }
        let high = height(foot);
        let at = |i: i32| (foot + out * (metres * f64::from(i) / 12.0) + side * (aside * f64::from(i) / 12.0)).with_y(high);
        let clear = |p: DVec3| height(p) < high - 5.0 && land.trunks.top(p, 9.0).is_none_or(|top| top < high - 4.0);
        let free = (3..=16).all(|i| clear(at(i))) && land.trunks.top(foot, 12.0).is_none();
        free.then(|| (steep, (at(12), -out)))
    };
    (0..30_000).filter_map(place).max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, place)| place)
}

/// A place in the air, so many metres south of a tree that stands alone.
fn tree(land: &Land, around: DVec3, metres: f64) -> Option<DVec3> {
    // Any lower, it would start on its feet.
    const HIGH: f64 = 11.0;
    let trees = land.island.objects().map(|(_, object)| Vec3::from(object.position).as_dvec3());
    let free = |at: &DVec3| {
        let high = at.with_y(at.y + HIGH);
        let clear = |far: f64| {
            let p = high + DVec3::Z * far;
            land.trunks.near(p).is_none() && f64::from(land.island.height(p.x, p.z)) < high.y - 10.0
        };
        let trunk = land.trunks.near(high).is_some_and(|(far, _)| far < 0.0);
        trunk
            && land.trunks.top(*at, 3.0).is_some_and(|top| top > at.y + HIGH + 4.0)
            && (1..=8).all(|i| clear(metres * f64::from(i) / 8.0 + 1.0))
    };
    let near = trees.filter(free).min_by(|a, b| a.distance(around).total_cmp(&b.distance(around)))?;
    Some(near + DVec3::new(0.0, HIGH, metres))
}

/// The place on the south shore of the lake that is farthest from trees.
fn shore(land: &Land) -> Option<DVec3> {
    let island = &land.island;
    let [x, z] = island.info.lake.middle.map(f64::from);
    let edge = |x: f64| (0..2000).map(|i| DVec3::new(x, 0.0, z + 0.25 * f64::from(i))).find(|p| island.water(p.x, p.z).is_none());
    // The way there may lead over an island.
    let level =
        |p: &DVec3| (0..40).all(|i| f64::from(island.height(p.x, p.z + 0.5 * f64::from(i))) < f64::from(island.info.lake.level) + 4.0);
    let free = |p: &DVec3| (1..12).take_while(|i| land.trunks.top(*p + DVec3::Z * 5.0, 3.0 * *i as f32).is_none()).count();
    (-70..70).filter_map(|i| edge(x + 4.0 * f64::from(i))).filter(level).max_by_key(free)
}

/// A drop of fire as the card gets it.
fn drop(drop: &sim::breath::Drop) -> render::Drop {
    let fate = match drop.met {
        Met::Nobody => Fate::Flies,
        Met::Clings { .. } => Fate::Landed,
        Met::Glanced => Fate::Lost,
    };
    render::Drop { at: drop.at, velocity: drop.velocity, age: drop.age, fate }
}

/// The fire that a dragon breathes, as the game draws it.
fn fire(
    rig: &Rig,
    anatomy: &Anatomy,
    figure: &Figure,
    dragon: &protocol::Dragon,
    bones: &[Affine3A],
    jets: &Jets,
    spray: &FireBreath,
) -> Vec<render::Fire> {
    let mouth = dragon.pose.position + rig.lips(anatomy, figure, bones).as_dvec3();
    let drops = jets.shown(spray, dragon, 0.0, mouth);
    if drops.is_empty() {
        return Vec::new();
    }
    vec![render::Fire {
        id: dragon.id.0,
        size: anatomy.growth,
        mouth,
        velocity: dragon.velocity,
        on: dragon.breath.length() >= spray.opens_at,
        drops: drops.iter().map(drop).collect(),
        spray: *spray,
    }]
}

/// Plays a scene to its end. With a hunt, the player looks at what the dragon goes for.
fn record(simulation: &mut Simulation, scene: &Scene, turned: Quat, slow: f32) -> Result<Vec<Snapshot>, Box<dyn Error>> {
    let order = |command| Order { player: ME, command };
    let mut all: Vec<Snapshot> = Vec::new();
    let mut caught = None;
    let mut told = 0;
    loop {
        let t = all.len() as f32 / 60.0 / slow;
        let since = caught.map(|from| t - from);
        if scene.strikes && caught.is_none() && t > 12.0 {
            let way =
                all.iter().step_by(60).filter_map(|now| now.of(ME)).map(|me| me.pose.position.round().to_string()).collect::<Vec<_>>();
            return Err(format!("it hits nothing on its way {}", way.join(" ")).into());
        }
        let end = if scene.hunt.is_some() || scene.strikes { since.unwrap_or(t - 40.0) } else { t };
        if end > (scene.before + scene.long).max(0.0) {
            return Ok(all);
        }
        let mut steer = (scene.steer)(t);
        if scene.strikes {
            let me = all.last().and_then(|now| now.of(ME));
            if caught.is_none() && me.is_some_and(|me| me.hit > STRIKES) {
                caught = Some(t);
            }
            if caught.is_some() {
                steer.aim = steer.aim.with_y(0.0).normalize();
            }
        }
        let breathes = scene.fire.is_some_and(|[from, to]| (from..to).contains(&t));
        let mut orders = vec![order(Command::SetHour(scene.hour))];
        if scene.hunt.is_none() {
            orders.push(order(Command::Breathe(breathes)));
        }
        if scene.drink.is_some_and(|[_, from]| all.len() as f32 == (from * slow * 60.0).floor()) {
            orders.push(order(Command::Hunt(true)));
        }
        if let Some(hunt) = scene.hunt {
            if let Some(now) = all.last() {
                let me = now.of(ME).ok_or("the dragon is gone")?;
                let prey = now.sheep.iter().find(|sheep| Some(sheep.id) == me.prey && sheep.loose.is_none_or(|loose| loose.held.is_none()));
                if let Some(prey) = prey.filter(|_| t > 1.0) {
                    steer.aim = (prey.position - me.pose.position).as_vec3().normalize();
                }
                if caught.is_none() && now.sheep.iter().any(|sheep| sheep.loose.is_some_and(|loose| loose.held.is_some())) {
                    caught = Some(t);
                }
            }
            if all.len() as f32 == (1.0 * slow * 60.0).floor() {
                orders.push(order(Command::Hunt(true)));
            }
            if let Some(me) = all.last().and_then(|now| now.of(ME)).filter(|_| hunt.calm && since.is_some()) {
                steer.aim = me.pose.ahead().with_y(0.0).normalize();
            }
            if since.is_some() && steer.walk == Vec3::ZERO && scene.high > 0.0 {
                // Up and away.
                steer.aim = (steer.aim.with_y(0.0).normalize() + 0.3 * Vec3::Y).normalize();
            }
            while let Some((_, command)) = hunt.then.get(told).filter(|(at, _)| since.is_some_and(|since| since > *at)) {
                orders.push(order(command.clone()));
                told += 1;
            }
        }
        steer.aim = turned * steer.aim;
        orders.push(order(Command::Steer(steer)));
        simulation.step(&orders);
        let mut now = simulation.snapshot();
        if let Some(hunt) = scene.hunt {
            now.sheep.iter_mut().for_each(|sheep| sheep.toasted = sheep.toasted.max(hunt.toasted));
        }
        all.push(now);
    }
}

/// The sheep and the deer near the camera, as the game draws them.
#[allow(clippy::too_many_arguments)]
fn flocks(
    own: &rig::sheep::Rigs,
    rig: &Rig,
    anatomy: &Anatomy,
    figure: &Figure,
    now: &Snapshot,
    dragon: &protocol::Dragon,
    bones: &[Affine3A],
    motions: &mut HashMap<EntityId, rig::sheep::Motion>,
    eye: DVec3,
    floor: impl Fn(DVec3) -> f64,
) -> [Vec<render::Animal>; 2] {
    let near = now.sheep.iter().filter(|sheep| sheep.position.distance(eye) < 300.0);
    let mut show = |sheep: &protocol::Sheep| {
        let limb = sheep.loose.and_then(|loose| loose.held).map(|(_, limb)| limb);
        let held = limb.map(|limb| rig.held(anatomy, figure, bones, &dragon.pose, limb));
        shots::drawn(own.of(sheep.kind).show(sheep, motions.entry(sheep.id).or_default(), 1.0 / 60.0, held, &floor))
    };
    let (deer, sheep): (Vec<_>, Vec<_>) = near.partition(|sheep| sheep.kind == Kind::Deer);
    [sheep, deer].map(|all| all.into_iter().map(&mut show).collect())
}

pub fn make(folder: &Path, mass: f32, names: &[String]) -> Result<(), Box<dyn Error>> {
    let scene = shots::scene()?;
    let weather = Definitions::read(Path::new("assets/data"))?.weather;
    let skin = Skin::load("assets/models/dragon.skin")?;
    let sheep_rig = rig::sheep::Rigs::load(Path::new("assets/models"))?;
    let trout_rig = rig::trout::Rig::new(&Skin::load("assets/models/trout.skin")?)?;
    let mind = Reflexes(Arc::new(Mind::load("assets/data/flight.mind")?));
    let mut numbers = Definitions::read(Path::new("assets/data"))?;
    // The word "deer" lets it hunt those on the same open meadows, instead of sheep.
    let deer = names.iter().any(|name| name == "deer");
    numbers.flocks.retain(|flock| flock.deer == 0);
    if deer {
        numbers.flocks.iter_mut().for_each(|flock| (flock.rams, flock.ewes, flock.lambs, flock.deer) = (0, 0, 0, 5));
    }
    let spray = numbers.fire_breath;
    // The word "reflexes" among the scenes films the other way to fly.
    let style = if names.iter().any(|name| name == "reflexes") { Style::Reflexes } else { Style::Poses };
    // And "look=" is followed by the name of a look, or by a number that chance starts from.
    let look = names.iter().find_map(|name| name.strip_prefix("look=")).unwrap_or("usual");
    let names: Vec<_> = names.iter().filter(|name| !["reflexes", "deer"].contains(&name.as_str()) && !name.starts_with("look=")).collect();
    let mut renderer = Renderer::for_pictures(SIZE, Path::new("assets"), &scene, render::Quality::High.into())?;
    let anatomy = Anatomy::new(mass);
    let (rig, mut wardrobe) = shots::dragons()?;
    let look = wardrobe.catalogue().named(look)?;
    let dress = wardrobe.dress(&[(look, anatomy.young())]).remove(0);
    let slow = anatomy.size.sqrt();
    for scene_now in SCENES.iter().filter(|scene| names.is_empty() || names.iter().any(|name| *name == scene.name)) {
        let trunks = Arc::new(Trunks::new(&scene.island, &scene.nature));
        let land = Land { island: scene.island.clone(), trunks };
        let new_dragon = NewDragon { new_mass: mass, appears_at: "nest".into() };
        let mut numbers = Definitions { new_dragon, ..numbers.clone() };
        if scene_now.drink.is_some() {
            numbers.diet.begins_watered = 0.2;
        }
        let mut simulation = Simulation::new(land.clone(), mind.clone(), numbers);
        let mut jets = Jets::default();
        let mut burns = Burns::default();
        let mut rings = render::Rings::default();
        let mut crashes = rig::crash::Crashes::default();
        let mut dust = render::Dust::default();
        let order = |command| Order { player: ME, command };
        let place = scene.island.place(scene_now.place).ok_or("no such place")?;
        let place = if matches!(scene_now.name, "swim" | "plunge") {
            deep(&scene.island, place, 2.5 * anatomy.size).ok_or("no deep water")?
        } else {
            place
        };
        let beside = match scene_now.name {
            "cliff" => Some(face(&scene.island, place, 6.0 * anatomy.size).ok_or("no cliff")?),
            "slip" => Some(stop(&scene.island, place, f64::from(anatomy.size)).ok_or("no cliff to stop at")?),
            _ => None,
        };
        let place = beside.unwrap_or(place);
        let place = match scene_now.drink {
            Some([away, _]) => {
                let back = away * anatomy.size + flight::drink::root(&anatomy)[1];
                shore(&land).ok_or("no shore")? + DVec3::Z * f64::from(back)
            }
            None => place,
        };
        let floor = scene.island.floor(place + DVec3::Y * 3.0).max(f64::from(scene.island.water(place.x, place.z).unwrap_or(f32::MIN)));
        let floor = if beside.is_some() { place.y } else { floor };
        let at = place.with_y(floor + scene_now.high * f64::from(anatomy.size) + f64::from(anatomy.stand));
        let (at, turned) = match scene_now.wall {
            Some(far) => {
                let [away, aside] = far.map(|far| f64::from(far * anatomy.size));
                let (at, way) = bluff(&land, place, away, aside).ok_or("no wall")?;
                (at, Quat::from_rotation_y((-way.x).atan2(-way.z) as f32))
            }
            None if scene_now.name == "tree" => (tree(&land, place, f64::from(20.0 * anatomy.size)).ok_or("no tree")?, Quat::IDENTITY),
            None => (at, Quat::IDENTITY),
        };
        simulation.step(&[order(Command::Join), order(Command::SetStyle(style))]);
        let mut first = (scene_now.steer)(0.0);
        first.aim = turned * first.aim;
        simulation.step(&[order(Command::Steer(first))]);
        let at = scene_now.hunt.map_or(at, |hunt| {
            // South of the flock that is nearest to the meadow.
            let sheep = simulation.snapshot().sheep;
            let near = |at: &DVec3| sheep.iter().map(|sheep| sheep.position).filter(|p| p.distance(*at) < 60.0).collect::<Vec<_>>();
            let nearest = sheep.iter().map(|sheep| sheep.position).min_by(|a, b| a.distance(place).total_cmp(&b.distance(place)));
            let some = near(&nearest.unwrap_or(place));
            let middle = some.iter().sum::<DVec3>() / some.len().max(1) as f64;
            let at = middle + DVec3::Z * f64::from(hunt.away * anatomy.size);
            at.with_y(scene.island.floor(at + DVec3::Y * 30.0) + scene_now.high * f64::from(anatomy.size) + f64::from(anatomy.stand))
        });
        if scene_now.strikes || scene_now.name == "slip" {
            // It turns there first, high up.
            simulation.step(&[order(Command::Move(at + DVec3::Y * 300.0))]);
            (0..if scene_now.strikes { 150 } else { 600 }).for_each(|_| simulation.step(&[]));
        }
        simulation.step(&[order(Command::Move(at))]);
        let long = |seconds: f32| (seconds * slow * 60.0) as i32;
        let snapshots = record(&mut simulation, scene_now, turned, slow)?;
        // With a hunt, everything counts from the catch.
        let holds = |now: &Snapshot| now.sheep.iter().any(|sheep| sheep.loose.is_some_and(|loose| loose.held.is_some()));
        let hits = |now: &Snapshot| now.of(ME).is_some_and(|me| me.hit > STRIKES);
        let from = if scene_now.hunt.is_some() {
            snapshots.iter().position(holds).ok_or("it catches nothing")? as i32
        } else if scene_now.strikes {
            snapshots.iter().position(hits).ok_or("it hits nothing")? as i32
        } else {
            0
        };
        let mut motion = Motion::default();
        let mut flock = HashMap::new();
        let mut shoals: HashMap<EntityId, rig::trout::Motion> = HashMap::new();
        let count = ACROSS * DOWN;
        let [width, height] = SIZE.map(|x| x as usize);
        let mut sheet = vec![0u8; width * ACROSS * height * DOWN * 4];
        let first = (from + long(scene_now.before)).max(0) as usize;
        let ticks = (first + long(scene_now.long) as usize).min(snapshots.len() - 1);
        // The camera of a hunt turns with the way of the catch.
        let ahead =
            |now: &Snapshot| now.of(ME).filter(|_| scene_now.hunt.is_some()).map_or(turned * NORTH, |me| me.pose.ahead().with_y(0.0));
        let mut faces = ahead(&snapshots[first.saturating_sub(40)]);
        let (mut shown, mut middle) = (0, at);
        renderer.cut();
        for (tick, snapshot) in snapshots.iter().enumerate().take(ticks + 1) {
            jets.follow(&spray, &land, snapshot);
            burns.follow(&snapshot.lit, snapshot.tick);
            let dragon = snapshot.of(ME).ok_or("the dragon is gone")?;
            let mut puffs = Vec::new();
            crashes.follow(&land.island, &land.trunks, dragon, snapshot.time, &mut puffs);
            dust.pass(snapshot.time);
            puffs.into_iter().for_each(|puff| dust.burst(shots::flung(puff), snapshot.time));
            let pose = &dragon.pose;
            motion.call(dragon.breath.length());
            motion.breathe(dragon.breath);
            let bones = rig.bones(&anatomy, &dress.figure, pose, &mut motion, 1.0 / 60.0);
            rings.pass(snapshot.time);
            if let Some(at) = dragon.wet(&anatomy) {
                rings.touch(1, at, 0.32 * anatomy.size, 0.6 + 0.4 * pose.gulps[1], snapshot.time);
            }
            if tick + 40 < first {
                middle = pose.position;
                continue;
            }
            middle = middle.lerp(pose.position + dragon.velocity.as_dvec3() / 60.0, 0.2) + dragon.velocity.as_dvec3() / 60.0 * 0.8;
            let [right, up, far] = scene_now.camera;
            let (skull, head) = skin.bones.iter().zip(&bones).find(|(bone, _)| bone.name == "head").ok_or("no head")?;
            let calm = scene_now.hunt.is_some_and(|hunt| hunt.calm);
            let turns = if calm { Vec3::from(head.matrix3 * Vec3A::NEG_Z).with_y(0.0).normalize() } else { ahead(snapshot) };
            faces = faces.lerp(turns, if calm { 0.12 } else { 0.04 });
            let way = Quat::from_rotation_y(-faces.x.atan2(-faces.z) - right.to_radians()) * Quat::from_rotation_x(up.to_radians()) * NORTH;
            let seen = if matches!(scene_now.name, "face" | "jaws")
                || scene_now.hunt.is_some_and(|hunt| hunt.head)
                || scene_now.drink.is_some() && far < 8.0
            {
                pose.position + head.transform_point3(skull.at.lerp(skull.young, anatomy.young())).as_dvec3()
            } else {
                middle
            };
            let mut eye = seen + (way * far * anatomy.size).as_dvec3();
            eye.y = eye.y.max(scene.island.floor(eye + DVec3::Y * 5.0) + 0.4 * f64::from(anatomy.size));
            if scene_now.name == "sweep" {
                // It turns with the mouse of the player.
                let aim = swings(tick as f32 / 60.0 / slow).with_y(0.0).normalize();
                eye = seen + ((up.to_radians().tan() * Vec3::Y - aim) * far * anatomy.size).as_dvec3();
            }
            let look = (seen - eye).as_vec3().normalize();
            let camera = Camera { eye, yaw: look.x.atan2(-look.z), pitch: look.y.asin(), roll: 0.0, view: 0.7 };
            let fires = fire(&rig, &anatomy, &dress.figure, dragon, &bones, &jets, &spray);
            let [sheep, deer] =
                flocks(&sheep_rig, &rig, &anatomy, &dress.figure, snapshot, dragon, &bones, &mut flock, eye, |p| scene.island.floor(p));
            let dragons = [render::Animal {
                id: 1,
                at: pose.position,
                young: anatomy.young(),
                female: false,
                dress: Some(dress.clone()),
                toasted: 0.0,
                bones,
            }];
            let near = snapshot.trout.iter().filter(|trout| trout.position.distance(eye) < rig::trout::SEEN);
            let trout: Vec<_> = near
                .map(|trout| {
                    if let Some((at, wide, strong)) = rig::trout::ripples(trout) {
                        rings.splash(trout.id.0, at, wide, strong, snapshot.time);
                    }
                    shots::drawn(trout_rig.show(trout, shoals.entry(trout.id).or_default(), 1.0 / 60.0))
                })
                .collect();
            renderer.rings(&rings);
            renderer.dust(&dust);
            renderer.draw(&Frame {
                camera,
                hour: snapshot.hour,
                time: snapshot.time,
                weather: &weather,
                dragons: &dragons,
                sheep: &sheep,
                deer: &deer,
                trout: &trout,
                fires: &fires,
                burns: Some(&burns),
                signs: &[],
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
