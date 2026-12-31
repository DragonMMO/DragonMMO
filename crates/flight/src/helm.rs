//! What the keys do in the air, on key poses.
//!
//! The rules are simple on purpose, and none of them needs to know how wings work. Ahead flies where the
//! player looks. Without a key it goes on with what it does: whoever flies glides, and whoever is slow, because it has
//! braked, stands in the air. It sinks slowly in both. Up and down go straight up and down, and the sides go there.
//! Whoever looks down while it flies ahead dives. Nothing here looks at the land, but for the key that lands: the
//! player has the dragon in hand, and flies it into the ground if they don't pull up.
//!
//! This gives a velocity that the dragon would like to have, and [`crate::soar`] gets it there.

use std::f32::consts::FRAC_PI_2;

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
/// How fast it flies to a side if the player doesn't also hold ahead.
const STROLL: f32 = 5.6;
/// How fast it moves at most without turning there, and how fast it goes back while it stands in the air.
pub const DRIFT: f32 = 2.4;
const BACK: f32 = 1.6;
/// How fast an adult rises, how many times as fast with all its strength, and how fast it sinks.
const RISE: f32 = 2.6;
const HURRY: f32 = 1.55;
const SINK: f32 = 3.8;
/// How fast it glides without a key, and how fast it has to be ahead for that. Whoever is slower stays where it is.
/// The brakes take it there in about a second.
const GLIDES: f32 = 7.0;
const HOLDS: f32 = 3.5;
/// How fast it sinks while nobody holds up or down, in a glide and while it stands in the air, and the speeds between
/// which it begins to when it slows down. Down to the first one it still flies, and that keeps it up. This is as soft
/// as a landing.
const SAGS: f32 = 0.5;
const STALLS: [f32; 2] = [2.6, 1.6];
/// How much slower it wants to be at any moment while it slows down: on its way down, with the brakes or to land,
/// and when it is only faster than it can fly level.
const COASTS: f32 = 2.6;
const STOPS: f32 = 6.0;
const BLEEDS: f32 = 1.2;
/// How fast it goes down between trees.
const THREADS: f32 = 2.4;
/// The steepest way down and up, in radians.
const STEEPEST: [f32; 2] = [-1.4, 1.3];
/// Sizes above the ground from where on it gets ready to land.
const LANDS: f32 = 9.0;
/// How fast it still is when it touches the ground, ahead and down, how hard it catches its fall before that,
/// and how high its shoulders are when it stands.
const TOUCHES: [f32; 2] = [1.6, 0.5];
const CATCHES: f32 = 1.1;
pub(crate) const STANDS: f32 = 2.0;
const LATE: f32 = 0.85;

/// How fast it rises in units, where `hard` says how much of its reserve it uses.
pub fn rise(anatomy: &Anatomy, hard: f32) -> f32 {
    // Small ones are quicker for their size, so that all of them rise nearly as fast.
    RISE * anatomy.growth.powf(-0.3) * lerp(1.0, HURRY, hard)
}

/// Whether a dragon glides on if nobody holds a key. `ahead` is where its nose points.
pub fn glides(velocity: Vec3, ahead: Vec3, unit: f32) -> bool {
    velocity.dot(ahead) > HOLDS * unit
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
        // No wing can push it to the side. It turns there and flies ahead, as it does with every other way.
        let much = on.max(side.abs());
        // Whoever goes up or to a side glides too, but whoever goes down wants to land there.
        let rests = on == 0.0 && back == 0.0 && up > -0.1 && glides(dragon.velocity, dragon.ahead(), unit);
        let mut go = if rests {
            // What is left of the speed of a dive lasts for a while.
            let way = Quat::from_rotation_y(-side * FRAC_PI_2) * flat;
            // What it has just tossed up falls back to it only if it keeps its height.
            let sags = if dragon.grasp.waits() { 0.0 } else { SAGS * (1.0 - up.abs()) };
            way * GLIDES.max(speed - BLEEDS) + Vec3::Y * (lift - sags)
        } else if on > 0.0 || (much > 0.05 && back == 0.0) {
            let way = Quat::from_rotation_y(-side.atan2(on)) * flat;
            // Only whoever holds ahead goes up and down with the eyes.
            let mut slope = aim.y.clamp(-1.0, 1.0).asin().clamp(STEEPEST[0], STEEPEST[1]) * (on / much);
            if up > 0.1 {
                slope = slope.max(0.0);
            }
            // The steeper up, the slower, and the steeper down, the faster.
            let top = lerp(STROLL, BRISK, on / much) * lerp(1.0, SPRINT, hard);
            let top = lerp(top, lerp(PLUNGE, STOOP, hard).max(top), smoothstep(0.08, 0.8, -slope));
            let top = much * top.min(most / slope.sin().max(1e-3)).max(DRIFT);
            // Speed from a dive lasts for a while.
            let top = top.max(speed - BLEEDS - 2.0 * slope.sin().max(0.0));
            let mut go = (way * slope.cos() + Vec3::Y * slope.sin()) * top;
            if up > 0.0 {
                go.y = go.y.max(lift);
            } else if up < 0.0 {
                go.y = go.y.min(lift);
            }
            go
        } else {
            // The faster it still is, the more it flies a curve instead of drifting to the side.
            let flies = smoothstep(2.5, 4.5, fast);
            let way = Quat::from_rotation_y(-side) * flat;
            let coasts = way * (fast - lerp(COASTS, STOPS, back)).max(0.0);
            // Nobody flies backwards before they stop.
            let back = back * smoothstep(2.4, 1.0, now.dot(flat));
            // Its wings can't quite hold it up on the spot. Whoever wants to stay there has to rise now and then.
            let sags = SAGS * smoothstep(STALLS[0], STALLS[1], fast) * (1.0 - up.abs());
            (flat * -back * BACK).lerp(coasts, flies) + Vec3::Y * (lift - sags)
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
        }
        // In a glide its wings are still, as soon as it is fast enough.
        let still = f32::from(rests && up <= 0.0) * smoothstep(0.6 * GLIDES, 0.9 * GLIDES, speed);
        let effort = lerp(STEADY, 1.0, hard) * (1.0 - still);
        let slow = if lands { 1.0 } else { back };
        // Whoever wants to go down has to be quick.
        let low = if up < -0.1 { 1.0 } else { on.min(1.0) * smoothstep(0.0, 0.08, -aim.y) };
        Goal { go: go * unit, look: aim, effort, leap: false, land: lands, slow, low, back: 0.0, sip: None }
    }
}
