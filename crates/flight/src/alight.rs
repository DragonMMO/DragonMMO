//! Coming down on the feet, however fast it still is.
//!
//! On ground that one can walk on, a dragon never lies on its belly. Its feet reach out in time, its nose comes up,
//! and its legs catch the body. Whoever is too fast to run skids then, with the claws in the ground and wings that beat
//! against its way, and runs on when it is slow enough. All this time it still flies: whoever looks up takes off
//! again, and whoever is slow walks. Its feet only push where they touch, so they never change a way through the air.
//! Legs can't catch everything. What is harder than that is a crash, see [`crate::crash`].
//!
//! Speeds are in units of the dragon here, see [`unit`], times in its pace and heights in its size.

use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{lerp, smoothstep};

use crate::anatomy::{Anatomy, CHEST, GRAVITY, LEGS};
use crate::crash::Touch;
use crate::dragon::{Around, Dragon, Goal, Mode};
use crate::legs::{Way, level};
use crate::pilot::unit;
use crate::poses::Manner;

/// Slower than this over the ground it walks.
pub(crate) const RUNS: f32 = 4.6;
/// Up to the first speed it runs, and from the second one on it skids. In between it goes on with what it does.
const SKIDS: [f32; 2] = [5.4, 6.4];
/// The least that ground points up where one can land.
const LEVEL: f32 = 0.82;
/// How high the root of the tail is when the feet carry it, how much lower it is when it skids, and how low the legs
/// can give at most, as shares of the height at which it stands.
const HIGH: f32 = 0.95;
const LOWER: f32 = 0.17;
const LEAST: f32 = 0.55;
/// Whoever goes down at least that steeply lands, and whoever has landed has to go up that steeply to take off again.
/// Everybody else only runs over what is in the way.
const LANDS: f32 = -0.03;
const LEAVES: f32 = 0.1;
/// How long it has pressed on its feet when they touch the ground, from 0 to 1.
const TOUCHES: f32 = 0.2;
/// How stiff the legs are, how hard they push at most, in weights, unless that is too little to catch it, and how hard
/// it comes down onto them again.
const STIFF: f32 = 5.0;
const PUSHES: f32 = 3.0;
const SINKS: f32 = 1.5;
/// When it stretches its legs and lifts its nose before it touches the ground.
const REACHES: [f32; 2] = [1.9, 0.6];
const FLARES: [f32; 2] = [2.4, 0.9];
/// How much later it does that when it brakes anyway.
const LATE: f32 = 0.3;
/// How hard its feet brake at a run and when it skids, in weights, how long it takes until they do, and how hard the
/// strongest part of a wingbeat brakes.
const BRAKES: f32 = 0.35;
const DIGS: f32 = 0.7;
const BEATS: f32 = 1.5;
const SETTLES: f32 = 1.1;
/// Faster than this over the ground it flies, and doesn't only stand in the air.
const FLIES: f32 = 2.4;
/// It changes the foot that throws up dust that often.
const TURNS: f32 = 0.09;

/// The ground below a dragon that flies, and what its feet do about it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Alight {
    /// Out of the ground. Zero if there is none that it could land on.
    pub up: Vec3,
    /// Metres from the ground to the root of the tail, straight down.
    high: f32,
    /// How far its legs are out, and how far its body is ready to touch the ground, from 0 to 1.
    pub legs: f32,
    pub flares: f32,
    /// How much it slides on its feet, and how hard its wings beat against its way, from 0 to 1.
    pub skids: f32,
    pub beats: f32,
    /// Whether its feet carry it, and whether it wants to be on the ground. Whoever wants to fly on only touches it.
    pub on: bool,
    pub stays: bool,
    /// Whether its claws are open for prey. It doesn't land then, unless it is told to.
    claws: bool,
}

impl Alight {
    /// How long it presses on its feet, from 0 to 1, one tick after it was `before`.
    pub fn rests(&self, anatomy: &Anatomy, before: f32, dt: f32) -> f32 {
        if self.stays { (before.max(TOUCHES) + dt / (SETTLES * anatomy.pace)).min(1.0) } else { 0.0 }
    }

    /// A way that goes up and down with the ground.
    pub fn along(&self, way: Vec3) -> Vec3 {
        (way.with_y(0.0) - Vec3::Y * (way.x * self.up.x + way.z * self.up.z) / self.up.y).normalize_or(way)
    }
}

impl Dragon {
    /// Whether open claws keep it off the ground. They do that while it flies. On the spot it sinks, and stands there in
    /// the end.
    pub(crate) fn skims(&self, anatomy: &Anatomy) -> bool {
        let flies = self.velocity.with_y(0.0).length() > FLIES * unit(anatomy);
        self.grasp.skims() && (flies || self.grasp.busy())
    }

    /// Looks at the ground below, and gets ready for it. `rested` is what it pressed on before, and `tumbles` the speed from
    /// which on a fall is a crash, here and below.
    pub(crate) fn alights(&self, anatomy: &Anatomy, around: &impl Around, goal: &Goal, rested: Vec3, tumbles: f32) -> Alight {
        let (unit, size) = (unit(anatomy), anatomy.size);
        let away = Alight::default();
        let flat = self.velocity.with_y(0.0).length() / unit;
        // A slow landing has its own way to put down the feet.
        if self.above * anatomy.span > 16.0 * size || (goal.land && flat < RUNS) {
            return away;
        }
        let turn = level(self.places(anatomy).turn[CHEST]);
        let from = self.position + DVec3::Y * f64::from(0.3 * size);
        let [a, b, c, d]: [f64; LEGS] = std::array::from_fn(|leg| {
            let foot = Vec3::from(turn * anatomy.feet[leg]).with_y(0.0);
            around.floor(from + foot.as_dvec3()).height
        });
        let (front, back) = (anatomy.feet[0], anatomy.feet[2]);
        let ahead = ((a + b - c - d) * 0.5) as f32 / (back.z - front.z);
        let right = ((a - b) as f32 / front.x + (c - d) as f32 / back.x) * 0.25;
        let up = (Vec3::Y + Vec3::from(turn.z_axis) * ahead - Vec3::from(turn.x_axis) * right).normalize();
        let ground = (c + d) * 0.5 + f64::from(ahead * back.z);
        // Deep water is for swimming.
        let wet = around.water(self.position).is_some_and(|water| water - ground > f64::from(0.4 * anatomy.stand));
        if up.y < LEVEL || wet {
            return away;
        }
        let high = (self.position.y - ground) as f32;
        let on = self.legs.planted() > 0 || self.legs.pace > 0.0 || rested.dot(up) > 0.02;
        let falls = -self.velocity.dot(up) / unit;
        let gap = (high - HIGH * anatomy.stand) * up.y / size;
        let soon = if falls > 0.05 { gap.max(0.0) / falls } else { f32::MAX };
        // Whoever brakes to land is slow in time, mostly.
        let soon = if goal.land { soon / LATE } else { soon };
        let near = |[from, to]: [f32; 2]| smoothstep(from, to, soon);
        // It still hopes to catch itself when that is too fast, but not much.
        let hopes = smoothstep(tumbles + 1.0, tumbles, falls);
        let (legs, flares) = if on { (1.0, 1.0) } else { (near(REACHES), near(FLARES) * hopes) };
        // Whoever flies this low has its legs half out.
        let legs = legs.max(0.6 * smoothstep(1.0, 0.2, gap));
        let (much, sat) = (goal.go.length().max(0.1), smoothstep(0.0, TOUCHES, rested.dot(up)));
        let (steep, out) = (goal.go.y / much, goal.go.dot(up) / much);
        let claws = self.skims(anatomy) && !goal.land;
        let stays = goal.land || (!claws && steep < lerp(LANDS, LEAVES, sat) && out < lerp(0.02, LEAVES, sat));
        let brakes = if stays { flares } else { 0.0 };
        // They only begin when it has touched the ground.
        let beats = if on { brakes * smoothstep(RUNS - 0.4, SKIDS[0], flat) } else { 0.0 };
        Alight { up, high, legs, flares, skids: brakes * smoothstep(RUNS, SKIDS[1], flat), beats, on, stays, claws }
    }

    /// Catches the body with the legs, and gives how fast it comes down onto them, in metres per second, if they do.
    pub(crate) fn catches_itself(&mut self, anatomy: &Anatomy, alight: &mut Alight, tumbles: f32, dt: f32) -> Option<f32> {
        let Alight { up, high, on, .. } = *alight;
        let flat = self.velocity.with_y(0.0).length() / unit(anatomy);
        alight.on = false;
        // Whoever is slow comes down by itself, or dips for something.
        let dips = !alight.claws || self.grasp.busy();
        if up == Vec3::ZERO || (flat < RUNS && !on && dips) {
            return None;
        }
        // How fast the ground comes closer, straight down.
        let rate = self.velocity.dot(up) / up.y;
        let full = anatomy.stand * HIGH * (1.0 - LOWER * alight.skids);
        let next = high + rate * dt;
        let leaves = if on { next > 1.06 * anatomy.stand } else { next > full || rate > 0.5 * unit(anatomy) };
        if leaves || -rate * up.y > tumbles * unit(anatomy) {
            return None;
        }
        let quick = STIFF / anatomy.pace;
        let off = full - high;
        // Whoever wants to stay lets itself down onto them.
        let least = if on && alight.stays { -SINKS } else { 0.0 };
        let push = (off * quick * quick - rate * 1.9 * quick).clamp(least * GRAVITY, PUSHES * GRAVITY);
        // They give as far as they can, and not farther.
        let room = (high - LEAST * anatomy.stand).max(0.04 * anatomy.size);
        let needs = rate.min(0.0).powi(2) / (2.0 * room);
        let mut after = rate + if rate < 0.0 { push.max(needs) } else { push } * dt;
        // They don't throw it up again.
        after = after.min(rate.max(0.45 * quick * off));
        self.velocity.y += after - rate;
        alight.on = true;
        Some(if on { 0.0 } else { (-rate * up.y).max(0.0) })
    }

    /// Brakes with feet and wings, moves the feet, and shows what they throw up. `rests` says how long it has pressed on
    /// them, and `beat` how hard its wings push right now, both from 0 to 1.
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn runs_out(
        &mut self,
        anatomy: &Anatomy,
        manner: &Manner,
        around: &impl Around,
        alight: &Alight,
        [rests, beat]: [f32; 2],
        turns: f32,
        dt: f32,
    ) {
        let (unit, pace) = (unit(anatomy), anatomy.pace);
        let flat = self.velocity.with_y(0.0);
        let speed = flat.length() / unit;
        let feet = lerp(BRAKES, DIGS, alight.skids) * smoothstep(0.0, 0.6, rests);
        let brakes = (feet + BEATS * alight.beats * beat) * GRAVITY * dt;
        let flat = flat - flat.clamp_length_max(brakes);
        // Its legs only have a say in how fast it comes down, and that stays.
        let rate = self.velocity.dot(alight.up) / alight.up.y;
        self.velocity = flat + Vec3::Y * (rate - (flat.x * alight.up.x + flat.z * alight.up.z) / alight.up.y);

        let places = self.places(anatomy);
        let floor = |p: DVec3| around.floor(p);
        let runs = self.legs.pace > 0.0;
        // Its front paws may have something else to do.
        let busy = alight.claws || self.grasp.carries();
        let before = [0, 1].map(|leg| self.legs.feet[leg]);
        if alight.skids > 0.0 && speed > SKIDS[usize::from(runs)] {
            self.legs.skid(anatomy, &places, self.position, flat, &floor, dt);
            // One foot after the other throws up dust.
            let feet = if busy { [2, 3, 2, 3] } else { [2, 1, 3, 0] };
            let leg = feet[(self.since / (TURNS * pace)) as usize % LEGS];
            self.touch = Touch { at: (self.legs.feet[leg].at - self.position).as_vec3(), out: alight.up, slides: flat };
        } else {
            if !runs {
                self.legs.begin(anatomy);
                self.legs.gallops();
            }
            self.legs.tread(anatomy, manner, &places, self.position, &Way { go: flat, turn: turns }, &floor, dt);
        }
        if busy {
            let (ran, pace) = ([2, 3].map(|leg| self.legs.feet[leg]), self.legs.pace);
            (self.legs.feet[0], self.legs.feet[1]) = (before[0], before[1]);
            self.legs.hang(anatomy, &places, self.position, alight.legs, dt);
            self.paws(anatomy, &places, &before, dt);
            (self.legs.feet[2], self.legs.feet[3], self.legs.pace) = (ran[0], ran[1], pace);
        }
    }

    /// What the body feels of its feet on the ground, where it came down with `falls` metres per second. Whoever is slow
    /// enough walks from here on. `rests` says how long it has pressed on them, from 0 to 1.
    pub(crate) fn touches_down(&mut self, anatomy: &Anatomy, alight: &Alight, falls: f32, rests: f32, tumbles: f32) {
        let unit = unit(anatomy);
        if falls > 0.3 * unit {
            self.hit = self.hit.max(falls);
            let at = [2, 3].map(|leg| (self.legs.feet[leg].at - self.position).as_vec3());
            self.touch = Touch { at: (at[0] + at[1]) * 0.5, out: alight.up, slides: self.velocity };
            // Neck, tail and wings still go down when the legs have the trunk.
            let places = self.places(anatomy);
            let hard = smoothstep(0.5, tumbles, falls / unit);
            self.whips(anatomy, &places, alight.up * (0.7 * falls), lerp(1.5, 5.0, hard));
        }
        // Whoever wants to walk on all four feet first takes what a paw has into its mouth.
        let brings = alight.stays && self.grasp.hands_over(anatomy, rests > 0.5);
        let slow = self.velocity.with_y(0.0).length() < RUNS * unit;
        if slow && !alight.claws && !brings {
            self.legs.height = self.position.y - f64::from(alight.high);
            self.legs.crouch = ((HIGH - alight.high / anatomy.stand) / 0.3).clamp(0.0, 1.0);
            self.change(Mode::Ground);
        }
    }
}
