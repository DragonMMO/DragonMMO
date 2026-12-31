//! Whole dragons that come down on ground that one can walk on. They do that on their feet, however fast they are.

use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::anatomy::{ADULT, HATCHLING};
use flight::pilot::unit;
use flight::{Anatomy, Around, Dragon, Floor, Mode, Poses, Steer};

const NORTH: Vec3 = Vec3::NEG_Z;
const DT: f32 = 1.0 / 60.0;
const SHARES: [f32; 4] = [HATCHLING / ADULT, 0.2, 0.5, 1.0];

/// Ground that goes up so steeply to the north, or a hill of so many metres on a plain.
#[derive(Clone, Copy)]
enum Land {
    Slope(f32),
    Hill(f32),
}

impl Around for Land {
    fn floor(&self, p: DVec3) -> Floor {
        let north = -p.z as f32;
        let (high, steep) = match *self {
            Land::Slope(steep) => (north * steep, steep),
            Land::Hill(high) => {
                // It begins 60 heights ahead, and goes up gently.
                let x = north / high - 60.0;
                (high * (-x * x / 50.0).exp(), -x / 25.0 * (-x * x / 50.0).exp())
            }
        };
        Floor { height: f64::from(high), up: Vec3::new(0.0, 1.0, steep).normalize() }
    }
}

/// A dragon on its way, in the units of its size.
struct Trial {
    land: Land,
    anatomy: Anatomy,
    poses: Poses,
    dragon: Dragon,
    claws: bool,
    /// Seconds in its pace, and when it first touched the ground.
    time: f32,
    touched: Option<f32>,
    /// How long it slid on its feet, and the least room below its trunk.
    slid: f32,
    room: f32,
}

impl Trial {
    /// Comes in at a height above the ground, as fast as it always flies.
    fn new(share: f32, land: Land, high: f32, way: Vec3) -> Self {
        let poses =
            Poses::new(&defs::Definitions::read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"))).unwrap());
        let anatomy = Anatomy::new(share * ADULT);
        let dragon = Dragon::flying(DVec3::Y * f64::from(high * anatomy.size), way * (8.6 * unit(&anatomy)), Quat::IDENTITY);
        Self { land, anatomy, poses, dragon, claws: false, time: 0.0, touched: None, slid: 0.0, room: f32::MAX }
    }

    fn tick(&mut self, steer: Steer) {
        let mut goal = steer.goal(&self.dragon, &self.anatomy, &self.poses.feel);
        self.dragon.hunt(&self.anatomy, &self.land, self.claws, None, &mut goal);
        self.dragon.soar(&self.anatomy, &self.poses, &self.land, &goal);
        self.time += DT / self.anatomy.pace;
        let feet = self.dragon.legs.planted() > 0;
        if feet && self.touched.is_none() {
            self.touched = Some(self.time);
        }
        if feet && self.dragon.mode == Mode::Air && self.dragon.touch.slides.length() > 1.6 * unit(&self.anatomy) {
            self.slid += DT / self.anatomy.pace;
        }
        let places = self.dragon.places(&self.anatomy);
        for bump in &self.anatomy.bumps[..2] {
            let p = self.dragon.position + places.point(bump.body, bump.at).as_dvec3();
            let floor = self.land.floor(p);
            self.room = self.room.min(((p.y - floor.height) as f32 * floor.up.y - bump.radius) / self.anatomy.size);
        }
    }

    /// Goes on until something is so.
    fn until(&mut self, what: &str, steer: impl Fn(&Self) -> Steer, done: impl Fn(&Self) -> bool) {
        let from = self.time;
        while !done(self) {
            self.tick(steer(self));
            assert!(self.time < from + 30.0, "{what}: never happens");
        }
    }

    fn speed(&self) -> f32 {
        self.dragon.velocity.with_y(0.0).length() / unit(&self.anatomy)
    }

    /// How far its nose is up, in degrees.
    fn nose(&self) -> f32 {
        (self.dragon.turn * NORTH).y.asin().to_degrees()
    }
}

fn down(steep: f32) -> Vec3 {
    Quat::from_rotation_x(-steep.to_radians()) * NORTH
}

fn there(aim: Vec3) -> Steer {
    Steer { aim, ahead: 1.0, walk: NORTH, ..Default::default() }
}

#[test]
fn nobody_lands_on_its_belly() {
    let stops = Steer { aim: NORTH, walk: Vec3::ZERO, ..Default::default() };
    for share in SHARES {
        for (land, steepest) in [(Land::Slope(0.0), 25.0f32), (Land::Slope(0.12), 18.0), (Land::Slope(-0.1), 25.0)] {
            for steep in [2.5, 6.0, 12.0, 18.0, 25.0].into_iter().filter(|steep| *steep <= steepest) {
                if matches!(land, Land::Slope(up) if steep < 10.0 && up < 0.0) {
                    // The ground falls away faster than it comes down.
                    continue;
                }
                let way = down(steep);
                // The player does nothing but fly, or does something else in the last moment.
                for (what, last) in [
                    ("flies", there(way)),
                    ("looks level", there(NORTH)),
                    ("lets go", stops),
                    ("brakes", Steer { ahead: -1.0, ..stops }),
                    ("lands", Steer { up: -1.0, ..there(way) }),
                ] {
                    let up = if let Land::Slope(up) = land { up } else { 0.0 };
                    let what = format!("{:.0} kg, {steep} degrees down, {up} uphill, {what}", share * ADULT);
                    let mut trial = Trial::new(share, land, 12.0, way);
                    trial.until(&what, |_| there(way), |trial| trial.touched.is_some());
                    for _ in 0..(8.0 * trial.anatomy.pace / DT) as usize {
                        trial.tick(last);
                        assert!(!trial.dragon.crash.tumbles(), "{what}: it crashes");
                    }
                    assert!(trial.room > 0.0, "{what}: {:.2} sizes of room below it", trial.room);
                    assert!(trial.dragon.mode == Mode::Ground, "{what}: {:?}", trial.dragon.mode);
                }
            }
        }
    }
}

#[test]
fn whoever_is_too_fast_skids_and_then_runs() {
    for share in SHARES {
        let mut trial = Trial::new(share, Land::Slope(0.0), 8.0, down(8.0));
        let what = format!("{:.0} kg", share * ADULT);
        let steer = |_: &Trial| there(down(8.0));
        trial.until(&what, steer, |trial| trial.touched.is_some());
        let (from, fast) = (trial.dragon.position, trial.speed());
        assert!(fast > 7.5 && trial.nose() > 0.0, "{what}: comes in with {fast:.1}, nose {:.0}", trial.nose());
        let (mut before, mut least, mut most) = (fast, f32::MAX, f32::MIN);
        while trial.dragon.mode == Mode::Air {
            trial.tick(steer(&trial));
            assert!(trial.speed() < before + 0.05, "{what}: it gets faster");
            before = trial.speed();
            (least, most) = (least.min(trial.nose()), most.max(trial.nose()));
        }
        let far = (trial.dragon.position - from).length() as f32 / trial.anatomy.size;
        println!("{what}: slides for {:.1}, {far:.0} sizes until it runs with {before:.1}, nose {least:.0} to {most:.0}", trial.slid);
        assert!((0.8..4.0).contains(&trial.slid) && (8.0..50.0).contains(&far), "{what}");
        assert!((3.0..5.0).contains(&before) && least > -5.0 && most < 30.0, "{what}");
        // From there on it walks.
        for _ in 0..(3.0 * trial.anatomy.pace / DT) as usize {
            trial.tick(steer(&trial));
            assert!(trial.dragon.mode == Mode::Ground, "{what}: it takes off again");
        }
    }
}

#[test]
fn whoever_looks_up_flies_on() {
    for share in SHARES {
        for steep in [4.0, 10.0] {
            let what = format!("{:.0} kg, {steep} degrees down", share * ADULT);
            let mut trial = Trial::new(share, Land::Slope(0.0), 8.0, down(steep));
            trial.until(&what, |_| there(down(steep)), |trial| trial.touched.is_some());
            for _ in 0..(1.5 * trial.anatomy.pace / DT) as usize {
                trial.tick(there(down(-20.0)));
            }
            let high = trial.dragon.position.y as f32 / trial.anatomy.size;
            assert!(trial.dragon.mode == Mode::Air && trial.dragon.legs.planted() == 0 && high > 2.5, "{what}: {high:.1} high");
            assert!(trial.speed() > 6.5 && trial.room > 0.0, "{what}: {:.1} fast", trial.speed());
        }
    }
}

#[test]
fn whoever_flies_level_runs_over_a_hill_and_flies_on() {
    for share in SHARES {
        let size = Anatomy::new(share * ADULT).size;
        for claws in [false, true] {
            let what = format!("{:.0} kg, claws open {claws}", share * ADULT);
            let mut trial = Trial::new(share, Land::Hill(3.0 * size), 3.0, NORTH);
            trial.claws = claws;
            for _ in 0..(40.0 * trial.anatomy.pace / DT) as usize {
                trial.tick(there(NORTH));
                assert!(trial.dragon.mode == Mode::Air && !trial.dragon.crash.tumbles() && trial.speed() > 6.0, "{what}");
            }
            assert!(trial.touched.is_some() && trial.dragon.legs.planted() == 0, "{what}: it never touches the hill, or never leaves it");
            assert!(trial.room > 0.0, "{what}: {:.2} sizes of room below it", trial.room);
        }
    }
}

#[test]
fn open_claws_stay_ready_while_it_runs() {
    for share in SHARES {
        let what = format!("{:.0} kg", share * ADULT);
        let mut trial = Trial::new(share, Land::Slope(0.0), 8.0, down(8.0));
        trial.claws = true;
        trial.until(&what, |_| there(down(8.0)), |trial| trial.touched.is_some());
        for _ in 0..(4.0 * trial.anatomy.pace / DT) as usize {
            trial.tick(there(down(8.0)));
            let [left, right, ..] = trial.dragon.legs.feet;
            assert!(trial.dragon.mode == Mode::Air && !left.planted && !right.planted, "{what}: it lands");
        }
        assert!(trial.speed() > 7.5 && trial.room > 0.0, "{what}: {:.1} fast, {:.2} sizes of room", trial.speed(), trial.room);
        // Told to land it does that.
        trial.until(&what, |_| Steer { up: -1.0, ..there(NORTH) }, |trial| trial.dragon.mode == Mode::Ground);
    }
}

#[test]
fn no_foot_jumps_from_the_air_to_a_walk() {
    for (share, steep, claws) in SHARES.into_iter().flat_map(|share| [(share, 0.14, false), (share, 0.35, false), (share, 0.14, true)]) {
        let way = Vec3::new(0.0, -steep, -1.0).normalize();
        let mut trial = Trial::new(share, Land::Slope(0.0), 8.0, way);
        trial.claws = claws;
        let unit = unit(&trial.anatomy);
        let steer = Steer { aim: way, ahead: 1.0, walk: NORTH, ..Default::default() };
        // In the first tick it takes them to where they hang.
        trial.tick(steer);
        let mut most: f32 = 0.0;
        while trial.time < 12.0 {
            let before = trial.dragon.clone();
            trial.tick(steer);
            let off = |dragon: &Dragon, leg: usize| dragon.legs.feet[leg].at - dragon.position;
            for leg in 0..4 {
                most = most.max((off(&trial.dragon, leg) - off(&before, leg)).length() as f32 / (DT * unit));
            }
        }
        let kg = trial.anatomy.mass;
        println!("{kg:.0} kg, {steep} steep, claws {claws}: feet move with {most:.1} at most");
        // They swing at the speed of its flight, and hurry a little.
        assert!(most < 15.0, "{kg:.0} kg, {steep} steep, claws {claws}: a foot jumps with {most:.0}");
        assert!(claws || trial.dragon.mode == Mode::Ground);
    }
}
