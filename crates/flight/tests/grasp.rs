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
        let poses = flight::Poses::new(
            &defs::Definitions::read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"))).unwrap(),
        );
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
        let mut goal = steer.goal(&self.dragon, &self.anatomy, &self.poses.feel);
        let open = hunts && self.held.is_none();
        let prey = open.then_some(self.prey);
        self.dragon.hunt(&self.anatomy, &Plain, open, prey.as_ref(), &mut goal);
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

    /// Metres that the shoulders are above the ground, compared with its size.
    fn high(&self) -> f32 {
        self.dragon.above * self.anatomy.span / self.anatomy.size
    }

    /// Flies on with a player who holds the key, until the dragon has the sheep or is past it. They look at a
    /// place so many sizes beside the sheep, or fly level to the north.
    fn pass(&mut self, look: Option<f32>, burst: bool) -> Option<Limb> {
        for _ in 0..self.ticks(60.0) {
            let to = (self.prey.at - self.dragon.position).as_vec3();
            if to.dot(self.dragon.ahead()) < -2.0 * self.anatomy.size || self.held.is_some() {
                break;
            }
            let aim = look.map_or(NORTH, |aside| (to + Vec3::X * aside * self.anatomy.size).normalize());
            self.tick(Steer { aim, ahead: 1.0, burst, ..Default::default() }, true);
        }
        self.held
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

    /// Brakes until it stands in the air.
    fn stand(&mut self) {
        while self.dragon.velocity.with_y(0.0).length() > 0.5 * unit(&self.anatomy) {
            self.tick(Steer { aim: NORTH, ahead: -1.0, ..Default::default() }, false);
        }
    }

    /// The meal, with a player who steers in curves meanwhile. Gives how far the jaws were from the paw.
    fn eat(&mut self) -> f32 {
        let (mut gap, from) = (0.0, self.time);
        for _ in 0..self.ticks(20.0) {
            self.dragon.grasp.eat(&self.anatomy);
            let way = Quat::from_rotation_y((0.8 * (self.time - from)).sin()) * NORTH;
            // Up from the ground again.
            let aim = way.with_y(0.15).normalize();
            self.tick(Steer { aim, ahead: 1.0, walk: 0.5 * way, ..Default::default() }, false);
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

/// Runs a test for all sizes at the same time.
fn each(test: impl Fn(f32) + Sync) {
    std::thread::scope(|s| {
        for share in SHARES {
            let test = &test;
            s.spawn(move || test(share));
        }
    });
}

#[test]
fn open_claws_leave_the_flight_alone() {
    each(|share| {
        // Nothing is there, or it is too far below, or too far to the side.
        for sheep in [None, Some((30.0, 0.0)), Some((8.0, 0.0)), Some((3.2, 3.5))] {
            let size = Anatomy::new(share * ADULT).size;
            // Close to the ground closed claws would get ready to land.
            let (high, aside) = sheep.unwrap_or((60.0, 0.0));
            let mut hunt = Hunt::new(share, Some(high * size)).sheep(60.0, aside, Vec3::ZERO);
            let (poses, anatomy, mut other) = (hunt.poses.clone(), Anatomy::new(share * ADULT), hunt.dragon.clone());
            for i in 0..hunt.ticks(24.0) {
                let t = i as f32 * DT / size.sqrt();
                // Straight over the sheep. Without one it climbs, stands in the air, dives, brakes, sinks and flies curves.
                let steer = if sheep.is_some() {
                    Steer { aim: NORTH, ahead: 1.0, ..Default::default() }
                } else {
                    let aim = Quat::from_rotation_y((0.5 * t).sin()) * Vec3::new(0.0, 0.5 * (0.9 * t).sin(), -1.0).normalize();
                    let [ahead, up] = [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [-1.0, 0.0], [0.0, -1.0], [1.0, 0.0]][(t / 4.0) as usize % 6];
                    Steer { aim, ahead, up, walk: Vec3::X * 0.5, burst: t > 12.0 }
                };
                let goal = steer.goal(&other, &anatomy, &poses.feel);
                other.soar(&anatomy, &poses, &Plain, &goal);
                if sheep.is_some() {
                    hunt.tick(steer, true);
                } else {
                    let before = hunt.dragon.grasp.grip[0];
                    let mut goal = steer.goal(&hunt.dragon, &anatomy, &poses.feel);
                    hunt.dragon.hunt(&anatomy, &Plain, true, None, &mut goal);
                    hunt.dragon.soar(&anatomy, &poses, &Plain, &goal);
                    assert!(hunt.dragon.grasp.grip[0] <= before, "claws only open");
                }
                let (a, b) = (&hunt.dragon, &other);
                assert!(a.position == b.position && a.velocity == b.velocity && a.turn == b.turn, "{share}, {sheep:?}: {t:.2} s differs");
            }
            // Both claws are open, and further down and ahead than tucked in.
            assert!(hunt.held.is_none() && hunt.dragon.grasp.grip.iter().all(|grip| *grip < -0.95));
            for leg in 0..2 {
                let [open, tucked] = [&hunt.dragon, &other].map(|dragon| dragon.legs.feet[leg].local / size);
                assert!(open.y < tucked.y - 0.6 && open.z < tucked.z - 0.2, "{share}: {open} {tucked}");
            }
        }
    });
}

#[test]
fn whoever_flies_low_over_a_sheep_gets_it() {
    each(|share| {
        let (mut gaps, mut dips) = (vec![], 0.0f32);
        // Level at a height, or down from higher up with a look at the sheep.
        for (look, high) in [(false, 3.0), (false, 3.5), (false, 4.0), (true, 3.2), (true, 6.0), (true, 15.0), (true, 30.0)] {
            for burst in [false, true] {
                for aside in [0.0, 0.6, -1.0] {
                    for flees in [Vec3::ZERO, NORTH] {
                        let size = Anatomy::new(share * ADULT).size;
                        let far = if high > 10.0 { 4.0 * high } else { 45.0 };
                        let mut hunt = Hunt::new(share, Some(high * size)).sheep(far, if look { 0.0 } else { aside }, flees * FLEES);
                        let what = format!("{:.0} kg, looks {look}, {high} high, {aside} aside, {burst}, {flees}", hunt.anatomy.mass);
                        let limb = hunt.pass(look.then_some(aside), burst);
                        assert!(matches!(limb, Some(Limb::Right | Limb::Left)), "{what}: {limb:?}");
                        // Whoever only looks at the sheep until the end scrapes over the ground there. That doesn't stop them.
                        let hit = hunt.hit / unit(&hunt.anatomy);
                        assert!(hit < if look { 4.5 } else { 0.01 }, "{what}: hits the ground with {hit:.1}");
                        assert!(hunt.dragon.mode == Mode::Air && !hunt.dragon.crash.tumbles(), "{what}: it crashes");
                        gaps.push(hunt.gap);
                        dips = dips.max(hunt.dragon.grasp.dipped());
                    }
                }
            }
        }
        let (mean, worst) = (gaps.iter().sum::<f32>() / gaps.len() as f32, gaps.iter().copied().fold(0.0, f32::max));
        println!("{:.0} kg: {mean:.2} sizes off, at most {worst:.2}, dips by {dips:.2} at most", share * ADULT);
        assert!(mean < 0.12 && worst < 0.6 && dips < 1.6);
    });
}

#[test]
fn a_dip_is_small_and_ends_where_it_began() {
    each(|share| {
        for (high, aside) in [(3.0, 0.0), (3.4, 0.5), (4.0, -0.5)] {
            let size = Anatomy::new(share * ADULT).size;
            let mut hunt = Hunt::new(share, Some(high * size)).sheep(45.0, aside, Vec3::ZERO);
            let (poses, anatomy, mut other) = (hunt.poses.clone(), Anatomy::new(share * ADULT), hunt.dragon.clone());
            let steer = Steer { aim: NORTH, ahead: 1.0, ..Default::default() };
            let (mut deepest, mut hardest, mut before) = (0.0f32, 0.0f32, 0.0);
            for _ in 0..hunt.ticks(6.0) {
                let goal = steer.goal(&other, &anatomy, &poses.feel);
                other.soar(&anatomy, &poses, &Plain, &goal);
                hunt.tick(steer, true);
                let off = (hunt.dragon.position - other.position).as_vec3() / size;
                let sinks = (hunt.dragon.velocity.y - other.velocity.y) / GRAVITY;
                hardest = hardest.max((sinks - before).abs() / DT);
                before = sinks;
                deepest = deepest.max(-off.y);
                // It never leaves its way to the side, and nobody is faster or slower for it.
                assert!(off.with_y(0.0).length() < 0.02 && off.y < 0.15, "{share}, {high}: {off}");
            }
            let off = (hunt.dragon.position - other.position).as_vec3().length() / size;
            println!(
                "{:.0} kg from {high}: dips by {deepest:.2} sizes with {hardest:.2} g, and ends {off:.3} beside its way",
                share * ADULT
            );
            assert!(hunt.held.is_some() && (0.2..1.6).contains(&deepest) && hardest < 1.5 && off < 0.2);
        }
    });
}

#[test]
fn it_takes_a_sheep_below_it_while_it_stands_in_the_air() {
    each(|share| {
        for (ahead, right) in [(2.0, 0.0), (1.2, 0.8), (2.3, -1.0)] {
            let size = Anatomy::new(share * ADULT).size;
            let mut hunt = Hunt::new(share, Some(4.0 * size));
            // The player goes down until it is low enough, and then holds it up there, as it sinks by itself. A dip
            // is not for them to hold up.
            let stays = |hunt: &Hunt| {
                let (high, rises) = (hunt.high() + hunt.dragon.grasp.dipped(), hunt.dragon.velocity.y / unit(&hunt.anatomy));
                Steer { aim: NORTH, up: (3.9 - high - 1.5 * rises).clamp(-1.0, 1.0), ..Default::default() }
            };
            hunt.stand();
            for _ in 0..hunt.ticks(14.0) {
                hunt.tick(stays(&hunt), false);
            }
            assert!(hunt.dragon.mode == Mode::Air);
            // From the chest, which is in front of the root of the tail.
            hunt = hunt.sheep(ahead + 1.25, right, Vec3::ZERO);
            for _ in 0..hunt.ticks(6.0) {
                let steer = stays(&hunt);
                hunt.tick(Steer { up: steer.up.max(0.0), ..steer }, true);
            }
            let hit = hunt.hit / unit(&hunt.anatomy);
            let what =
                format!("{:.0} kg, {ahead} ahead: {:.1} high, hit {hit:.2}, {:?}", hunt.anatomy.mass, hunt.high(), hunt.dragon.grasp);
            println!("{what}");
            assert!(hunt.held.is_some() && hunt.hit == 0.0, "{what}");
        }
    });
}

#[test]
fn it_sinks_onto_its_feet_with_open_claws_and_takes_what_is_below() {
    each(|share| {
        for below in [false, true] {
            let still = Steer { aim: NORTH, ..Default::default() };
            let size = Anatomy::new(share * ADULT).size;
            let mut hunt = Hunt::new(share, Some(8.0 * size));
            hunt.stand();
            for _ in 0..hunt.ticks(3.0) {
                hunt.tick(still, false);
            }
            assert!(hunt.dragon.mode == Mode::Air);
            hunt = hunt.sheep(if below { 3.0 } else { 200.0 }, 0.0, Vec3::ZERO);
            for _ in 0..hunt.ticks(14.0) {
                hunt.tick(still, true);
            }
            let (upright, hit) = ((hunt.dragon.turn * Vec3::Y).y, hunt.hit / unit(&hunt.anatomy));
            println!("{:.0} kg, {below}: {:?} with {hit:.2} units, {:?}", hunt.anatomy.mass, hunt.dragon.mode, hunt.held);
            assert!(hunt.dragon.mode == Mode::Ground && upright > 0.95 && hit < 0.9, "{upright:.2} upright, {hit:.2} units");
            assert!(hunt.held.is_some() == below, "{:?}", hunt.dragon.grasp);
        }
    });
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
            assert!(if flies { hunt.pass(Some(0.0), false) } else { hunt.hunt(20.0) }.is_some());
            (hunt.quick, hunt.time, hunt.hit) = (0.0, 0.0, 0.0);
            let gap = hunt.eat();
            println!(
                "{:.0} kg, flies {flies}: swallows it after {:.1} s, {gap:.3} off, touches the ground with {:.1}",
                hunt.anatomy.mass, hunt.time, hunt.hit
            );
            assert!(gap < 0.05 && hunt.time < 6.0 && hunt.quick < 5.0 && hunt.hit < 4.0 * unit(&hunt.anatomy));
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

/// The jaws close on the prey again and again, and it only gets deeper while they are open.
#[test]
fn prey_moves_only_while_the_jaws_are_open() {
    for share in SHARES {
        for prey in [20.0, 70.0, 110.0] {
            let mut hunt = Hunt::new(share, None);
            hunt.dragon.grasp.take(Limb::Jaws, prey / hunt.anatomy.mass);
            hunt.held = Some(Limb::Jaws);
            for _ in 0..hunt.ticks(1.0) {
                hunt.tick(Steer { aim: NORTH, ..Default::default() }, false);
            }
            let rest = hunt.dragon.grasp.gape;
            let (mut bites, mut opens, mut turn, mut before, mut was) = (0, true, 0.0f32, 0.0, rest);
            for tick in 0.. {
                hunt.dragon.grasp.eat(&hunt.anatomy);
                hunt.tick(Steer { aim: NORTH, ..Default::default() }, false);
                let (gape, [_, gone]) = (hunt.dragon.grasp.gape, hunt.dragon.grasp.swallowed(&hunt.anatomy));
                assert!(tick < 360 && gone >= before, "{:.0} kg, {prey} kg", hunt.anatomy.mass);
                // The jaws are quick, but never jump.
                assert!((gape - was).abs() < 0.2, "{:.0} kg, {prey} kg: from {was:.2} to {gape:.2}", hunt.anatomy.mass);
                // The very end of it is behind the teeth.
                if gone > before + 1e-4 && gone < 0.9 {
                    assert!(gape > 0.71 * rest, "{:.0} kg, {prey} kg slides through teeth, {gape:.2} open", hunt.anatomy.mass);
                }
                // `turn` is how far they were open when they last began to open or to close.
                turn = if opens { turn.max(gape) } else { turn.min(gape) };
                if (gape - turn).abs() > 0.12 {
                    bites += usize::from(opens && hunt.dragon.grasp.gulp == 0.0);
                    (opens, turn) = (!opens, gape);
                }
                (before, was) = (gone, gape);
                if gone >= 1.0 {
                    break;
                }
            }
            println!("{:.0} kg bites {prey} kg {bites} times", hunt.anatomy.mass);
            assert!((2..=5).contains(&bites));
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
            let goal = steer.goal(&other, &anatomy, &poses.feel);
            other.soar(&anatomy, &poses, &Plain, &goal);
            hunt.tick(steer, false);
            assert!(other == hunt.dragon, "tick {i} differs");
        }
    }
}
