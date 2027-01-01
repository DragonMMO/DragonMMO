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

use defs::FlightFeel;
use dragon_core::glam::{Quat, Vec3};
use dragon_core::{lerp, smoothstep};

use crate::anatomy::Anatomy;
use crate::dragon::{Dragon, Goal, STEADY};
use crate::pilot::{Steer, unit};

/// Less of a key than the first is none for up and down, and less than the second is none for ahead and the sides.
const HELD: f32 = 0.1; // fixed: a dead zone of the keys
const TOUCHED: f32 = 0.05; // fixed: a dead zone of the keys

/// How fast it rises in units, where `hard` says how much of its reserve it uses.
pub fn rise(feel: &FlightFeel, anatomy: &Anatomy, hard: f32) -> f32 {
    // Small ones are quicker for their size.
    feel.rise_speed * anatomy.growth.powf(-feel.small_rise_faster) * lerp(1.0, feel.rise_sprint, hard)
}

/// Whether a dragon glides on if nobody holds a key. `ahead` is where its nose points.
pub fn glides(feel: &FlightFeel, velocity: Vec3, ahead: Vec3, unit: f32) -> bool {
    velocity.dot(ahead) > feel.glides_above * unit
}

impl Steer {
    pub(crate) fn fly(&self, dragon: &Dragon, anatomy: &Anatomy, feel: &FlightFeel) -> Goal {
        let unit = unit(anatomy);
        let Self { aim, walk, ahead, up, burst } = self.checked(dragon);
        let hard = if burst { smoothstep(0.0, feel.weakens_below, dragon.reserve) } else { 0.0 };
        let now = dragon.velocity / unit;
        let (speed, level) = (now.length(), now.with_y(0.0).length());
        // A dip towards its prey is not a part of its way.
        let dipped = dragon.grasp.dipped();
        let height = dragon.above * anatomy.span / anatomy.size + dipped;
        // How fast the ground below rises or falls away.
        let ground = -now.dot(dragon.under.with_y(0.0)) / dragon.under.y.max(0.3); // fixed: no cliff divides by zero
        let ground =
            ground.clamp(-feel.ground_falls, feel.ground_rises) * smoothstep(feel.follows_ground_from, feel.follows_ground_fully, height);

        let flat = aim.with_y(0.0).normalize_or(dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
        let right = flat.cross(Vec3::Y);
        let (side, on, back) = (walk.dot(right), ahead.max(0.0), (-ahead).max(0.0));
        let lands = up < -HELD && height < feel.lands_below;
        let most = rise(feel, anatomy, hard);
        // Up and down by the keys alone.
        let lift = if up > 0.0 { most * up } else { feel.sink_speed * lerp(1.0, feel.rise_sprint, hard) * up };

        // Whoever comes out of a dive is fast, even if it goes nearly straight down.
        let fast = level.max(-now.y - feel.plunges_past * feel.sink_speed);
        // No wing can push it to the side. It turns there and flies ahead, as it does with every other way.
        let much = on.max(side.abs());
        // Whoever goes up or to a side glides too, but whoever goes down wants to land there.
        let rests = on == 0.0 && back == 0.0 && up > -HELD && glides(feel, dragon.velocity, dragon.ahead(), unit);
        let mut go = if rests {
            // What is left of the speed of a dive lasts for a while.
            let way = Quat::from_rotation_y(-side * FRAC_PI_2) * flat;
            // What it has just tossed up falls back to it only if it keeps its height.
            let sags = if dragon.grasp.waits() { 0.0 } else { feel.sags * (1.0 - up.abs()) };
            way * feel.glide_speed.max(speed - feel.bleeds) + Vec3::Y * (lift - sags)
        } else if on > 0.0 || (much > TOUCHED && back == 0.0) {
            let way = Quat::from_rotation_y(-side.atan2(on)) * flat;
            // Only whoever holds ahead goes up and down with the eyes.
            let mut slope = aim.y.clamp(-1.0, 1.0).asin().clamp(-feel.steepest_dive, feel.steepest_climb) * (on / much);
            if up > HELD {
                slope = slope.max(0.0);
            }
            // The steeper up, the slower, and the steeper down, the faster.
            let top = lerp(feel.stroll_speed, feel.level_speed, on / much) * lerp(1.0, feel.sprint, hard);
            let top =
                lerp(top, lerp(feel.dive_speed, feel.stoop_speed, hard).max(top), smoothstep(feel.dives_from, feel.dives_fully, -slope));
            // fixed: level flight doesn't divide by zero
            let top = much * top.min(most / slope.sin().max(1e-3)).max(feel.drift_speed);
            // Speed from a dive lasts for a while.
            let top = top.max(speed - feel.bleeds - feel.climb_bleeds * slope.sin().max(0.0));
            let mut go = (way * slope.cos() + Vec3::Y * slope.sin()) * top;
            if up > 0.0 {
                go.y = go.y.max(lift);
            } else if up < 0.0 {
                go.y = go.y.min(lift);
            }
            go
        } else {
            // The faster it still is, the more it flies a curve instead of drifting to the side.
            let flies = smoothstep(feel.curves_from, feel.curves_fully, fast);
            let way = Quat::from_rotation_y(-side) * flat;
            let coasts = way * (fast - lerp(feel.coasts, feel.brakes_to, back)).max(0.0);
            // Nobody flies backwards before they stop.
            let back = back * smoothstep(feel.backs_from, feel.backs_fully, now.dot(flat));
            // Its wings can't quite hold it up on the spot. Whoever wants to stay there has to rise now and then.
            let sags = feel.sags * smoothstep(feel.sags_from, feel.sags_fully, fast) * (1.0 - up.abs());
            (flat * -back * feel.back_speed).lerp(coasts, flies) + Vec3::Y * (lift - sags)
        };

        // Whoever goes down between trees can't be fast there.
        let tops = dragon.clear * anatomy.span / anatomy.size + dipped;
        let threads = if tops < height - feel.trees_stand {
            lerp(feel.level_speed * feel.sprint, feel.threads_speed, smoothstep(feel.lands_below + feel.threads_early, 0.0, tops))
        } else {
            f32::MAX
        };
        if lands {
            // It falls until it has to catch itself. Whoever is too fast to run brakes just above the ground.
            let slow = lerp(feel.level_speed, feel.touches_ahead, smoothstep(feel.lands_below, feel.slows_fully, height))
                .min(threads)
                .max(level - feel.brakes_to);
            let hasty = smoothstep(feel.hasty_from, feel.hasty_fully, level);
            // Its wings need a moment for that.
            let room = height - feel.stands_high - feel.hasty_room * hasty - feel.catches_early * (ground - now.y).max(0.0);
            let sink = if room > 0.0 { (2.0 * feel.catches_fall * room).sqrt() } else { room } + feel.touches_down * (1.0 - hasty);
            go = go.with_y(0.0).clamp_length_max(slow) + Vec3::Y * (ground - sink.min(-lift));
        }
        // In a glide its wings are still, as soon as it is fast enough.
        let still =
            f32::from(rests && up <= 0.0) * smoothstep(feel.still_from * feel.glide_speed, feel.still_fully * feel.glide_speed, speed);
        let effort = lerp(STEADY, 1.0, hard) * (1.0 - still);
        let slow = if lands { 1.0 } else { back };
        // Whoever wants to go down has to be quick.
        let low = if up < -HELD { 1.0 } else { on.min(1.0) * smoothstep(0.0, feel.hurries_down, -aim.y) };
        Goal { go: go * unit, look: aim, effort, leap: false, land: lands, slow, low, back: 0.0, sip: None }
    }
}
