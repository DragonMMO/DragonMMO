//! Dragons that catch something, carry it and eat it, over a plain.

use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::anatomy::{ADULT, GRAVITY, HATCHLING, HEAD, NECK, SKULL};
use flight::grasp::{AIR, throw};
use flight::pilot::unit;
use flight::{Anatomy, Around, Dragon, Floor, Limb, Mode, Poses, Prey, Steer};

const NORTH: Vec3 = Vec3::NEG_Z;
const DT: f32 = 1.0 / 60.0;
/// Dragons of all ages, as shares of the weight of an adult.
const SHARES: [f32; 4] = [HATCHLING / ADULT, 0.2, 0.5, 1.0];
/// Metres per second of a sheep that runs away.
const FLEES: f32 = 9.5;

/// A level plain.
struct Plain;

impl Around for Plain {
    fn floor(&self, _: DVec3) -> Floor {
        Floor { height: 0.0, up: Vec3::Y }
    }
}

/// A dragon and a sheep.
struct Hunt {
    poses: Poses,
    anatomy: Anatomy,
    dragon: Dragon,
    prey: Prey,
    held: Option<Limb>,
    /// How far the paw or the jaws were from the sheep when they took hold, in sizes.
    gap: f32,
    /// The hardest hit against the ground, and the fastest joint of neck and head, in radians in the pace of the dragon.
    hit: f32,
    quick: f32,
    time: f32,
}

impl Hunt {
    /// The dragon flies north, `high` metres above the ground, or stands there.
    fn new(share: f32, high: Option<f32>) -> Self {
        let poses = ron::from_str::<Poses>(include_str!("../../../assets/data/poses.ron")).unwrap().check().unwrap();
        let anatomy = Anatomy::new(share * ADULT);
        let dragon = match high {
            Some(high) => Dragon::flying(DVec3::Y * f64::from(high), NORTH * (7.0 * unit(&anatomy)), Quat::IDENTITY),
            None => Dragon::standing(&anatomy, DVec3::ZERO, NORTH),
        };
        let prey = Prey { at: DVec3::ZERO, velocity: Vec3::ZERO, falls: false, thick: 0.28, mass: 70.0, ground: Vec3::Y };
        let mut hunt = Self { poses, anatomy, dragon, prey, held: None, gap: 0.0, hit: 0.0, quick: 0.0, time: 0.0 };
        for _ in 0..hunt.ticks(3.0) {
            hunt.tick(Steer { aim: NORTH, ahead: 1.0, ..Default::default() }, false);
        }
        hunt.time = 0.0;
        hunt
    }

    /// Puts the sheep somewhere on the ground, in sizes ahead of the dragon and to its right.
    fn sheep(mut self, ahead: f32, right: f32, velocity: Vec3) -> Self {
        let size = f64::from(self.anatomy.size);
        self.prey.at = self.dragon.position.with_y(0.75) + DVec3::new(f64::from(right), 0.0, -f64::from(ahead)) * size;
        self.prey.velocity = velocity;
        self
    }

    fn ticks(&self, seconds: f32) -> usize {
        (seconds * self.anatomy.size.sqrt() / DT) as usize
    }

    fn tick(&mut self, steer: Steer, hunts: bool) {
        let before = self.dragon.pose();
        let mut goal = steer.goal(&self.dragon, &self.anatomy);
        let prey = (hunts && self.held.is_none()).then_some(self.prey);
        self.dragon.hunt(&self.anatomy, &Plain, prey.as_ref(), &mut goal);
        self.dragon.soar(&self.anatomy, &self.poses, &Plain, &goal);
        self.time += DT;
        if let Some(limb) = self.held {
            let at = self.dragon.position + self.dragon.hold(&self.anatomy, limb).0.as_dvec3();
            self.prey.velocity = ((at - self.prey.at) / f64::from(DT)).as_vec3();
            self.prey.at = at;
        } else {
            if self.prey.falls {
                self.prey.velocity -= (Vec3::Y * GRAVITY + self.prey.velocity * (AIR * self.prey.velocity.length())) * DT;
            }
            self.prey.at += (self.prey.velocity * DT).as_dvec3();
        }
        if prey.is_some()
            && let Some((limb, gap)) = self.dragon.catches(&self.anatomy, &self.prey)
        {
            (self.held, self.gap) = (Some(limb), gap.length() / self.anatomy.size);
        }

        // Nothing jumps.
        let now = self.dragon.pose();
        self.hit = self.hit.max(self.dragon.hit);
        for (i, (a, b)) in before.angles.iter().zip(&now.angles).enumerate() {
            let quick = (a - b).abs() / DT * self.anatomy.pace;
            assert!(quick < 9.0, "{:.0} kg: hinge {i} jumps with {quick:.1} at {:.2} s", self.anatomy.mass, self.time);
            if (NECK..=SKULL).contains(&i) {
                self.quick = self.quick.max(quick);
            }
        }
    }

    /// Goes on with a player who looks at the sheep and holds the key, until the dragon has it.
    fn hunt(&mut self, seconds: f32) -> Option<Limb> {
        for _ in 0..self.ticks(seconds) {
            let look = (self.prey.at - self.dragon.position).as_vec3().normalize();
            self.tick(Steer { aim: look, ..Default::default() }, true);
            if self.held.is_some() {
                break;
            }
        }
        self.held
    }

    /// The meal, with a player who steers in curves meanwhile. Gives how far the jaws were from the paw.
    fn eat(&mut self) -> f32 {
        let (mut gap, from) = (0.0, self.time);
        for _ in 0..self.ticks(20.0) {
            self.dragon.grasp.eat(&self.anatomy);
            let aim = Quat::from_rotation_y((0.8 * (self.time - from)).sin()) * NORTH;
            self.tick(Steer { aim, ahead: 1.0, walk: 0.5 * aim, ..Default::default() }, false);
            if let Some(paw) = self.dragon.grasp.passes() {
                let [a, b] = [paw, Limb::Jaws].map(|limb| self.dragon.hold(&self.anatomy, limb).0);
                gap = a.distance(b) / self.anatomy.size;
                self.dragon.grasp.pass(paw);
                self.held = Some(Limb::Jaws);
            }
            if self.dragon.grasp.swallowed(&self.anatomy)[1] >= 1.0 {
                self.dragon.grasp.done();
                self.held = None;
                return gap;
            }
        }
        panic!("{:.0} kg never swallows it", self.anatomy.mass);
    }
}

#[test]
fn it_snatches_a_sheep_from_the_ground_and_flies_on() {
    for share in SHARES {
        let (mut gaps, mut slowest, mut first) = (vec![], 0.0f32, 0);
        for high in [6.0, 12.0, 25.0, 50.0] {
            for (far, aside) in [(3.0, 0.0), (4.0, 0.7), (6.0, -1.5), (10.0, 0.0)] {
                for flees in [Vec3::ZERO, NORTH, Vec3::X] {
                    let size = Anatomy::new(share * ADULT).size;
                    let mut hunt = Hunt::new(share, Some(high * size)).sheep(high * far, high * aside, flees * FLEES);
                    let what = format!("{:.0} kg from {high} high and {far} far, {flees}", hunt.anatomy.mass);
                    let limb = hunt.hunt(40.0);
                    assert!(matches!(limb, Some(Limb::Right | Limb::Left)), "{what}: {limb:?}");
                    gaps.push(hunt.gap);
                    slowest = slowest.max(hunt.time / size.sqrt());
                    first += usize::from(hunt.time * 7.8 * unit(&hunt.anatomy) < 1.6 * high * far * size);
                    // And up again, without a break.
                    let ahead = hunt.dragon.velocity.with_y(0.0).normalize();
                    for _ in 0..hunt.ticks(4.0) {
                        hunt.tick(Steer { aim: ahead, ahead: 1.0, ..Default::default() }, false);
                    }
                    let up = hunt.dragon.position.y as f32 / size;
                    let fast = hunt.dragon.velocity.length() / unit(&hunt.anatomy);
                    assert!(hunt.hit == 0.0 && hunt.dragon.mode == Mode::Air, "{what}: hits the ground with {:.1}", hunt.hit);
                    assert!(up > 4.0 && fast > 6.0, "{what}: {up:.1} sizes high and {fast:.1} fast afterwards");
                }
            }
        }
        let (mean, worst) = (gaps.iter().sum::<f32>() / gaps.len() as f32, gaps.iter().copied().fold(0.0, f32::max));
        println!(
            "{:.0} kg: {first} of {} at the first try, the slowest in {slowest:.0} s, {mean:.2} sizes off, at most {worst:.2}",
            share * ADULT,
            gaps.len()
        );
        assert!(mean < 0.12 && worst < 0.7);
    }
}

#[test]
fn its_neck_darts_out_on_the_ground() {
    for share in SHARES {
        for far in [3.0, 5.0, 8.0, 20.0] {
            for angle in [0.0f32, 1.0, 2.6, -2.0] {
                for flees in [0.0, 6.0] {
                    let way = Vec3::new(angle.sin(), 0.0, -angle.cos());
                    let mut hunt = Hunt::new(share, None).sheep(far * angle.cos(), far * angle.sin(), way * flees);
                    let limb = hunt.hunt(30.0);
                    assert!(limb == Some(Limb::Jaws), "{:.0} kg, {far} far at {angle}, {flees}: {limb:?}", hunt.anatomy.mass);
                    assert!(
                        hunt.gap < 0.5 && hunt.dragon.mode == Mode::Ground && hunt.hit == 0.0,
                        "{:.0} kg, {far} far at {angle}, {flees}: {:.2} off",
                        hunt.anatomy.mass,
                        hunt.gap
                    );
                }
            }
        }
    }
}

#[test]
fn it_tosses_a_sheep_up_and_catches_it_again() {
    for share in SHARES {
        for speed in [0.0, 1.0] {
            let mut hunt = Hunt::new(share, Some(300.0));
            // It got one before.
            hunt.prey.at = hunt.dragon.position + hunt.dragon.hold(&hunt.anatomy, Limb::Jaws).0.as_dvec3();
            hunt.dragon.grasp.take(Limb::Jaws, 0.02);
            hunt.held = Some(Limb::Jaws);
            let ahead = Steer { aim: NORTH, ahead: speed, ..Default::default() };
            for _ in 0..hunt.ticks(1.0) {
                hunt.tick(ahead, false);
            }
            hunt.dragon.grasp.toss(&hunt.anatomy);
            while !hunt.dragon.grasp.tossed() {
                hunt.tick(ahead, false);
            }
            hunt.dragon.grasp.free(Limb::Jaws);
            hunt.held = None;
            hunt.prey.falls = true;
            hunt.prey.velocity = throw(&hunt.anatomy, hunt.dragon.velocity);
            let from = hunt.time;
            for _ in 0..hunt.ticks(0.5) {
                hunt.tick(ahead, false);
            }
            let limb = hunt.hunt(8.0);
            println!("{:.0} kg has it back after {:.1} s, {:.2} off", hunt.anatomy.mass, hunt.time - from, hunt.gap);
            assert!(limb == Some(Limb::Jaws), "{:.0} kg, {speed}: {limb:?}", hunt.anatomy.mass);
        }
    }
}

#[test]
fn it_eats_while_it_flies_and_walks() {
    for share in SHARES {
        for flies in [true, false] {
            let size = Anatomy::new(share * ADULT).size;
            let mut hunt = Hunt::new(share, flies.then_some(25.0 * size));
            hunt = hunt.sheep(if flies { 90.0 } else { 6.0 }, 0.0, Vec3::ZERO);
            assert!(hunt.hunt(20.0).is_some());
            (hunt.quick, hunt.time) = (0.0, 0.0);
            let gap = hunt.eat();
            println!("{:.0} kg, flies {flies}: swallows it after {:.1} s, {gap:.3} off", hunt.anatomy.mass, hunt.time);
            assert!(gap < 0.05 && hunt.time < 6.0 && hunt.quick < 5.0 && hunt.hit == 0.0);
            assert!((hunt.dragon.mode == Mode::Air) == flies);
            // Then there is nothing left of it, but a lump that slides down.
            assert!(hunt.dragon.grasp.gulp > 0.0 && !hunt.dragon.grasp.eats());
            for _ in 0..hunt.ticks(6.0) {
                hunt.tick(Steer { aim: NORTH, ahead: 1.0, ..Default::default() }, false);
            }
            assert!(hunt.dragon.grasp.gulp == 0.0 && hunt.dragon.grasp.gape < 0.02 && hunt.dragon.angles[HEAD].is_finite());
        }
    }
}

#[test]
fn whoever_does_not_hunt_moves_as_always() {
    for share in SHARES {
        let mut hunt = Hunt::new(share, Some(40.0));
        let (poses, anatomy, mut other) = (hunt.poses.clone(), Anatomy::new(share * ADULT), hunt.dragon.clone());
        for i in 0..1200 {
            let aim = Quat::from_rotation_y((0.01 * i as f32).sin()) * NORTH;
            let steer = Steer { aim, ahead: (i / 200 % 2) as f32, up: if i > 700 { -1.0 } else { 0.0 }, ..Default::default() };
            let goal = steer.goal(&other, &anatomy);
            other.soar(&anatomy, &poses, &Plain, &goal);
            hunt.tick(steer, false);
            assert!(other == hunt.dragon, "tick {i} differs");
        }
    }
}
