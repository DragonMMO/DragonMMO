//! Shows how well they fly, in numbers that can be compared with `docs/2-flight-and-biology.md`.

use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::anatomy::{ADULT, HATCHLING, SCALE};
use flight::pilot::unit;
use flight::{Anatomy, Dragon, Mind, Mode, Steer};
use rayon::prelude::*;

use crate::school::{Dice, Hill};

struct Flight<'a> {
    mind: &'a Mind,
    anatomy: Anatomy,
    dragon: Dragon,
    ticks: u32,
}

impl Flight<'_> {
    fn tick(&mut self, steer: &Steer) {
        let goal = steer.plan(&self.dragon, &self.anatomy).0;
        if self.dragon.mode == Mode::Air && self.ticks.is_multiple_of(2) {
            self.mind.decide(&mut self.dragon, &self.anatomy, &goal);
        }
        self.dragon.step(&self.anatomy, &Hill::level(), &goal);
        self.ticks += 1;
    }

    /// Goes on for some seconds.
    fn go(&mut self, seconds: f32, steer: Steer) -> bool {
        for _ in 0..(seconds * 60.0) as u32 {
            self.tick(&steer);
            if self.dragon.mode != Mode::Air {
                return false;
            }
        }
        true
    }
}

fn one(mind: &Mind, mass: f32) -> String {
    let anatomy = Anatomy::new(mass);
    let unit = unit(&anatomy);
    let slow = anatomy.pace / 0.32;
    let high = |height: f32| {
        let anatomy = Anatomy::new(mass);
        let dragon = Dragon::flying(DVec3::Y * f64::from(height), Vec3::new(0.0, -0.3, -7.5) * unit, Quat::IDENTITY);
        Flight { mind, anatomy, dragon, ticks: 0 }
    };
    let ahead = Steer { aim: Vec3::NEG_Z, ..Default::default() };
    let mut out = format!("{mass:6.0} kg");
    // Seconds with the same wish: how fast, how much height for it, and how much work.
    let mut steady = |name: &str, steer: Steer| {
        let mut flight = high(1500.0);
        flight.dragon.reserve = 1.0;
        flight.go(8.0 * slow, steer);
        let (from, speed) = (flight.dragon.position, flight.dragon.velocity.length_squared());
        let (mut work, mut shake) = (0.0, 0.0f32);
        let time = 12.0 * slow;
        for _ in 0..(time * 60.0) as u32 {
            flight.dragon.reserve = 1.0;
            flight.tick(&steer);
            work += flight.dragon.power / (time * 60.0);
            shake = shake.max((flight.dragon.turn * Vec3::X).y.abs());
        }
        let moved = (flight.dragon.position - from).as_vec3() / time;
        let rise = moved.y + (flight.dragon.velocity.length_squared() - speed) / (19.62 * time);
        let fast = moved.with_y(0.0).length();
        out += &format!(" | {name} {fast:4.1} m/s {rise:5.2} up, work {work:.2}, tilts {:.0}", shake.asin().to_degrees());
        if name == "glide" {
            out += &format!(", 1:{:.1}", -fast / rise);
        }
    };
    steady("glide", ahead);
    steady("beats", Steer { ahead: 1.0, ..ahead });
    steady("burst", Steer { ahead: 1.0, up: 1.0, burst: true, ..ahead });

    // Turns around.
    let mut flight = high(1500.0);
    flight.go(6.0 * slow, ahead);
    let from = flight.dragon.position.y;
    let mut time = 0.0;
    while time < 30.0 && flight.dragon.velocity.normalize().z < 0.95 {
        flight.tick(&Steer { aim: Vec3::Z, ..Default::default() });
        time += 1.0 / 60.0;
    }
    out += &format!("\n          | turns around in {time:.1} s, loses {:.0} m", from - flight.dragon.position.y);

    // Circles.
    let mut flight = high(1500.0);
    let mut circle = |time: f32| {
        let (from, mut speed) = (flight.dragon.position.y, 0.0);
        let ticks = (time * slow * 60.0) as u32;
        for _ in 0..ticks {
            let way = flight.dragon.velocity.with_y(0.0).normalize_or(Vec3::NEG_Z);
            flight.tick(&Steer { aim: Quat::from_rotation_y(-0.35) * way, ..Default::default() });
            speed += flight.dragon.velocity.length() / ticks as f32;
        }
        let lean = (flight.dragon.turn * Vec3::X).y.asin().abs();
        ((from - flight.dragon.position.y) as f32 / (time * slow), speed, lean)
    };
    circle(10.0);
    let (sink, speed, lean) = circle(30.0);
    out += &format!(" | circles at {speed:.0} m/s, {:.0} degrees over, sinks {sink:.2} m/s", lean.to_degrees());

    // Dives steeply, and pulls up.
    let mut flight = high(1500.0);
    flight.go(6.0 * slow, ahead);
    flight.go(5.0 * slow, Steer { aim: Vec3::new(0.0, -0.87, -0.5), ..Default::default() });
    let (from, way) = (flight.dragon.position.y, flight.dragon.velocity);
    let mut time = 0.0;
    while time < 20.0 && flight.dragon.velocity.y < 0.0 {
        flight.tick(&ahead);
        time += 1.0 / 60.0;
    }
    let (steep, fell) = ((-way.y / way.length()).asin().to_degrees(), from - flight.dragon.position.y);
    out += &format!(" | dives at {:.0} m/s, {steep:.0} degrees, pulls up in {time:.1} s and {fell:.0} m", way.length());

    // Leaps from where it stands, and from a run.
    for (name, run) in [("stand", 0.0), ("run", 1.0)] {
        let anatomy = Anatomy::new(mass);
        let dragon = Dragon::standing(&anatomy, DVec3::ZERO, Vec3::NEG_Z);
        let mut flight = Flight { mind, anatomy, dragon, ticks: 0 };
        let steer = Steer { ahead: 1.0, burst: true, walk: Vec3::NEG_Z * run, ..ahead };
        for i in 0..(9.0 * slow * 60.0) as u32 {
            let up = if i as f32 > 3.0 * slow * 60.0 { 1.0 } else { 0.0 };
            flight.tick(&Steer { up, ..steer });
        }
        let d = &flight.dragon;
        out += &format!(
            " | from a {name}: {:?} {:.0} m up at {:.1} m/s after {:.1} s",
            d.mode,
            d.position.y as f32 - flight.anatomy.stand,
            d.velocity.length(),
            6.0 * slow
        );
    }

    // Lands.
    let mut flight = high(30.0 * anatomy.size);
    let (mut time, mut last) = (0.0, Vec3::ZERO);
    while flight.dragon.mode == Mode::Air && time < 60.0 {
        last = flight.dragon.velocity;
        flight.tick(&Steer { up: -1.0, ..ahead });
        time += 1.0 / 60.0;
    }
    out += &format!(" | lands after {time:.0} s with {:.1} m/s ahead, {:.1} down", last.with_y(0.0).length(), -last.y);
    for _ in 0..240 {
        flight.tick(&ahead);
    }
    out += &format!(", then {:?} upright {:.2}", flight.dragon.mode, (flight.dragon.turn * Vec3::Y).y);

    // Stays up, whatever it is told.
    let falls = (0..24)
        .filter(|&i| {
            let mut dice = Dice(i * 31 + mass as u64);
            let mut flight = high(400.0 * SCALE);
            (0..6).any(|_| {
                let aim = Quat::from_rotation_y(dice.between(-3.0, 3.0)) * Vec3::new(0.0, dice.between(-0.2, 0.3), -1.0);
                !flight.go(4.0, Steer { aim, ahead: dice.between(-1.0, 1.0), ..Default::default() })
                    || flight.dragon.spin.length() * flight.anatomy.pace > 3.0
            })
        })
        .count();
    out + &format!(" | falls {falls} of 24 times")
}

pub fn exam(mind: &Mind) {
    let lines: Vec<String> = [HATCHLING, 0.2 * ADULT, 0.5 * ADULT, ADULT].par_iter().map(|&mass| one(mind, mass)).collect();
    println!("{}", lines.join("\n"));
}
