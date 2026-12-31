//! Flight on key poses.
//!
//! One body with weight, lift and drag moves along a path. It leans into turns, trades height for
//! speed, and beats its wings as hard as it needs to. What it looks like follows from that: key poses
//! are blended by what it does, and neck, tail and wingtips come after like weights on springs.
//!
//! The other way to fly is [`Dragon::step`], where trained reflexes hold the body up with its wings.
//! Both change the same dragon, so it can go from one to the other in the middle of a wingbeat.
//!
//! Accelerations are in units of gravity here, speeds in those of [`unit`], and times in those of the
//! pace of the dragon. In these numbers dragons of all sizes are the same, but for their strength and
//! their [`crate::poses::Manner`].

use dragon_core::glam::{DVec3, Mat3, Quat, Vec3, Vec3A};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{ARM, Anatomy, BODIES, CHEST, GRAVITY, HAND, HEAD, NECK, PELVIS, SPINE, TAIL, WING};
use crate::dragon::{Around, CALM, Dragon, Goal, Mode, Moment, STEADY, WILLS, will};
use crate::pilot::{CRUISE, unit};
use crate::poses::{Key, Poses};
use crate::tree::Places;

const TAU: f32 = std::f32::consts::TAU;

/// The push of the air on a dragon with open wings, compared with its weight, for a speed of 1 and a
/// lift coefficient of 1. It is the same for all sizes, because weight and speed grow together.
const PRESSURE: f32 = 0.0322;
/// Drag of body and wings, and drag that comes with lift. Together they give a glide of 1 to 14.
const SHAPE: f32 = 0.0215;
const INDUCED: f32 = 0.054;
/// The most lift of still wings, and how much more there is while strong beats blow air over them.
const MOST: f32 = 1.65;
const BLOWN: f32 = 1.5;
/// Drag of wings that are held across the path.
const PARACHUTE: f32 = 0.9;
/// The steepest lean in a turn, in radians, and the most that wings carry, in weights.
const LEAN: f32 = 1.08;
const HOLDS: f32 = 2.7;
/// The same in and after a fast dive. No animal of this size could hold that, but a falcon can.
const BANKS: f32 = 1.38;
const PULLS: f32 = 6.5;
/// The least that they carry while it bends down, and when it throws itself into a dive.
const LEAST: f32 = 0.08;
const THROWS: f32 = -1.3;
/// The steepest dive, and the steepest climb out of one, in radians.
pub(crate) const NADIR: f32 = 1.4;
const ZENITH: f32 = 1.1;
/// How far below its shoulders nothing should be when it pulls out, in sizes.
const MARGIN: f32 = 3.8;
/// The same for one that takes something from the ground.
const SKIMS: f32 = 1.9;

/// How much of the strength for fast dives its wings have at a speed in units.
fn swift(speed: f32) -> f32 {
    smoothstep(8.5, 15.0, speed)
}
/// What moves a dragon while it flies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    /// A path through the air, and key poses that fit to it.
    #[default]
    Poses,
    /// Muscles, led by trained reflexes. Its wings are all that keeps it up.
    Reflexes,
}

/// Radians between the arms of the model at rest and the horizon.
pub const RAISED: f32 = 0.4226;
/// When in a beat the push is the strongest, and when it decides whether to beat again.
const STRONGEST: f32 = 0.22;
const DECIDES: f32 = 0.47;

/// How fast wings can lift a dragon that works that hard, before what it loses to drag, in units. An adult
/// is about 2.5 times as strong as on its reflexes, which is a cheat: with less it hardly gets up.
fn power(anatomy: &Anatomy, effort: f32) -> f32 {
    let steady = 1.2 * anatomy.growth.powf(-0.35);
    let burst = 2.9 * anatomy.growth.powf(-0.35);
    if effort < STEADY { steady * effort / STEADY } else { lerp(steady, burst, (effort - STEADY) / (1.0 - STEADY)) }
}

/// The push of a strong beat in level flight, in the same units. Whoever climbs beats deeper than that.
fn beats(anatomy: &Anatomy) -> f32 {
    1.11 * anatomy.growth.powf(-0.74)
}

/// How hard it works to climb, from 0 to 1, when it doesn't use all its strength.
pub const CLIMBS: f32 = 0.65;

/// Metres per second that it can climb, or has to sink, when it works that hard.
pub fn climb(anatomy: &Anatomy, effort: f32) -> f32 {
    (power(anatomy, effort) - 0.46) * unit(anatomy)
}

/// A value that follows another one like a weight on a spring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Spring {
    pub at: f32,
    pub speed: f32,
}

impl Spring {
    pub fn still(at: f32) -> Self {
        Self { at, speed: 0.0 }
    }

    /// `quick` is in radians per second. Less than 1 of `calm` lets it swing. No step is too long.
    pub fn follow(&mut self, aim: f32, quick: f32, calm: f32, dt: f32) -> f32 {
        let k = quick * quick * dt;
        self.speed = (self.speed + k * (aim - self.at)) / (1.0 + 2.0 * calm * quick * dt + k * dt);
        self.at += self.speed * dt;
        self.at
    }
}

/// The turn of a body that follows its path. At the start, and when a wall throws it back, the path has
/// another way than the body. The body keeps its turn then, and comes around in its own time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Settle {
    /// How far the body still is from where it should be turned.
    off: [Spring; 3],
    fresh: bool,
}

impl Default for Settle {
    fn default() -> Self {
        Self { off: [Spring::default(); 3], fresh: true }
    }
}

impl Settle {
    /// Turns the body for one tick. Gives how its spin changes, in radians per second squared.
    pub fn turn(&mut self, dragon: &mut Dragon, aim: Quat, quick: f32, pace: f32, dt: f32) -> Vec3 {
        let between = |from: Quat, to: Quat| {
            let turn = to * from.inverse();
            (if turn.w < 0.0 { -turn } else { turn }).to_scaled_axis()
        };
        let settle = |off: &mut [Spring; 3]| {
            let off = Vec3::from_array(std::array::from_fn(|i| off[i].follow(0.0, quick / pace, 1.0, dt)));
            (Quat::from_scaled_axis(off) * aim).normalize()
        };
        let mut turn = settle(&mut self.off);
        if self.fresh || between(dragon.turn, turn).length() > 4.0 / pace * dt {
            let (off, spin) = (between(aim, dragon.turn).to_array(), dragon.spin.clamp_length_max(2.0 / pace).to_array());
            self.off = std::array::from_fn(|i| Spring { at: off[i], speed: spin[i] });
            self.fresh = false;
            turn = settle(&mut self.off);
        }
        let spin = between(dragon.turn, turn) / dt;
        let whirl = (spin - dragon.spin) / dt;
        (dragon.turn, dragon.spin) = (turn, spin);
        whirl
    }
}

/// What the wings remember from tick to tick: how far each elbow is open, and how fast each hand opens.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Wings {
    elbow: [Spring; 2],
    fingers: [f32; 2],
}

impl Wings {
    pub fn new(dragon: &Dragon) -> Self {
        Self { elbow: dragon.elbow.map(Spring::still), fingers: [0.0; 2] }
    }

    /// Moves both wings towards their poses.
    pub fn follow(&mut self, dragon: &mut Dragon, keys: &[Key; 2], pace: f32, dt: f32) {
        for (side, key) in keys.iter().enumerate() {
            let wing = WING[side];
            let mut joint = |i: usize, aim: f32, quick: f32, calm: f32| {
                let mut spring = Spring { at: dragon.angles[i], speed: dragon.rates[i] };
                spring.follow(aim, quick / pace, calm, dt);
                (dragon.angles[i], dragon.rates[i]) = (spring.at, spring.speed);
            };
            joint(wing, key.up.to_radians() - RAISED, 9.0, 0.85);
            joint(wing + 1, key.back.to_radians(), 7.0, 0.85);
            joint(wing + ARM, key.pitch.to_radians(), 8.0, 0.9);
            // The hand is light and soft, so it comes a little late.
            joint(wing + HAND, key.hand.to_radians(), 6.0, 0.6);
            dragon.elbow[side] = self.elbow[side].follow(key.elbow, 7.0 / pace, 0.9, dt).clamp(0.0, 1.0);
            let mut open = Spring { at: dragon.open[side], speed: self.fingers[side] };
            dragon.open[side] = open.follow(key.open, 6.0 / pace, 0.9, dt).clamp(0.0, 1.0);
            self.fingers[side] = open.speed;
            // `twist` takes this away again.
            let tip = key.tip.to_radians() + 0.03;
            dragon.give[side] += (tip - dragon.give[side]) * (1.0 - (-6.0 * dt / pace).exp());
        }
    }
}

/// What flight on key poses remembers from tick to tick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Soar {
    /// Radians that it leans to the right, and those that it wants to.
    bank: Spring,
    lean: f32,
    /// How steeply it plans to climb, in radians.
    climb: Spring,
    /// What the wings carry, in weights.
    pull: Spring,
    /// Radians of the nose above the path.
    nose: Spring,
    settle: Settle,
    /// How fast the body rises and falls with the wingbeat. It is a part of the velocity.
    heave: Vec3,
    /// Radians per second that the path turns to the left, and up.
    turns: [f32; 2],
    /// Whether the wings beat, how much of the beat shows, and how strong it is.
    beats: bool,
    beating: Spring,
    strength: Spring,
    /// Beats since the last glide, and seconds that this glide lasts.
    count: u32,
    rest: f32,
    /// How much of these poses shows, and how much the wings steer into a turn.
    dive: Spring,
    stoop: Spring,
    brake: Spring,
    steers: Spring,
    /// The push of wings that are held across the path.
    drags: f32,
    /// Away from the rock that it touched a moment ago. This fades from a length of 1. And the side on
    /// which it gets around it, 1 or -1.
    wall: Vec3,
    around: f32,
    wings: Wings,
}

/// What moves the body in one tick.
struct Path {
    /// Which way it flies through the air, and out of its back.
    ahead: Vec3,
    up: Vec3,
    /// Through the air, in units.
    speed: f32,
    /// How it gets faster, in metres per second squared.
    faster: Vec3,
}

impl Soar {
    fn new(dragon: &Dragon, anatomy: &Anatomy) -> Self {
        let lean = -(dragon.turn * Vec3::X).y.clamp(-1.0, 1.0).asin();
        // Whoever leaps from the ground has its wings up, and goes on with a stroke.
        let ready = dragon.angles[WING[0]].min(dragon.angles[WING[1]]) + RAISED > 0.5;
        Self {
            bank: Spring { at: lean, speed: dragon.spin.dot(dragon.ahead()) },
            lean,
            climb: Spring::still(dragon.velocity.normalize_or_zero().y.asin()),
            pull: Spring::still(dragon.load.clamp(0.3, 1.5)),
            nose: Spring::default(),
            settle: Settle::default(),
            heave: Vec3::ZERO,
            turns: [0.0; 2],
            beats: ready,
            beating: Spring::still(f32::from(ready)),
            strength: Spring::still(1.0),
            count: 0,
            rest: 0.0,
            dive: Spring::default(),
            stoop: Spring::default(),
            brake: Spring::default(),
            steers: Spring::default(),
            drags: 0.0,
            wall: Vec3::ZERO,
            around: 1.0,
            wings: Wings::new(dragon),
        }
        .timed(anatomy)
    }

    fn timed(mut self, anatomy: &Anatomy) -> Self {
        let most = 3.0 / anatomy.pace;
        self.bank.speed = self.bank.speed.clamp(-most, most);
        self
    }

    /// Moves the dragon along its path for one tick.
    fn fly(&mut self, dragon: &mut Dragon, anatomy: &Anatomy, poses: &Poses, goal: &Goal, dt: f32) -> Path {
        let (unit, pace) = (unit(anatomy), anatomy.pace);
        let ease = |quick: f32| 1.0 - (-quick * dt / pace).exp();
        let manner = poses.manner(anatomy.growth);
        let mut core = dragon.velocity - self.heave;
        let air = core;
        // Too slow for still wings, it hangs on its beats and turns on the spot.
        let hangs = smoothstep(3.8, 2.4, air.length() / unit);
        let speed = (air.length() / unit).max(1.0);
        let facing = dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z);
        let to = goal.go.with_y(0.0).normalize_or(facing);
        let round = facing.cross(to).y.atan2(facing.dot(to)).clamp(-1.0, 1.0) * ease(1.5);
        let ahead = air.normalize_or(facing).lerp(Quat::from_rotation_y(round) * facing, hangs).normalize_or(facing);
        let level = ahead.with_y(0.0).normalize_or(facing);
        let left = Vec3::Y.cross(level);
        let up = ahead.cross(left);
        let (sin, cos) = (ahead.y, ahead.with_y(0.0).length().max(0.05));
        let pressure = PRESSURE * speed * speed;

        // Where it should go, as a turn to the left, a climb, and a speed.
        let wanted = goal.go.length() / unit;
        let to = goal.go.normalize_or(ahead);
        let flat = to.with_y(0.0).normalize_or(level);
        let turn = level.cross(flat).y.atan2(level.dot(flat));
        let slope = to.y.clamp(-0.99, 0.99);
        // Sharp turns are tighter when it is slower, and in a dive nobody brakes.
        let sharp = smoothstep(0.5, 1.3, turn.abs()) * smoothstep(-0.35, -0.1, slope);
        let late = lerp(wanted, wanted.min(CRUISE), sharp) - speed;

        // What it can do about its speed: work, or hold its wings across the path.
        // Nobody lets itself fall: whoever is too slow to glide beats its wings without being asked.
        let awake = goal.effort.clamp(0.0, 1.0).max(0.8 * hangs).min(STEADY + (1.0 - STEADY) * smoothstep(0.0, 0.12, dragon.reserve));
        let most = |effort: f32| (power(anatomy, effort) / speed).min(0.9);
        let carried = self.pull.at;
        let swift = swift(speed);
        let drag = SHAPE * pressure * (1.0 - 0.35 * self.dive.at - 0.35 * self.stoop.at) + INDUCED * carried * carried / pressure.max(0.15);
        // It only climbs as steeply as its strength and its spare speed allow, and nobody lets itself stall.
        // Whoever works to get faster doesn't dive for it, unless it is close to falling.
        let falls = lerp(0.12, 0.03, smoothstep(5.0, 5.8, speed) * (awake / STEADY).min(1.0));
        // Speed from a dive always carries it up again.
        let swing = (speed * speed - (1.1 * CRUISE).powi(2)).max(0.0) / 80.0;
        let can = most(awake) - drag - (0.12 * late).clamp(-0.25, falls) + swing;
        let rises = if goal.land { slope } else { slope.min(can.max(-0.5)) };
        // Whoever is too fast for a landing gives up speed for height, and doesn't work for it.
        let works = if goal.land { smoothstep(-0.55, -0.1, late) } else { 1.0 };
        // Down is fast enough without work, unless it is in a hurry: then it beats its wings into the dive.
        let hurries = if goal.land { 0.0 } else { smoothstep(3.0, 6.0, late) * smoothstep(13.0, 11.0, speed) };
        let push = drag + (0.25 * late).clamp(-0.4, 0.3) + rises.max(0.0) * works + rises.min(0.0) * (1.0 - hurries);
        let push = push.clamp(0.0, most(awake));
        let push = lerp(push, most(awake), hangs);
        // Shortly before it lands, it beats its wings against the way it flies.
        let low = smoothstep(7.0, 5.0, dragon.above * anatomy.span / anatomy.size);
        let against = if goal.land { low * smoothstep(6.2, 5.2, speed) * (1.0 - hangs) } else { 0.0 };
        let stops = goal.slow;
        let hard = if goal.land { 0.65 } else { 0.35 };
        let hardest = lerp(0.45, 1.3, swift);
        let brake =
            stops * ((-(hard * late).clamp(-hardest, 0.0) - rises.min(0.0) * stops - drag) / (PARACHUTE * pressure)).clamp(0.0, 0.85);
        self.drags += (if late < 0.0 { brake } else { 0.0 } - self.drags) * ease(1.5);

        // The push that bends its path up and to the side.
        let help = (self.beating.at * awake).max(self.brake.at * 0.85).clamp(0.0, 1.0);
        let highest = ((MOST + BLOWN * help) * pressure).clamp(0.1, lerp(HOLDS, PULLS, swift));
        // Into a dive it throws itself, and out of a fast one it pulls at once.
        let now = sin.clamp(-1.0, 1.0).asin();
        let dives = if goal.land { 0.0 } else { smoothstep(-0.25, -0.6, slope) * smoothstep(5.0, 6.5, speed) * (1.0 - stops) };
        // Whoever is about to take something from the ground pays attention.
        let urgent = swift.max(dives).max(dragon.grasp.dares);
        let least = lerp(LEAST, THROWS, dives);
        self.climb.follow(rises.clamp(-0.99, 0.99).asin(), lerp(1.8, 3.6, urgent) / pace, 1.0, dt);
        // It plans no bend that its wings can't give.
        self.climb.speed = self.climb.speed.clamp((least - cos) / (speed * pace), (highest - cos).max(0.0) / (speed * pace));
        let (off, bends) = (self.climb.at - now, self.climb.speed * pace);
        let lifts = cos + speed * (bends + lerp(0.5, 1.2, urgent) * off + 0.3 * (bends - self.turns[1] * pace));
        let lifts = lifts.clamp(least, highest);
        let steepest = (cos / (highest * 0.93).max(cos)).acos().min(lerp(LEAN, BANKS, swift));
        // A turn gets no more of its lift than a pull-out leaves, and in a dive it gets all of that.
        let spare = (0.87 * highest * highest - lifts * lifts).max(0.0).sqrt();
        let widest = lifts.max(0.5) * steepest.tan();
        let widest = lerp(widest, if dives > 0.0 { spare } else { widest.min(spare) }, urgent);
        let side = (speed * cos * 0.42 * manner.rolls * (turn - 1.5 * self.turns[0] * pace)).clamp(-1.0, 1.0) * widest;
        // First it leans over, and only then the push of its wings carries it around. Down and around at once
        // it rolls onto its side and beyond.
        let over = lifts.max(0.5 - 1.5 * dives * smoothstep(0.4, 1.5, side.abs()));
        self.lean += ((-side).atan2(over) - self.lean) * ease(4.0 * manner.rolls);
        let bank = self.bank.follow(self.lean, 1.5 * manner.rolls * lerp(1.0, 2.0, urgent) / pace, 0.95, dt);
        let pulls = (lifts * bank.cos() - side * bank.sin()).clamp(least.min(0.05), highest);
        let pull = self.pull.follow(pulls, lerp(2.4, 6.0, urgent) / pace, 0.9, dt);
        let up_now = up * bank.cos() - left * bank.sin();

        let usual = (beats(anatomy) / speed).min(0.9);
        let tempo = self.beat(dragon, anatomy, poses, push.max(0.8 * usual * against), usual, rises.max(0.2 * against), dt);
        let thrust = self.beating.at.clamp(0.0, 1.0) * push / self.share(push, usual).max(0.05);
        let thrust = thrust.min(most(awake)) * (1.0 - against);
        // No dive gets faster than that.
        let held = smoothstep(0.0, 1.5, speed - wanted) * smoothstep(1.2 * CRUISE, 1.5 * CRUISE, wanted) * (-1.3 * sin - drag).max(0.0);
        let slows = drag + held + PARACHUTE * pressure * self.drags + 0.16 * against * self.beating.at.clamp(0.0, 1.0);
        let faster = up_now * pull + ahead * (thrust - slows) - Vec3::Y;
        let strong = (0.6 + 0.9 * awake * anatomy.growth.powf(-0.3)).min(1.6);
        let mut wish = (goal.go.clamp_length_max(5.0 * unit) - air) / (1.5 * unit);
        self.wall *= 1.0 - ease(0.2);
        if let Some(out) = self.wall.try_normalize() {
            // Whoever hangs at a rock gets away from it, and around it on one side. Over it too, if it
            // doesn't want to go down.
            let over = if goal.land || goal.slow > 0.5 { Vec3::ZERO } else { Vec3::Y };
            let along = out.cross(Vec3::Y) * self.around;
            wish += (out * (0.5 - wish.dot(out).min(0.0)) + (along + over) * 0.5) * self.wall.length();
        }
        let hanging = (wish.clamp_length_max(0.6) + Vec3::Y).clamp_length_max(strong) - Vec3::Y;
        let faster = faster.lerp(hanging, hangs) * GRAVITY;
        core += faster * dt;
        let quick = GRAVITY / (speed * unit);
        self.turns = [pull * up_now.dot(left) / cos, pull * up_now.dot(up) - cos].map(|bends| bends * quick * (1.0 - hangs));

        // The body rises on the strokes of its wings.
        let round = TAU * tempo;
        let high = poses.heaves * manner.heaves * anatomy.size * self.strength.at * self.beating.at;
        let when = TAU * (dragon.beat / TAU - STRONGEST);
        let before = self.heave;
        let high = high * lerp(0.4, 1.0, smoothstep(4.0, 9.0, dragon.above * anatomy.span / anatomy.size));
        self.heave = up_now * (high * round * when.sin());
        dragon.velocity = core + self.heave;

        // What others need to know about its work.
        let steady = power(anatomy, STEADY);
        let work = push * speed;
        let effort =
            if work < steady { STEADY * work / steady } else { STEADY + (1.0 - STEADY) * (work - steady) / (power(anatomy, 1.0) - steady) };
        dragon.power += (effort.clamp(0.0, 1.0) - dragon.power) * ease(0.5);
        dragon.load = (pull * (1.0 + 0.9 * self.beating.at * self.strength.at * when.cos())).max(0.0);

        // Which poses fit.
        // Wings begin to close when it wants to go down, and close all the way in a steep fall. Whoever works
        // for speed closes them earlier. They open at once to pull out.
        let down = smoothstep(0.25, 0.70, -slope) * smoothstep(5.0, 8.0, speed) * (1.0 - self.beating.at.clamp(0.0, 1.0));
        let diving = down.max(smoothstep(0.30, 0.80, -sin) * smoothstep(7.5, 11.0, speed));
        let (from, to) = if goal.effort > 0.0 { (0.25, 0.55) } else { (0.45, 0.80) };
        let falling = smoothstep(from, to, (-sin).min(-slope)) * smoothstep(8.5, 12.0, speed);
        let quiet = smoothstep(1.9, 1.2, pull.max(lifts)) * (1.0 - stops);
        for (spring, aim) in [(&mut self.dive, diving * quiet), (&mut self.stoop, falling * quiet)] {
            spring.follow(aim, if aim > spring.at { 1.8 } else { 4.5 } / pace, 1.0, dt);
        }
        let flares = if goal.land { smoothstep(5.5, 4.2, speed) * smoothstep(1.1, 0.5, dragon.above) } else { 0.0 };
        let braking = (1.0 - (-5.0 * self.drags).exp()).max(flares).max(0.8 * hangs * awake.min(1.0));
        self.brake.follow(braking, 1.6 / pace, 1.0, dt);
        self.steers.follow(((self.lean - bank) * 1.6).clamp(-1.0, 1.0), 4.0 / pace, 0.9, dt);

        Path { ahead, up: up_now, speed, faster: faster + (self.heave - before) / dt }
    }

    /// The share of the time that the wings beat. Whoever needs little push glides in between.
    fn share(&self, push: f32, most: f32) -> f32 {
        (push / (0.30 * most)).clamp(0.5, 1.0)
    }

    /// Goes on with the wingbeat, and gives its tempo. It always ends a stroke that it began.
    #[expect(clippy::too_many_arguments)]
    fn beat(&mut self, dragon: &mut Dragon, anatomy: &Anatomy, poses: &Poses, push: f32, most: f32, rises: f32, dt: f32) -> f32 {
        let share = self.share(push, most);
        let wants = push > 0.02;
        let hard = (push / share / most).clamp(0.0, 1.0);
        // It climbs with deep beats, and the first one is already strong.
        let deep = if wants { smoothstep(0.05, 0.30, rises) } else { 0.0 };
        // No two beats are quite the same.
        let differs = ((self.count as f32 * 2.4).sin() + (self.count as f32 * 0.7 + 1.0).sin()) * 0.03;
        let quick = lerp(1.2, 3.0, deep) / anatomy.pace;
        self.strength.follow((0.46 + 0.66 * hard + 0.30 * deep) * (1.0 + differs), quick, 1.0, dt);
        let tempo = anatomy.beat * poses.manner(anatomy.growth).beats * (0.86 + 0.34 * self.strength.at) * (1.0 - differs);
        let before = dragon.beat / TAU;
        let mut at = before + tempo * dt;
        if self.beats && before < DECIDES && at >= DECIDES {
            self.count += 1;
            if !wants || (share < 0.98 && self.count % 7 >= 3 && self.count.is_multiple_of(2)) {
                self.beats = false;
                self.rest = if wants { 3.0 * (1.0 / share - 1.0) / tempo } else { 0.0 };
            }
        }
        if !self.beats {
            self.rest -= dt;
            if self.beating.at < 0.004 {
                at = poses.passes;
            }
            if wants && (self.rest <= 0.0 || share > 0.98) && self.beating.at < 0.3 {
                self.beats = true;
            }
        }
        dragon.beat = at.rem_euclid(1.0) * TAU;
        let quick = TAU * tempo * if self.beats { 1.5 } else { 1.0 };
        self.beating.follow(f32::from(self.beats), quick, 1.0, dt);
        tempo
    }

    /// The pose of one wing, where `side` is 0 for the right one.
    fn wing(&self, side: usize, speed: f32, beat: f32, body: &Key, poses: &Poses, time: f32) -> Key {
        let right = if side == 0 { 1.0 } else { -1.0 };
        let glide = &poses.glide;
        let free = 1.0 - 0.6 * self.beating.at.clamp(0.0, 1.0);
        let mut key =
            body.add(glide, &poses.beating(beat), self.strength.at * self.beating.at * (1.0 - 0.8 * self.dive.at.clamp(0.0, 1.0)));
        // It steers into a turn with both wings, and then holds the inner one a little closer.
        let (steers, leans) = (self.steers.at * right * free, self.bank.at.sin() * right * free);
        key = key.add(glide, &poses.sinks, steers.max(0.0) + 0.35 * leans.max(0.0));
        key = key.add(glide, &poses.rises, (-steers).max(0.0) + 0.25 * (-leans).max(0.0));
        let open = (1.0 - self.dive.at).clamp(0.0, 1.0);
        let gives = self.pull.at - 1.0;
        key.up += poses.gives * if gives > 1.5 { 1.5 + 0.35 * (gives - 1.5) } else { gives } * open;
        // Nothing alive is ever quite still.
        let wave = |pace: f32, shift: f32| (time * pace + shift + 1.9 * side as f32).sin() * speed.min(8.0) / 8.0 * open;
        key.up += 0.9 * wave(0.61, 0.0) + 0.5 * wave(1.07, 2.0);
        key.pitch += 0.8 * wave(0.83, 1.0);
        key.hand += 1.1 * wave(0.71, 0.6);
        key.elbow = (key.elbow + 0.012 * wave(0.47, 3.0)).clamp(0.12 * open, 1.0);
        key.open = key.open.clamp(0.12 * open, 1.0);
        key
    }

    /// Turns the body along its path, and moves every joint towards its pose.
    fn show(&mut self, dragon: &mut Dragon, anatomy: &Anatomy, poses: &Poses, goal: &Goal, path: &Path, dt: f32) {
        let pace = anatomy.pace;
        let beat = dragon.beat / TAU;
        let body = (poses.glide)
            .mix(&poses.slow, smoothstep(6.4, 4.6, path.speed))
            .mix(&poses.fast, smoothstep(8.8, 13.0, path.speed))
            .mix(&poses.dive, self.dive.at.clamp(0.0, 1.0))
            .mix(&poses.stoop, self.stoop.at.clamp(0.0, 1.0))
            .mix(&poses.pull, smoothstep(1.8, 4.0, self.pull.at) * smoothstep(9.0, 12.0, path.speed))
            .mix(&poses.brake, self.brake.at.clamp(0.0, 1.0));

        // The more lift the wings need, the higher the nose, and each stroke rocks it a little.
        let lift = self.pull.at / (PRESSURE * path.speed * path.speed);
        let rocks = 0.035 * self.beating.at * self.strength.at * (TAU * (beat - 0.34)).cos();
        let nose = ((lift - 0.5) * 0.14).clamp(-0.12, 0.22) + body.nose.to_radians();
        let nose = self.nose.follow(nose, 1.8 / pace, 1.0, dt) + rocks;
        let right = path.ahead.cross(path.up).normalize_or(Vec3::X);
        let tilt = Quat::from_axis_angle(right, nose);
        let aim = tilt * Quat::from_mat3(&Mat3::from_cols(right, right.cross(path.ahead), -path.ahead));
        let whirl = self.settle.turn(dragon, aim, 1.8, pace, dt);

        let keys = [0, 1].map(|side| self.wing(side, path.speed, beat, &body, poses, dragon.since / pace));
        self.wings.follow(dragon, &keys, pace, dt);
        let ease = 1.0 - (-5.0 * dt / pace).exp();
        dragon.spread += (1.0 - dragon.spread) * ease;
        for i in 0..WILLS {
            // Whoever takes over from here finds a quiet glide.
            let aim = match i {
                will::STROKE | will::FEATHER | will::PLANE => 0.0,
                will::TAIL_UP => keys[0].tail.to_radians(),
                will::LEGS => keys[0].legs,
                _ => CALM[i],
            };
            dragon.will[i] += (aim - dragon.will[i]) * ease;
        }

        let places = dragon.places(anatomy);
        // Close to the ground the tail stays level behind it, however high the nose is.
        let low = smoothstep(7.0, 3.5, dragon.above * anatomy.span / anatomy.size)
            * smoothstep(3.0, 6.0, dragon.since / pace).max(f32::from(goal.land));
        let steep = (-places.turn[PELVIS].z_axis.y).clamp(-0.8, 0.8).asin();
        let up = &mut dragon.will[will::TAIL_UP];
        *up = lerp(*up, up.max(steep + 0.10), low);
        let mut aim = dragon.posture(anatomy, goal, &places, dt);
        // A long body follows its path like a snake: the chest is ahead in a turn, and the tail behind.
        let bends = (self.turns[0] * pace * 1.6).clamp(-0.6, 0.6);
        for part in 0..4 {
            aim[TAIL + 2 * part + 1] = -bends * [0.30, 0.34, 0.34, 0.30][part];
        }
        // In a fall the air holds neck, body and tail in one line, like an arrow.
        let falls = self.stoop.at.clamp(0.0, 1.0);
        for i in 0..4 {
            aim[TAIL + 2 * i] = lerp(aim[TAIL + 2 * i], 0.0, falls);
            aim[TAIL + 2 * i + 1] *= 1.0 - 0.5 * falls;
        }
        for (i, straight) in [(NECK, -0.44), (NECK + 2, 0.12), (HEAD, 0.74)] {
            aim[i] = lerp(aim[i], straight, 0.8 * falls);
        }
        aim[HEAD] += 0.25 * self.dive.at.clamp(0.0, 1.0) * (1.0 - falls);
        dragon.grasp.nods(&mut aim);
        let faster = path.faster * (1.0 - 0.9 * self.dive.at.max(falls).clamp(0.0, 1.0));
        trail(dragon, anatomy, &places, &aim, faster, whirl, dt);
        dragon.bite(anatomy, dt);
    }
}

/// Moves back, neck and tail. The parts that hang far from the body lag behind when it turns or rises.
pub(crate) fn trail(dragon: &mut Dragon, anatomy: &Anatomy, places: &Places, aim: &[f32; BODIES], faster: Vec3, whirl: Vec3, dt: f32) {
    let pace = anatomy.pace;
    let whirl = Vec3A::from(whirl).clamp_length_max(3.0 / (pace * pace));
    let faster = Vec3A::from(faster).clamp_length_max(2.0 * GRAVITY);
    for i in SPINE..WING[0] {
        let (quick, calm, lags) = match i {
            SPINE..NECK => (5.0, 0.9, 0.0),
            NECK..HEAD => (3.6, 0.8, 0.25),
            HEAD..TAIL => (5.0, 0.9, 0.0),
            _ => {
                let part = (i - TAIL) / 2;
                ([2.7, 2.3, 2.0, 1.7][part], 0.55, [0.7, 0.5, 0.4, 0.35][part])
            }
        };
        let axis = places.axis[i];
        // From this joint along the part that hangs on it, as long as what it has to carry along.
        let along = places.turn[i] * if i < TAIL { Vec3A::NEG_Z } else { Vec3A::Z };
        let long = anatomy.size * if i < TAIL { 1.6 } else { 2.4 };
        let kick = -(axis.dot(whirl) + axis.dot(along.cross(faster)) * 1.5 / long) * lags;
        let mut spring = Spring { at: dragon.angles[i], speed: dragon.rates[i] + kick * dt };
        spring.follow(aim[i], quick / pace, calm, dt);
        (dragon.angles[i], dragon.rates[i]) = (spring.at.clamp(-0.9, 0.9), spring.speed);
    }
}

/// Points ahead at which it looks for something in its way.
const LOOKS: usize = 48;
/// The steepest climb over something ahead before it turns to the side, in radians, and the one from which on
/// it goes straight again.
const VEERS: [f32; 2] = [0.58, 0.32];

/// What a fast dragon needs to know to miss the land.
struct Sight {
    chest: DVec3,
    /// The level way that it flies.
    way: Vec3,
    /// Whether it already leans into a turn, and to which side.
    turns: f32,
    /// Metres that it flies on before it pulls out, the radius of its path when it does, and how far it looks.
    straight: f32,
    round: f32,
    far: f32,
    /// Metres that its speed can lift it before it gets too slow.
    lift: f32,
    /// How much of the height of a tree counts, and metres to the side in which trees do.
    trees: f32,
    reach: f32,
    /// Metres that should be free below its shoulders, and those that are.
    margin: f32,
    here: f32,
}

impl Sight {
    fn new(dragon: &Dragon, anatomy: &Anatomy, around: &impl Around, chest: DVec3) -> Self {
        let (unit, size) = (unit(anatomy), anatomy.size);
        let flat = dragon.velocity.with_y(0.0);
        let speed = (dragon.velocity.length() / unit).max(3.0);
        // It doesn't count on all that its wings can hold.
        let pulls = 0.72 * (MOST * PRESSURE * speed * speed).min(lerp(HOLDS, PULLS, swift(speed)));
        let round = size * speed * speed / (pulls - 0.75).max(0.4);
        let straight = 0.8 * anatomy.pace * speed * unit;
        let reach = 4.0 + 1.5 * size;
        // Whoever is deep between the trees already can't stay above them. A hunter still climbs out if it can.
        let deep = if dragon.grasp.course.is_some() { 9.0 } else { 4.0 };
        let over = around.tree(chest, reach).is_none_or(|top| top < chest.y + f64::from(deep * size));
        let mut this = Self {
            chest,
            way: flat.normalize_or(dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z)),
            turns: dragon.leans(),
            straight,
            round,
            far: (straight + 2.2 * round).min(260.0 * size),
            lift: 0.4 * (speed * speed - 36.0).max(0.0) * size,
            // Whoever is after prey is slow, but still wants to stay above them.
            trees: if !over {
                0.0
            } else if dragon.grasp.course.is_some() {
                1.0
            } else {
                smoothstep(6.5, 8.5, speed)
            },
            reach,
            // Whoever wants something from the ground has to get closer to it.
            margin: lerp(MARGIN, SKIMS, dragon.grasp.dares) * size,
            here: 0.0,
        };
        this.here = this.below(around, chest)[0];
        this
    }

    /// Metres between the height of its shoulders and what is below a point, and how many should be free
    /// there. On a steep slope the ground is as close to the side as it is below.
    fn below(&self, around: &impl Around, p: DVec3) -> [f32; 2] {
        let ground = around.floor(p);
        let wet = around.water(p).filter(|level| *level > ground.height);
        let (floor, steep) = wet.map_or((ground.height, ground.up.y.max(0.35)), |level| (level, 1.0));
        let tree = if self.trees > 0.0 { around.tree(p, self.reach) } else { None };
        let top = tree.map_or(floor, |top| floor + (top - floor).max(0.0) * f64::from(self.trees));
        [(self.chest.y - top) as f32, self.margin / steep]
    }

    /// The steepest way down, in radians, from which it can still pull out above ground, water and trees. More
    /// than 0 has to climb. It tries a short way straight on and then the arc of a pull-out, against the land
    /// along its path. Meanwhile it turns to the left by `to` radians.
    fn escape(&self, around: &impl Around, to: f32) -> f32 {
        let (mut p, mut way, mut last, mut turned) = (self.chest, self.way, 0.0, 0.0f32);
        let seen: [[f32; 2]; LOOKS] = std::array::from_fn(|i| {
            let x = self.far * ((i + 1) as f32 / LOOKS as f32).powf(1.3);
            let step = x - last;
            // It has to lean over first.
            let leans = self.straight * (1.6 - 1.6 * (self.turns * to.signum()).clamp(0.0, 1.0));
            let turn = if x > leans { (step / (1.3 * self.round)).min(to.abs() - turned) } else { 0.0 };
            turned += turn;
            way = Quat::from_rotation_y(turn * to.signum()) * way;
            p += (way * step).as_dvec3();
            last = x;
            // It wants more and more room below, but not at once.
            let [free, margin] = self.below(around, p);
            [x, free - lerp(self.here.min(margin), margin, (x / self.round).min(1.0))]
        });
        let (highest, steepest) = (ZENITH.sin(), ZENITH.tan());
        let clears = |from: f32| {
            let (sin, cos) = from.sin_cos();
            seen.iter().all(|&[x, room]| {
                let before = (self.straight * cos).min(x);
                let bent = (sin + (x - before) / self.round).min(highest);
                let along = self.round * (bent - sin).max(0.0);
                let up = self.round * (cos - (1.0 - bent * bent).sqrt()) + (x - before - along).max(0.0) * steepest;
                (before * sin / cos + up).min(self.lift) + room >= 0.0
            })
        };
        let (mut low, mut high) = (-NADIR, ZENITH);
        if clears(low) {
            return low;
        }
        for _ in 0..9 {
            let middle = 0.5 * (low + high);
            if clears(middle) { high = middle } else { low = middle }
        }
        high
    }
}

impl Dragon {
    /// Radians that it leans into a turn, to the left.
    pub(crate) fn leans(&self) -> f32 {
        self.soar.as_ref().map_or(0.0, |soar| -soar.bank.at)
    }

    /// Looks for a way past all that is ahead: over it, or around it if it is fast and that is too high.
    fn sees(&mut self, anatomy: &Anatomy, around: &impl Around, look: Vec3) {
        let chest = self.position + self.places(anatomy).at[NECK].as_dvec3();
        let mut sight = Sight::new(self, anatomy, around, chest);
        sight.far = sight.far.min(self.grasp.ends.unwrap_or(f32::MAX));
        let to = look.with_y(0.0).normalize_or(sight.way);
        let sees = sight.escape(around, sight.way.cross(to).y.atan2(sight.way.dot(to)));
        // A thin rock slips between the points that it looks at, so it remembers one for a moment.
        self.escape = sees.max(self.escape - 0.45 * TICK as f32 / anatomy.pace);
        let speed = self.velocity.length() / unit(anatomy);
        let slow = speed < if self.grasp.course.is_some() { 5.5 } else { 8.5 };
        if slow || self.escape < VEERS[usize::from(self.veer != 0.0)] {
            self.veer = 0.0;
            return;
        }
        let [left, right] = [1.0, -1.0].map(|side| if self.veer == -side { ZENITH } else { sight.escape(around, 1.7 * side) });
        let (side, best) = if left < right || (left == right && sight.turns > 0.0) { (1.0, left) } else { (-1.0, right) };
        self.veer = if self.veer != 0.0 || best < self.escape - 0.1 { side } else { 0.0 };
        if self.veer != 0.0 {
            self.escape = self.escape.min(best.max(-0.3));
        }
    }

    /// Goes on for one tick with key poses in the air and on the ground. In the water its muscles move
    /// it, as in [`Self::step`].
    pub fn soar(&mut self, anatomy: &Anatomy, poses: &Poses, around: &impl Around, goal: &Goal) {
        match self.mode {
            Mode::Air => self.tread = None,
            Mode::Ground => return self.tread(anatomy, poses, around, goal),
            Mode::Water => return self.step(anatomy, around, goal),
        }
        let dt = TICK as f32;
        self.since += dt;
        self.hit = 0.0;
        let moment = self.look_around(anatomy, around);
        // Whoever hunts looks at its prey, and still minds where it flies.
        self.sees(anatomy, around, self.grasp.course.unwrap_or(goal.look));
        let mut soar = self.soar.take().unwrap_or_else(|| Box::new(Soar::new(self, anatomy)));
        let path = soar.fly(self, anatomy, poses, goal, dt);
        soar.show(self, anatomy, poses, goal, &path, dt);
        let moved = self.velocity * dt;
        self.position += moved.as_dvec3();
        let wall = self.knock(anatomy, &moment, moved);
        if wall != Vec3::ZERO {
            if soar.wall.length() < 0.1 {
                // It takes the shorter side, and stays with it.
                soar.around = if goal.go.dot(wall.cross(Vec3::Y)) < 0.0 { -1.0 } else { 1.0 };
            }
            soar.wall = wall;
        }
        let places = self.places(anatomy);
        self.feet(anatomy, &places, around, goal, &moment, dt);
        self.tire(goal, dt);
        if self.mode == Mode::Air {
            self.soar = Some(soar);
        }
    }

    /// Keeps body parts out of the ground and out of walls. Whoever touches them slides along. Gives the
    /// level way back from what it touched.
    pub(crate) fn knock(&mut self, anatomy: &Anatomy, moment: &Moment, moved: Vec3) -> Vec3 {
        let mut way_out = Vec3::ZERO;
        let places = self.places(anatomy);
        let moved = Vec3A::from(moved);
        // Who stands on its feet lifts neck, head and tail out of the way.
        let count = if self.mode == Mode::Ground { 2 } else { anatomy.bumps.len() };
        for (i, bump) in anatomy.bumps.iter().enumerate().take(count) {
            let at = places.point(bump.body, bump.at) + moved;
            let (floor, up) = moment.bumps[i];
            let ground = ((floor - at.y) * up.y + bump.radius, up);
            let wall = moment.walls[i].map(|(far, out)| (bump.radius - far - at.dot(out), out));
            for (deep, out) in [Some(ground), wall].into_iter().flatten() {
                if deep <= 0.0 {
                    continue;
                }
                let out = Vec3::from(out);
                self.position += (out * deep.min(bump.radius)).as_dvec3();
                way_out += out.with_y(0.0) - Vec3::from(at).with_y(0.0) / (4.0 * anatomy.size);
                let into = -self.velocity.dot(out);
                if into > 0.0 {
                    self.hit = self.hit.max(into);
                    let slide = self.velocity + out * into;
                    self.velocity = slide * (1.0 - (0.3 * into / slide.length().max(0.1)).min(0.5)) + out * (0.1 * into);
                }
            }
        }
        way_out.normalize_or_zero()
    }
}

const _: () = assert!(PELVIS == 0 && CHEST == 3);
