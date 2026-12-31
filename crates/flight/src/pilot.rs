//! Turns simple wishes, such as "there" and "harder", into something a dragon can do right now.

use defs::FlightFeel;
use dragon_core::glam::{Quat, Vec3};
use dragon_core::{lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{Anatomy, GRAVITY, SCALE};
use crate::dragon::{Dragon, Goal, Mode, STEADY};

/// What a player, or a mind of its own, asks of a dragon. [`crate::helm`] says what that means in the air.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Steer {
    /// Where it looks and, in the air, where it flies.
    pub aim: Vec3,
    /// Where to walk or swim. Its length is how fast, from 0 to 1. In the air, only its part to the side counts.
    pub walk: Vec3,
    /// From -1, stop and go back, to 1, fly.
    pub ahead: f32,
    /// From -1, go down and land, to 1, leap and rise.
    pub up: f32,
    /// Use the reserve.
    pub burst: bool,
}

/// Speeds in units of the dragon. They are the same for all sizes.
/// Straight ahead for the longest glide, the slowest that wings carry well, and the fastest dive.
pub const CRUISE: f32 = 7.8;
pub const SLOW: f32 = 4.8;
pub const FASTEST: f32 = 17.0;
/// How far a glide goes for each metre it sinks.
const GLIDE: f32 = 14.0;

/// One unit of speed for a size: as fast as it falls after half its size.
pub fn unit(anatomy: &Anatomy) -> f32 {
    (GRAVITY * anatomy.size).sqrt()
}

/// Metres per second that it can climb, or has to sink, when it works that hard.
pub fn climb(anatomy: &Anatomy, effort: f32) -> f32 {
    let root = anatomy.size.sqrt();
    2.2 * SCALE * effort / root - 0.8 * root
}

/// The fastest that it may sink and still be able to pull up before the ground, in units of speed.
/// `height` is in sizes of the dragon.
pub fn deepest(height: f32) -> f32 {
    -(1.1 * (height - 1.2).max(0.0)).sqrt()
}

/// Leads from the present speed, level and up, towards the wanted one, step by step. A dive starts gently,
/// but nobody waits to pull up. The last number is how far away it is, all in units.
pub fn next(speed: Vec3, level: f32, rise: f32) -> [f32; 3] {
    const STEP: f32 = 3.0;
    let now = [speed.with_y(0.0).length(), speed.y];
    let off = [level - now[0], rise - now[1]];
    let far = off[0].hypot(off[1]);
    if off[1] < 0.0 {
        let part = (STEP / far).min(1.0);
        [now[0] + off[0] * part, now[1] + off[1] * part, far]
    } else {
        [now[0] + off[0].clamp(-STEP, STEP), rise, far]
    }
}

impl Steer {
    /// The same without nonsense, for a dragon that looks ahead if nobody says where.
    pub(crate) fn checked(&self, dragon: &Dragon) -> Self {
        let share = |x: f32| if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 };
        Self {
            aim: if self.aim.is_finite() { self.aim.normalize_or(dragon.ahead()) } else { dragon.ahead() },
            walk: if self.walk.is_finite() { self.walk.with_y(0.0).clamp_length_max(1.0) } else { Vec3::ZERO },
            ahead: share(self.ahead),
            up: share(self.up),
            burst: self.burst,
        }
    }

    pub fn goal(&self, dragon: &Dragon, anatomy: &Anatomy, feel: &FlightFeel) -> Goal {
        if dragon.mode == Mode::Air && dragon.poses() { self.fly(dragon, anatomy, feel) } else { self.plan(dragon, anatomy).0 }
    }

    /// The goal on trained reflexes and on the ground, and how far the speed is from all that is wished, in units.
    pub fn plan(&self, dragon: &Dragon, anatomy: &Anatomy) -> (Goal, f32) {
        let unit = unit(anatomy);
        let Self { aim, walk, ahead, up, .. } = self.checked(dragon);
        if dragon.mode != Mode::Air {
            let fast = if self.burst && dragon.reserve > 0.02 { 3.6 } else { 1.25 };
            let effort = if self.burst || up > 0.5 { 1.0 } else { STEADY };
            return (Goal { go: walk * fast * unit, look: aim, effort, leap: up > 0.5, ..Goal::default() }, 0.0);
        }

        let speed = dragon.velocity.length() / unit;
        let height = dragon.above * anatomy.span / anatomy.size;
        // How fast the ground below rises or falls away.
        let ground = -dragon.velocity.dot(dragon.under.with_y(0.0)) / dragon.under.y.max(0.3) / unit;
        let ground = ground.clamp(-4.0, 3.0) * smoothstep(20.0, 6.0, height);
        // High up, it goes down in a steep glide first. Whoever brakes all the way takes much longer.
        let clear = dragon.clear * anatomy.span / anatomy.size;
        let high = up < -0.1 && height.min(clear) > 30.0;
        // Nobody can stand on a wall, so there it flies on.
        let lands = up < -0.1 && !high && (dragon.under.y > 0.75 || height > 12.0);
        let brakes = (-ahead).max(0.0);
        let effort = if self.burst {
            1.0
        } else if up > 0.1 || ahead > 0.1 {
            STEADY
        } else {
            0.0
        };
        // In the first moments after a leap it does all it can.
        let effort = if dragon.since < 5.0 * anatomy.pace && !lands { 1.0 } else { effort };

        // No more than a sharp turn at once.
        let to = aim.with_y(0.0).normalize_or(dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
        let to = Quat::from_rotation_y(-1.1 * walk.dot(to.cross(Vec3::Y))) * to;
        let now = dragon.velocity.with_y(0.0).normalize_or(to);
        let turn = now.cross(to).y.atan2(now.dot(to)).clamp(-1.9, 1.9);
        let heading = Quat::from_rotation_y(turn) * now;

        let slope = aim.y.clamp(-0.98, 0.98).asin();
        let slope = if high { slope.min(up * lerp(0.3, 0.5, smoothstep(30.0, 120.0, height))) } else { slope };
        let sink = -CRUISE / GLIDE;
        // Whoever beats the wings is faster, unless it climbs.
        let push = ahead.max(0.0) * (1.0 - 0.8 * up.max(0.0)) * smoothstep(2.0, 5.0, dragon.since / anatomy.pace);
        let brisk = CRUISE * (1.0 + push * if self.burst { 0.40 } else { 0.12 });
        // Speed costs strength that could lift it, and so do turns.
        let part = brisk / CRUISE;
        let bent = 0.5 * turn.abs().min(1.2).powi(2);
        let can = climb(anatomy, effort) / unit + sink * (0.5 * (part.powi(3) + 1.0 / part) - 1.0 + bent);
        let sink = sink * (part + bent);
        let (mut fast, mut rise);
        if slope < -0.12 && !lands {
            // Down there: the steeper, the faster. Nobody brakes in a dive.
            fast = lerp(CRUISE, FASTEST, smoothstep(0.08, 0.8, -slope)).max(speed.min(FASTEST));
            rise = fast * slope.sin();
        } else {
            // It keeps its height, or trades speed for more.
            let spare = smoothstep(SLOW * 1.15, CRUISE * 1.25, speed) * (speed - SLOW).max(0.0) * 0.8;
            fast = brisk;
            rise = (fast.max(speed) * slope.max(up * 0.45).sin()).min(can.max(sink) + spare).max(sink);
            if rise - can > 0.2 {
                fast = (speed - 0.3).clamp(SLOW * 1.1, fast.max(speed));
            }
        }
        if brakes > 0.0 {
            fast = lerp(fast, SLOW * 0.85, brakes);
            rise = rise.min(lerp(rise, -0.55, brakes));
        }
        if lands {
            // It slows down on its way to the ground, only as fast as the air can brake it. Whoever is still
            // too fast levels off higher up, and trades the last of its speed for a little height.
            let near = smoothstep(16.0, 2.5, height);
            fast = lerp(CRUISE * 0.95, SLOW * 0.72, near).max(speed.min(CRUISE * 1.1) - 0.6);
            let hasty = smoothstep(4.4, 5.6, speed);
            let (least, level) = (lerp(0.45, -0.4, hasty), lerp(2.2, 7.0, hasty));
            rise = (0.12 * (height - level)).clamp(least, 3.0) * up + ground;
        }
        // It looks after itself: nobody flies into the ground because the player looks down.
        rise = rise.max(deepest(height).min(-0.25) + ground);
        if clear < height && height > 6.0 {
            rise = rise.max(deepest(clear));
        }
        let level = (fast * fast - rise * rise).max(1.0).sqrt();
        let [level, rise, far] = next(dragon.velocity / unit, level, rise);
        // Whoever glides this low is about to land. Whoever beats the wings wants to stay up.
        let low = height < 3.0
            && dragon.velocity.y < 0.0
            && !dragon.grasp.skims()
            && dragon.since > 4.0 * anatomy.pace
            && up <= 0.0
            && ahead <= 0.0;
        let effort = if lands || brakes > 0.5 { effort.max(0.8) } else { effort };
        let slow = if lands || low || high { 1.0 } else { brakes };
        (
            Goal {
                go: (heading * level + Vec3::Y * rise) * unit,
                look: aim,
                effort,
                leap: false,
                land: lands || low,
                slow,
                low: 0.0,
                back: 0.0,
                sip: None,
            },
            far,
        )
    }
}
