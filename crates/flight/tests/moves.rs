//! Whole dragons with their trained reflexes, over a plain.

use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::anatomy::{ADULT, GRAVITY, HATCHLING, SCALE};
use flight::pilot::unit;
use flight::{Anatomy, Around, Dragon, Floor, Mind, Mode, Steer};

const NORTH: Vec3 = Vec3::NEG_Z;
const DT: f32 = 1.0 / 60.0;

/// A plain with a slope.
struct Plain {
    up: Vec3,
}

const FLAT: Plain = Plain { up: Vec3::Y };

impl Around for Plain {
    fn floor(&self, p: DVec3) -> Floor {
        Floor { height: -(p.x * f64::from(self.up.x) + p.z * f64::from(self.up.z)) / f64::from(self.up.y), up: self.up }
    }
}

struct Trial {
    mind: Mind,
    anatomy: Anatomy,
    dragon: Dragon,
    ticks: u32,
}

impl Trial {
    fn new(mass: f32, high: Option<f32>) -> Self {
        let mind = Mind::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data/flight.mind")).unwrap();
        let anatomy = Anatomy::new(mass);
        let dragon = match high {
            Some(high) => Dragon::flying(DVec3::Y * f64::from(high), NORTH * (7.5 * unit(&anatomy)), Quat::IDENTITY),
            None => Dragon::standing(&anatomy, DVec3::ZERO, NORTH),
        };
        Self { mind, anatomy, dragon, ticks: 0 }
    }

    fn tick(&mut self, around: &Plain, steer: Steer) {
        let goal = steer.plan(&self.dragon, &self.anatomy).0;
        if self.dragon.mode == Mode::Air && self.ticks.is_multiple_of(2) {
            self.mind.decide(&mut self.dragon, &self.anatomy, &goal);
        }
        self.dragon.step(&self.anatomy, around, &goal);
        self.ticks += 1;
    }

    /// Goes on for so many seconds of a dragon of the size of the model. Small dragons live faster.
    fn go(&mut self, seconds: f32, around: &Plain, steer: Steer) -> f32 {
        let time = seconds * self.anatomy.size.sqrt();
        for _ in 0..(time / DT) as u32 {
            self.tick(around, steer);
        }
        time
    }

    /// Metres per second ahead and up over some time, and how fast it would sink if it did no work.
    /// What it gains or loses in speed counts as height.
    fn steady(&mut self, steer: Steer) -> [f32; 3] {
        self.go(8.0, &FLAT, steer);
        let (from, fast) = (self.dragon.position, self.dragon.velocity.length_squared());
        let (mut time, mut work) = (0.0, 0.0);
        while time < 12.0 * self.anatomy.size.sqrt() {
            self.tick(&FLAT, steer);
            time += DT;
            work += self.dragon.power * self.anatomy.full_power() * DT;
        }
        let moved = (self.dragon.position - from).as_vec3() / time;
        let traded = (self.dragon.velocity.length_squared() - fast) / (2.0 * GRAVITY * time);
        let up = moved.y + traded;
        [moved.with_y(0.0).length(), up, work / (self.anatomy.mass * GRAVITY * time) - up]
    }
}

#[test]
fn growing_up_changes_how_it_flies() {
    let glide = Steer { aim: NORTH, ..Default::default() };
    let beat = Steer { ahead: 1.0, up: 1.0, ..glide };
    let numbers = [HATCHLING, 0.2 * ADULT, 0.5 * ADULT, ADULT].map(|mass| {
        let [fast, up, sink] = Trial::new(mass, Some(1500.0)).steady(glide);
        let [_, climb, _] = Trial::new(mass, Some(1500.0)).steady(beat);
        println!(
            "{mass} kg glides at {fast:.1} m/s with {up:.2} up, 1:{:.1} without work, and climbs {climb:.2} m/s for hours",
            fast / sink
        );
        // Nothing comes from nowhere: height that it doesn't lose has cost work.
        assert!((7.0..20.0).contains(&(fast / sink)), "{mass} kg glides 1:{:.1}", fast / sink);
        [fast, climb]
    });
    assert!(numbers.is_sorted_by(|a, b| a[0] < b[0]), "larger ones are faster");
    assert!(numbers[0][1] > 1.0 && numbers[1][1] > 0.5 && numbers[3][1] < 0.2 * SCALE.sqrt(), "only small ones climb for hours");
}

#[test]
fn it_leaves_the_ground_level_and_flies() {
    for mass in [HATCHLING, 0.3 * ADULT, ADULT] {
        for wait in 0..6 {
            let mut trial = Trial::new(mass, None);
            let run = Steer { aim: NORTH, walk: NORTH, ahead: 1.0, up: 0.0, burst: true };
            trial.go(4.0 + 0.06 * wait as f32, &FLAT, run);
            while trial.dragon.mode == Mode::Ground {
                trial.tick(&FLAT, Steer { up: 1.0, ..run });
            }
            let lean = (trial.dragon.turn * Vec3::X).y.asin().to_degrees();
            assert!(lean.abs() < 10.0, "{mass} kg leaves the ground at {lean:.0} degrees");
            trial.go(5.0, &FLAT, Steer { up: 1.0, ..run });
            assert!(trial.dragon.mode == Mode::Air, "{mass} kg is on the ground again");
        }
    }
}

#[test]
fn it_stands_still_on_a_slope() {
    let hill = Plain { up: Vec3::new(0.45, 1.0, 0.0).normalize() };
    for mass in [HATCHLING, 0.3 * ADULT, ADULT] {
        let mut trial = Trial::new(mass, None);
        let rest = Steer { aim: NORTH, ..Default::default() };
        trial.go(8.0, &hill, rest);
        let from = trial.dragon.position;
        trial.go(8.0, &hill, rest);
        let moved = trial.dragon.position.distance(from);
        assert!(trial.dragon.mode == Mode::Ground && moved < 0.1, "{mass} kg moved {moved:.2} m");
    }
}

#[test]
fn it_lands_on_its_feet() {
    for mass in [HATCHLING, 0.3 * ADULT, ADULT] {
        let mut trial = Trial::new(mass, Some(0.0));
        trial.dragon.position.y = f64::from(20.0 * trial.anatomy.size);
        let down = Steer { aim: NORTH, up: -1.0, ..Default::default() };
        let mut last = trial.dragon.velocity;
        while trial.dragon.mode == Mode::Air && trial.ticks < 3600 {
            last = trial.dragon.velocity;
            trial.tick(&FLAT, down);
        }
        println!("{mass} kg lands after {:.1} s with {last:.1} m/s", trial.ticks as f32 * DT);
        let ahead = last.with_y(0.0).length() / unit(&trial.anatomy);
        assert!(-last.y < 2.0 * unit(&trial.anatomy) && ahead < 4.0, "{mass} kg hits the ground at {last}");
        trial.go(12.0, &FLAT, Steer { aim: NORTH, ..Default::default() });
        let (upright, speed) = ((trial.dragon.turn * Vec3::Y).y, trial.dragon.velocity.length());
        assert!(
            trial.dragon.mode == Mode::Ground && upright > 0.95 && speed < 0.3,
            "{mass} kg: {:?}, {upright:.2} upright, {speed:.1} m/s",
            trial.dragon.mode
        );
    }
}

#[test]
fn it_dives_where_it_looks_and_pulls_up() {
    for mass in [HATCHLING, 0.3 * ADULT, ADULT] {
        let mut trial = Trial::new(mass, Some(1500.0 * SCALE));
        let down = Steer { aim: Vec3::new(0.0, -0.87, -0.5), ..Default::default() };
        trial.go(6.0, &FLAT, down);
        let way = trial.dragon.velocity;
        let (steep, fast) = ((-way.y / way.length()).asin().to_degrees(), way.length() / unit(&trial.anatomy));
        println!("{mass} kg dives at {steep:.0} degrees with {:.0} m/s", way.length());
        assert!(steep > 40.0 && fast > 10.0, "{mass} kg dives at {steep:.0} degrees, {fast:.1} units fast");
        trial.go(5.0, &FLAT, Steer { aim: NORTH, ..Default::default() });
        let sinks = -trial.dragon.velocity.y / unit(&trial.anatomy);
        assert!(sinks < 1.5 && trial.dragon.mode == Mode::Air, "{mass} kg still sinks with {sinks:.1} units");
    }
}

#[test]
fn hardly_anyone_somersaults_out_of_a_dive() {
    let (mut dives, mut over) = (0, 0);
    for mass in [HATCHLING, 0.2 * ADULT, 0.3 * ADULT, 0.45 * ADULT, 0.7 * ADULT, ADULT] {
        for i in 0..30 {
            // Spread evenly over all kinds of dives.
            let part = |x: f32| (i as f32 * x).fract();
            let (steep, long, fast) = (0.4 + 0.9 * part(0.618), 2.0 + 5.0 * part(0.414), 6.0 + 4.0 * part(0.732));
            let mut trial = Trial::new(mass, Some(5000.0));
            trial.dragon.velocity = NORTH * fast * unit(&trial.anatomy);
            trial.go(long, &FLAT, Steer { aim: Vec3::new(0.0, -steep.sin(), -steep.cos()), ..Default::default() });
            let mut least = 1.0f32;
            for _ in 0..40 {
                trial.go(0.2, &FLAT, Steer { aim: NORTH, ..Default::default() });
                least = least.min((trial.dragon.turn * Vec3::Y).y);
            }
            dives += 1;
            if least < 0.0 {
                over += 1;
            }
        }
    }
    println!("{over} of {dives} dives end in a somersault");
    assert!(over * 40 <= dives, "{over} of {dives} dives end in a somersault");
}
