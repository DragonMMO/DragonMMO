//! Drinking, from the first look at the water to the last gulp.
//!
//! The neck comes down in one sweep, its root first and the head last, and the chest leans after it. While the
//! lips are in the water the throat pumps. Then the head comes up, the water runs down the neck, and it goes
//! back for more, never quite to the same place and never for as long as before.
//!
//! Lengths are in sizes and times in the pace of the dragon, so all sizes drink alike. Only the necks of the
//! young are shorter than those of the bodies that move them, so they have to get down farther.

use dragon_core::glam::{DVec3, Mat3A, Quat, Vec3, Vec3A};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

use crate::anatomy::{Anatomy, BODIES, CHEST, HEAD, NECK, ROOT, SKULL};
use crate::dragon::{Dragon, Goal, Mode};
use crate::legs::level;
use crate::pilot::unit;
use crate::pose::Pose;
use crate::soar::Spring;
use crate::tree::{Places, turned};

/// Between the lips at the tip of the snout, in the model at rest.
pub const LIPS: Vec3A = Vec3A::new(0.0, 3.13, -4.36);
/// What the model of a hatchling is shorter by: up to the neck, along its lower and its upper half, and in the
/// head. See `Rig::shorten`.
const YOUNG: [Vec3A; 4] =
    [Vec3A::new(0.0, -0.043, 0.101), Vec3A::new(0.0, -0.430, 0.420), Vec3A::new(0.0, -0.282, 0.429), Vec3A::new(0.0, -0.057, -0.030)];
/// How long a neck with its head is from its root to the lips, for an adult and a hatchling, and which share of
/// that it stretches when it drinks at ease.
const LONG: [f32; 2] = [3.75, 2.70];
const EASY: [f32; 2] = [0.86, 0.90];
/// From the root of the tail to the root of the neck, along the back.
const BACK: f32 = 2.53;
/// How far the lips are under water, and how much deeper they go with each gulp.
const DEEP: f32 = 0.075;
const BOBS: f32 = 0.016;
/// How soon the lips settle in one place in the water.
const HOLDS: f32 = 3.2;
/// How long a gulp takes with the lips in the water, and one with the head up.
const GULPS: [f32; 2] = [1.65, 1.95];
/// The fewest gulps before the head comes up, and how many more it may be.
const DIP: [f32; 2] = [3.0, 3.0];
/// How long the head stays up, and how much longer that may be.
const RUNS: [f32; 2] = [4.2, 1.6];
/// How far the snout points down in the water, and how far it is lifted to swallow, in radians.
const SNOUT: f32 = -0.60;
const LIFTS: f32 = 0.50;
/// The joints of neck and head.
const JOINTS: usize = 6;
/// How it bends them to drink if nothing else matters, and the farthest that they turn.
const BENT: [f32; JOINTS] = [-0.80, 0.0, -0.42, 0.0, 0.30, 0.0];
const STOPS: [f32; JOINTS] = [0.88, 0.70, 0.88, 0.70, 0.88, 0.60];

/// What a dragon is doing about its thirst.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum Stage {
    #[default]
    Rests,
    /// On its way to the water, with its feet or with its neck.
    Comes,
    Gulps,
    /// With its head up, while the water runs down.
    Swallows,
}

/// What it remembers of that from tick to tick.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Drink {
    stage: Stage,
    /// Seconds in this stage.
    since: f32,
    /// Where it drinks, and how far beside that it is this time.
    at: DVec3,
    beside: Vec3,
    /// How far neck and head are down, how far the chest leans after them in radians, and how far the head is
    /// lifted to swallow.
    low: Spring,
    bow: Spring,
    lift: Spring,
    /// How firmly the lips stay where the water is, from 0 to 1.
    holds: Spring,
    /// Gulps so far, and how strong they are from 0 to 1.
    throat: [f32; 2],
    /// How many there will be before the head comes up.
    until: f32,
    /// How often the head was down since it came here, and a number that makes no two visits alike.
    dips: u32,
    luck: f32,
}

/// How neck and chest bend in one moment of that.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sip {
    /// Where the lips meet the water.
    pub at: DVec3,
    /// How far neck and head are down, and how firmly the lips stay there, from 0 to 1.
    pub low: f32,
    pub holds: f32,
    /// Radians that the chest leans down, that the head is lifted, and that it is tilted.
    pub bow: f32,
    pub lift: f32,
    pub tilt: f32,
}

/// How far it leans down in front for water that is so many sizes below the root of its neck.
fn bows(anatomy: &Anatomy, drop: f32) -> f32 {
    let long = lerp(LONG[0], LONG[1], anatomy.young());
    (0.075 + 0.55 * (drop / long - 0.57)).clamp(0.0, 0.19)
}

/// How far ahead of the root of its neck a dragon drinks at ease, in metres, and the farthest that it can. The
/// water is so many metres below that root while it stands. There is none if the water is too far down.
pub fn reach(anatomy: &Anatomy, drop: f32) -> Option<[f32; 2]> {
    let young = anatomy.young();
    let long = lerp(LONG[0], LONG[1], young);
    let drop = drop / anatomy.size;
    let down = drop - BACK * bows(anatomy, drop) + DEEP;
    let ahead = |share: f32| {
        let square = (share * long).powi(2) - down * down;
        (square > 0.35).then(|| square.sqrt() * anatomy.size)
    };
    Some([ahead(lerp(EASY[0], EASY[1], young))?, ahead(0.95)?])
}

/// How high the root of the neck is above the ground while a dragon stands, and how far ahead of its position,
/// in metres.
pub fn root(anatomy: &Anatomy) -> [f32; 2] {
    let at = (anatomy.hinges[NECK].at + Vec3A::Y * anatomy.stand) / anatomy.size;
    [at.y * anatomy.size, -at.z * anatomy.size]
}

impl Drink {
    /// Whether water runs into its mouth now.
    pub fn drinks(&self) -> bool {
        self.stage == Stage::Gulps && self.throat[1] > 0.3
    }

    /// Whether it does anything about its thirst, or its head is still on its way up.
    pub fn busy(&self) -> bool {
        self.stage != Stage::Rests || self.low != Spring::default() || self.lift != Spring::default() || self.bow != Spring::default()
    }

    /// How often its head was in the water since it came here.
    pub fn dips(&self) -> u32 {
        self.dips
    }

    /// Whether its head is up after a dip, or on its way up.
    pub fn swallows(&self) -> bool {
        self.stage == Stage::Swallows
    }

    /// Seconds that it has been on its way to the water.
    pub fn comes(&self) -> f32 {
        if self.stage == Stage::Comes { self.since } else { 0.0 }
    }

    fn enter(&mut self, stage: Stage) {
        (self.stage, self.since) = (stage, 0.0);
    }

    /// Another number between 0 and 1 for each dip.
    fn chance(&self, k: f32) -> f32 {
        (self.luck + (self.dips as f32 + 1.0) * k).fract()
    }

    /// Adds what others see of it.
    pub fn show(&self, pose: &mut Pose) {
        let [gulps, strong] = self.throat;
        pose.gulps = self.throat;
        // The lips part a little in the water, and close with each gulp.
        let parts = 0.07 + 0.13 * (0.5 - 0.5 * (gulps * TAU).cos());
        let wet = smoothstep(0.55, 0.95, self.low.at) * lerp(0.4, 1.0, strong);
        // With the head up, they only move with the throat.
        let up = 0.05 * strong * (0.5 - 0.5 * (gulps * TAU).cos());
        pose.gape = pose.gape.max(parts * wet).max(up * self.lift.at.clamp(0.0, 1.0));
    }
}

/// Neck and head as one sees them, from the root of the neck to the lips.
struct Chain {
    at: [Vec3A; JOINTS],
    axis: [Vec3A; JOINTS],
    skull: Mat3A,
    lips: Vec3A,
}

impl Chain {
    fn new(anatomy: &Anatomy, places: &Places, angles: &[f32; JOINTS], roll: f32) -> Self {
        let young = anatomy.young() * anatomy.size;
        let mut turn = places.turn[CHEST];
        let mut from = places.at[NECK] + turn * (YOUNG[0] * young);
        let mut this = Self { at: [from; JOINTS], axis: [Vec3A::ZERO; JOINTS], skull: turn, lips: from };
        for i in 0..JOINTS {
            let hinge = &anatomy.hinges[NECK + i];
            if i > 0 && i % 2 == 0 {
                from += turn * (hinge.offset + YOUNG[i / 2] * young);
            }
            (this.at[i], this.axis[i]) = (from, turn * hinge.axis);
            turn *= turned(hinge.axis, angles[i]);
        }
        this.skull = turn * turned(anatomy.hinges[SKULL].axis, roll);
        this.lips = from + this.skull * ((LIPS - ROOT) * anatomy.size - anatomy.hinges[SKULL].at + YOUNG[3] * young);
        this
    }

    /// How far the snout points up, and how that changes with each joint.
    fn pitch(&self) -> (f32, [f32; JOINTS]) {
        let ahead = -self.skull.z_axis;
        let up = ahead.y.clamp(-0.999, 0.999).asin();
        (up, self.axis.map(|axis| axis.cross(ahead).y / up.cos().max(0.2)))
    }
}

/// Solves a system of equations that is the same across its diagonal, with positive numbers there.
fn solve(mut a: [[f32; JOINTS]; JOINTS], mut b: [f32; JOINTS]) -> [f32; JOINTS] {
    for i in 0..JOINTS {
        for row in i + 1..JOINTS {
            let share = a[row][i] / a[i][i];
            for k in i..JOINTS {
                a[row][k] -= share * a[i][k];
            }
            b[row] -= share * b[i];
        }
    }
    for i in (0..JOINTS).rev() {
        let rest: f32 = (i + 1..JOINTS).map(|k| a[i][k] * b[k]).sum();
        b[i] = (b[i] - rest) / a[i][i];
    }
    b
}

/// The joints of neck and head that bring the lips to a place with the snout down. It is always the same for the
/// same place, so what moves smoothly there moves smoothly here.
fn bend(anatomy: &Anatomy, places: &Places, to: Vec3A) -> [f32; JOINTS] {
    /// How much the way of the snout counts, compared with the place of the lips.
    const SNOUTS: f32 = 0.05;
    /// And the ease of the joints that bend up and down, and of those that bend to the side. A neck that has too
    /// little room must not buckle to a side.
    const SOFT: [f32; 2] = [0.02, 0.45];
    // It turns to the water with its root most of all.
    let there = places.turn[CHEST].inverse() * (to - places.at[NECK]);
    let side = (-there.x).atan2((-there.z).max(0.3 * anatomy.size));
    let mut ease = BENT;
    for (i, share) in [(1, 0.62), (3, 0.28), (5, 0.10)] {
        ease[i] = side * share * anatomy.hinges[NECK + i].axis.y.signum();
    }
    let mut angles = ease;
    for _ in 0..9 {
        let chain = Chain::new(anatomy, places, &angles, 0.0);
        let miss = ((to - chain.lips) / anatomy.size).clamp_length_max(0.8);
        let arms: [Vec3A; JOINTS] = std::array::from_fn(|i| chain.axis[i].cross(chain.lips - chain.at[i]) / anatomy.size);
        let (pitch, tips) = chain.pitch();
        let mut a = [[0.0; JOINTS]; JOINTS];
        let mut b = [0.0; JOINTS];
        for i in 0..JOINTS {
            for k in 0..JOINTS {
                a[i][k] = arms[i].dot(arms[k]) + SNOUTS * tips[i] * tips[k];
            }
            let soft = SOFT[i % 2];
            a[i][i] += soft;
            b[i] = arms[i].dot(miss) + SNOUTS * tips[i] * (SNOUT - pitch) + soft * (ease[i] - angles[i]);
        }
        for (i, turn) in solve(a, b).into_iter().enumerate() {
            angles[i] = (angles[i] + turn.clamp(-0.6, 0.6)).clamp(-STOPS[i], STOPS[i]);
        }
    }
    angles
}

fn lips(anatomy: &Anatomy, places: &Places, angles: &[f32; BODIES]) -> Vec3 {
    Chain::new(anatomy, places, &std::array::from_fn(|i| angles[NECK + i]), angles[SKULL]).lips.into()
}

impl Pose {
    /// See [`Dragon::lips`].
    pub fn lips(&self, anatomy: &Anatomy) -> Vec3 {
        lips(anatomy, &self.places(anatomy), &self.angles)
    }
}

impl Dragon {
    /// Where its lips are, as one sees them, from its position.
    pub fn lips(&self, anatomy: &Anatomy) -> Vec3 {
        lips(anatomy, &self.places(anatomy), &self.angles)
    }

    /// Goes to the water and drinks as long as there is a place to drink from, and then lifts its head. Call it in
    /// each tick before the dragon moves.
    pub fn drink(&self, anatomy: &Anatomy, drink: &mut Drink, pool: Option<DVec3>, goal: &mut Goal) {
        let dt = TICK as f32;
        let (size, pace, unit) = (anatomy.size, anatomy.pace, unit(anatomy));
        let ease = |quick: f32| 1.0 - (-quick * dt / pace).exp();
        let leaves = goal.go != Vec3::ZERO || goal.leap || self.mode == Mode::Air;
        drink.since += dt;
        match pool {
            Some(at) if drink.stage == Stage::Rests => {
                (drink.at, drink.beside, drink.dips) = (at, Vec3::ZERO, 0);
                drink.luck = (at.x * 0.37 + at.z * 0.73).rem_euclid(1.0) as f32;
                drink.enter(Stage::Comes);
            }
            // Whoever swims drifts.
            Some(at) => drink.at += (at - drink.at) * f64::from(ease(2.0)),
            None if drink.stage == Stage::Gulps && !leaves => drink.enter(Stage::Swallows),
            None if drink.stage != Stage::Swallows || leaves => drink.enter(Stage::Rests),
            None => {}
        }

        let places = self.places(anatomy);
        let neck = self.position + places.at[NECK].as_dvec3();
        let ahead = Vec3::from(level(places.turn[CHEST]).z_axis * -1.0);
        let flat = (drink.at - neck).as_vec3().with_y(0.0);
        let way = flat.normalize_or(ahead);
        let turn = ahead.cross(way).y.atan2(ahead.dot(way));
        // As if it stood upright.
        let drop = (neck.y - drink.at.y) as f32 / size + BACK * drink.bow.at;
        let [easy, most] = reach(anatomy, drop * size).unwrap_or([1.2 * size; 2]);
        let mut ready = false;
        if matches!(drink.stage, Stage::Comes | Stage::Gulps) && pool.is_some() {
            let far = flat.length() - easy;
            let down = drink.low.at > 0.4;
            // It slows down on its last step, and its neck is on its way by then.
            ready = far < if down { (most - easy).max(0.2 * size) + 0.2 * size } else { 0.55 * size }
                && turn.abs() < if down { 1.0 } else { 0.6 };
            goal.look = (drink.at - self.position - places.at[HEAD].as_dvec3()).as_vec3().normalize_or(goal.look);
            if self.mode == Mode::Ground && drink.stage == Stage::Comes {
                if far > 0.12 * size {
                    goal.go = way * ((0.75 * far / size).clamp(0.16, 1.25) * unit);
                } else if turn.abs() > 0.25 {
                    // On the spot.
                    goal.go = way * (0.07 * unit);
                } else if far < -0.75 * size {
                    goal.back = 0.35 * unit;
                }
            }
        }

        match drink.stage {
            Stage::Comes if ready => {
                let to = drink.at + drink.beside.as_dvec3();
                let off = (self.position + self.lips(anatomy).as_dvec3() - to).as_vec3().length();
                if drink.low.at > 0.93 && off < 0.16 * size {
                    drink.until = drink.throat[0].floor() + (DIP[0] + DIP[1] * drink.chance(0.618)).round();
                    drink.dips += 1;
                    drink.enter(Stage::Gulps);
                }
            }
            Stage::Gulps if drink.throat[0] >= drink.until => drink.enter(Stage::Swallows),
            Stage::Swallows if drink.since > (RUNS[0] + RUNS[1] * drink.chance(0.381)) * pace => {
                let side = way.cross(Vec3::Y);
                let [right, on] = [drink.chance(0.755), drink.chance(0.570)].map(|x| x * 2.0 - 1.0);
                // To the other side than before.
                let right = (0.10 + 0.16 * right.abs()) * if drink.dips.is_multiple_of(2) { 1.0 } else { -1.0 };
                drink.beside = (side * right + way * (0.10 * on)) * size;
                drink.enter(if pool.is_some() { Stage::Comes } else { Stage::Rests });
            }
            _ => {}
        }

        // Neck and chest go down together. For a swallow they come up halfway if there is more to come.
        let more = pool.is_some();
        let (low, quick) = match drink.stage {
            Stage::Rests => (0.0, if leaves { 2.8 } else { 1.7 }),
            Stage::Comes => (f32::from(ready), 1.9),
            Stage::Gulps => (1.0, 1.9),
            Stage::Swallows => (if more { 0.34 } else { 0.10 }, 2.0),
        };
        drink.low.follow(low, quick / pace, 1.0, dt);
        drink.bow.follow(bows(anatomy, drop) * if more { low.max(0.55 * f32::from(low > 0.0)) } else { low }, 1.7 / pace, 1.0, dt);
        let lifts = drink.stage == Stage::Swallows && drink.since < (RUNS[0] - 0.9) * pace;
        drink.lift.follow(f32::from(lifts), 2.3 / pace, 0.9, dt);
        let wet = drink.stage == Stage::Gulps || drink.stage == Stage::Comes && ready && drink.low.at > 0.80;
        drink.holds.follow(f32::from(wet), if wet { HOLDS } else { 6.0 } / pace, 1.0, dt);

        // The throat pumps, a little faster at one time than at another.
        let time = drink.throat[0];
        let [strong, long] = match drink.stage {
            Stage::Gulps => [1.0, GULPS[0]],
            // The head comes up first.
            Stage::Swallows if drink.since > 0.8 * pace && drink.since < RUNS[0] * pace => [0.85, GULPS[1]],
            _ => [0.0, GULPS[1]],
        };
        drink.throat[1] += (strong - drink.throat[1]) * ease(4.0);
        if drink.throat[1] > 0.02 {
            let uneven = 1.0 + 0.16 * (1.7 * time + 9.0 * drink.luck).sin();
            drink.throat[0] += dt / (long * pace) * uneven;
        } else {
            // Nothing is on its way, so it can count from the start again.
            drink.throat = [drink.throat[0].fract(), 0.0];
        }

        if drink.low.at.abs() < 1e-3 && drink.lift.at.abs() < 1e-3 && drink.bow.at.abs() < 1e-4 && drink.stage == Stage::Rests {
            (drink.low, drink.lift, drink.bow, drink.holds) = Default::default();
            goal.sip = None;
            return;
        }
        if drink.stage == Stage::Swallows {
            // Over the water, and not at it.
            goal.look = (way + Vec3::Y * 0.08).normalize();
        }
        let gulp = (drink.throat[0] * TAU).sin() * drink.throat[1];
        let down = DEEP + BOBS * gulp;
        goal.sip = Some(Sip {
            at: drink.at + drink.beside.as_dvec3() - DVec3::Y * f64::from(down * size),
            low: drink.low.at,
            holds: drink.holds.at.clamp(0.0, 1.0),
            bow: drink.bow.at,
            lift: drink.lift.at * LIFTS + 0.03 * gulp * drink.lift.at,
            tilt: (drink.chance(0.819) - 0.5) * 0.16 * drink.low.at,
        });
    }

    /// Bends the aims of neck and head down to the water, or up to swallow.
    pub(crate) fn dips(&self, anatomy: &Anatomy, places: &Places, sip: &Sip, aim: &mut [f32; BODIES]) {
        let to = (sip.at - self.position).as_vec3a();
        if sip.low > 1e-3 {
            let bent = bend(anatomy, places, to);
            for (i, bent) in bent.into_iter().enumerate() {
                // The root of the neck goes first, and the head comes last.
                let late = [0.0, 0.07, 0.15][i / 2];
                let share = smoothstep(late, 0.85 + late, sip.low.min(1.0));
                aim[NECK + i] = lerp(aim[NECK + i], bent, share);
            }
        }
        aim[HEAD] = (aim[HEAD] + sip.lift).min(0.85);
        aim[NECK + 2] += 0.22 * sip.lift;
        aim[SKULL] += sip.tilt;
    }

    /// Keeps the lips in the water, whatever the rest of the body does.
    pub(crate) fn laps(&mut self, anatomy: &Anatomy, sip: &Sip, dt: f32) {
        if sip.holds < 1e-3 {
            return;
        }
        let places = self.places(anatomy);
        let before = self.angles;
        let mut angles = std::array::from_fn(|i| self.angles[NECK + i]);
        let chain = Chain::new(anatomy, &places, &angles, self.angles[SKULL]);
        let to = chain.lips + ((sip.at - self.position).as_vec3a() - chain.lips) * smoothstep(0.0, 1.0, sip.holds);
        for _ in 0..3 {
            let chain = Chain::new(anatomy, &places, &angles, self.angles[SKULL]);
            let miss = to - chain.lips;
            let arms: [Vec3A; JOINTS] = std::array::from_fn(|i| chain.axis[i].cross(chain.lips - chain.at[i]));
            let mut sum = Mat3A::from_diagonal(Vec3::splat((0.10 * anatomy.size).powi(2)));
            for arm in arms {
                sum += Mat3A::from_cols(arm * arm.x, arm * arm.y, arm * arm.z);
            }
            let share = sum.inverse() * miss;
            for (i, arm) in arms.into_iter().enumerate() {
                angles[i] = (angles[i] + arm.dot(share).clamp(-0.3, 0.3)).clamp(-0.9, 0.9);
            }
        }
        let most = 2.5 / anatomy.pace * dt;
        for (i, angle) in angles.into_iter().enumerate() {
            let i = NECK + i;
            let moved = (angle - before[i]).clamp(-most, most);
            self.angles[i] = before[i] + moved;
            self.rates[i] += moved / dt;
        }
    }
}

/// How the trunk leans for that, on top of how it is turned.
pub(crate) fn leans(goal: &Goal) -> Quat {
    Quat::from_rotation_x(-goal.sip.map_or(0.0, |sip| sip.bow))
}

const _: () = assert!(HEAD == NECK + 4 && SKULL == NECK + JOINTS && BACK > 0.0);
