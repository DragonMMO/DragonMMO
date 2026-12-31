//! What the keys do in the air, on key poses.
//!
//! The rules are simple on purpose, and none of them needs to know how wings work. Ahead flies where the
//! player looks. Without a key it slows down until it stands in the air. Up and down go straight up and down,
//! and the sides go there. Whoever looks down while it flies ahead dives.
//!
//! This gives a velocity that the dragon would like to have, and [`crate::soar`] gets it there.

use dragon_core::glam::{Quat, Vec3};
use dragon_core::{lerp, smoothstep};

use crate::anatomy::Anatomy;
use crate::dragon::{Dragon, Goal, STEADY};
use crate::pilot::{Steer, unit};

/// Speeds in units of the dragon. How fast it flies level, and how many times as fast with all its strength.
pub const BRISK: f32 = 8.6;
const SPRINT: f32 = 1.4;
/// The fastest dive, and the fastest with all its strength.
pub const PLUNGE: f32 = 20.0;
pub const STOOP: f32 = 24.0;
/// How fast it goes to the side and back while it stands in the air.
pub const DRIFT: f32 = 2.4;
const BACK: f32 = 1.6;
/// How fast an adult rises, how many times as fast with all its strength, and how fast it sinks.
const RISE: f32 = 2.6;
const HURRY: f32 = 1.55;
const SINK: f32 = 3.8;
/// How much slower it wants to be at any moment while it slows down: without a key, with the brakes or to land,
/// and when it is only faster than it can fly level.
const COASTS: f32 = 2.6;
const STOPS: f32 = 6.0;
const BLEEDS: f32 = 1.2;
/// How fast it goes down between trees.
const THREADS: f32 = 2.4;
/// The steepest way down and up, in radians.
const STEEPEST: [f32; 2] = [-1.4, 1.3];
/// Sizes above the ground that its wings need to beat, and from where on it gets ready to land.
const ROOM: f32 = 3.4;
const LANDS: f32 = 9.0;
/// How fast it still is when it touches the ground, ahead and down, how hard it catches its fall before that,
/// and how high its shoulders are when it stands.
const TOUCHES: [f32; 2] = [1.6, 0.5];
const CATCHES: f32 = 1.1;
const STANDS: f32 = 2.0;
const LATE: f32 = 0.85;

/// How fast it rises in units, where `hard` says how much of its reserve it uses.
pub fn rise(anatomy: &Anatomy, hard: f32) -> f32 {
    // Small ones are quicker for their size, so that all of them rise nearly as fast.
    RISE * anatomy.growth.powf(-0.3) * lerp(1.0, HURRY, hard)
}

impl Steer {
    pub(crate) fn fly(&self, dragon: &Dragon, anatomy: &Anatomy) -> Goal {
        let unit = unit(anatomy);
        let Self { aim, walk, ahead, up, burst } = self.checked(dragon);
        let hard = if burst { smoothstep(0.0, 0.12, dragon.reserve) } else { 0.0 };
        let now = dragon.velocity / unit;
        let (speed, level) = (now.length(), now.with_y(0.0).length());
        // A dip towards its prey is not a part of its way.
        let dipped = dragon.grasp.dipped();
        let height = dragon.above * anatomy.span / anatomy.size + dipped;
        // How fast the ground below rises or falls away.
        let ground = -now.dot(dragon.under.with_y(0.0)) / dragon.under.y.max(0.3);
        let ground = ground.clamp(-4.0, 3.0) * smoothstep(20.0, 6.0, height);

        let flat = aim.with_y(0.0).normalize_or(dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
        let right = flat.cross(Vec3::Y);
        let (side, on, back) = (walk.dot(right), ahead.max(0.0), (-ahead).max(0.0));
        let lands = up < -0.1 && height < LANDS;
        let most = rise(anatomy, hard);
        // Up and down by the keys alone.
        let lift = if up > 0.0 { most * up } else { SINK * lerp(1.0, HURRY, hard) * up };

        // Whoever comes out of a dive is fast, even if it goes nearly straight down.
        let fast = level.max(-now.y - 1.2 * SINK);
        let mut go = if on > 0.0 {
            let way = Quat::from_rotation_y(-side.atan2(on)) * flat;
            let mut slope = aim.y.clamp(-1.0, 1.0).asin().clamp(STEEPEST[0], STEEPEST[1]);
            if up > 0.1 {
                slope = slope.max(0.0);
            }
            let (way, least) = self.past(dragon, now, way);
            let slope = slope.max(least);
            // The steeper up, the slower, and the steeper down, the faster.
            let top = BRISK * lerp(1.0, SPRINT, hard);
            let top = lerp(top, lerp(PLUNGE, STOOP, hard).max(top), smoothstep(0.08, 0.8, -slope));
            let top = on * top.min(most / slope.sin().max(1e-3)).max(DRIFT);
            // Speed from a dive lasts for a while.
            let top = top.max(speed - BLEEDS - 2.0 * slope.sin().max(0.0));
            let mut go = (way * slope.cos() + Vec3::Y * slope.sin()) * top;
            if up > 0.0 {
                go.y = go.y.max(lift);
            } else if up < 0.0 {
                // Down, but not into what is ahead.
                go.y = go.y.min(lift.max(least.sin() * top));
            }
            go
        } else {
            // The faster it still is, the more it flies a curve instead of drifting to the side.
            let flies = smoothstep(2.5, 4.5, fast);
            let way = Quat::from_rotation_y(-side) * flat;
            let coasts = way * (fast - lerp(COASTS, STOPS, back)).max(0.0);
            // Nobody flies backwards before they stop.
            let back = back * smoothstep(2.4, 1.0, now.dot(flat));
            let drifts = (right * side * DRIFT - flat * back * BACK).clamp_length_max(DRIFT);
            drifts.lerp(coasts, flies) + Vec3::Y * lift
        };

        // Whoever goes down between trees can't be fast there.
        let tops = dragon.clear * anatomy.span / anatomy.size + dipped;
        let threads = if tops < height - 0.5 { lerp(BRISK * SPRINT, THREADS, smoothstep(LANDS + 1.0, 0.0, tops)) } else { f32::MAX };
        if lands {
            // It falls until it has to catch itself. Whoever is too fast to run brakes just above the ground.
            let slow = lerp(BRISK, TOUCHES[0], smoothstep(LANDS, 3.0, height)).min(threads).max(level - STOPS);
            let hasty = smoothstep(4.0, 6.0, level);
            // Its wings need a moment for that.
            let room = height - STANDS - 0.8 * hasty - LATE * (ground - now.y).max(0.0);
            let sink = if room > 0.0 { (2.0 * CATCHES * room).sqrt() } else { room } + TOUCHES[1] * (1.0 - hasty);
            go = go.with_y(0.0).clamp_length_max(slow) + Vec3::Y * (ground - sink.min(-lift));
        } else if up < -0.1 {
            go = go.with_y(0.0).clamp_length_max(threads.max(level - STOPS)) + Vec3::Y * go.y;
        } else if level < 4.0 {
            // Its wings need room. Whoever is fast looks further ahead for that, see `past`.
            let room = height - ROOM;
            let least = if room < 0.0 { (-0.6 * room).min(1.5) } else { -(1.2 * room).sqrt() };
            go.y = go.y.max(least + ground);
        }
        let effort = lerp(STEADY, 1.0, hard);
        let slow = if lands { 1.0 } else { back };
        // Whoever wants to go down knows what is there.
        let low = if up < -0.1 { 1.0 } else { on.min(1.0) * smoothstep(0.03, 0.15, -aim.y) };
        Goal { go: go * unit, look: aim, effort, leap: false, land: lands, slow, low, back: 0.0, sip: None }
    }

    /// It looks after itself. The fast see the land ahead, pull up in time and turn away from what is too high.
    /// Gives the way, and the steepest way down.
    fn past(&self, dragon: &Dragon, now: Vec3, way: Vec3) -> (Vec3, f32) {
        let speed = now.length();
        if speed < 4.0 {
            return (way, STEEPEST[0]);
        }
        let level = now.with_y(0.0).normalize_or(way);
        let turn = level.cross(way).y.atan2(level.dot(way));
        let turns = if dragon.veer == 0.0 { turn } else { dragon.veer * (dragon.veer * turn).max(1.2) };
        // The steeper it has to climb, the slower it gets, so the slow only level off.
        let least = dragon.escape.min(1.2 * smoothstep(4.0, 7.0, speed));
        (Quat::from_rotation_y(turns - turn) * way, least)
    }
}
