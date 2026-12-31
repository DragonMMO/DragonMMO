//! Turns simple wishes, such as "there" and "harder", into something a dragon can do right now.

use dragon_core::glam::{Quat, Vec3};
use dragon_core::{lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{Anatomy, GRAVITY, SCALE};
use crate::dragon::{Dragon, Goal, Mode, STEADY};

/// What a player, or a mind of its own, asks of a dragon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Steer {
    /// Where it looks and, in the air, where it flies.
    pub aim: Vec3,
    /// Where to walk or swim. Its length is how fast, from 0 to 1.
    pub walk: Vec3,
    /// From -1, brake, to 1, beat the wings.
    pub ahead: f32,
    /// From -1, go down and land, to 1, leap and climb.
    pub up: f32,
    /// Use the reserve.
    pub burst: bool,
}

/// Speeds in units of the dragon. They are the same for all sizes.
/// Straight ahead for the longest glide, the slowest that wings carry well, and the fastest dive.
pub const CRUISE: f32 = 7.8;
pub const SLOW: f32 = 4.8;
pub const FASTEST: f32 = 17.0;
/// The fastest dive on key poses, and how fast it gets with beating wings at the start.
pub const PLUNGE: f32 = 20.0;
pub const STOOP: f32 = 24.0;
/// How fast it still is when it touches the ground on key poses.
const TOUCHES: f32 = 1.9;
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
    pub fn goal(&self, dragon: &Dragon, anatomy: &Anatomy) -> Goal {
        self.plan(dragon, anatomy).0
    }

    /// The goal, and how far the speed is from all that is wished, in units.
    pub fn plan(&self, dragon: &Dragon, anatomy: &Anatomy) -> (Goal, f32) {
        let unit = unit(anatomy);
        let aim = if self.aim.is_finite() { self.aim.normalize_or(dragon.ahead()) } else { dragon.ahead() };
        let walk = if self.walk.is_finite() { self.walk.with_y(0.0).clamp_length_max(1.0) } else { Vec3::ZERO };
        let up = if self.up.is_finite() { self.up.clamp(-1.0, 1.0) } else { 0.0 };
        let ahead = if self.ahead.is_finite() { self.ahead.clamp(-1.0, 1.0) } else { 0.0 };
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
        // Nobody can stand on a wall, so there it flies on. But whoever already hangs there on key poses
        // takes hold of what is below it.
        let poses = dragon.poses();
        let hangs = poses && dragon.velocity.length() < 2.5 * unit;
        let lands = up < -0.1 && !high && (dragon.under.y > 0.75 || height > 12.0 || hangs);
        let brakes = (-ahead).max(0.0);
        let effort = if self.burst {
            1.0
        } else if poses && up > 0.1 {
            crate::soar::CLIMBS
        } else if up > 0.1 || ahead > 0.1 {
            STEADY
        } else {
            0.0
        };
        // In the first moments after a leap it does all it can.
        let effort = if dragon.since < 5.0 * anatomy.pace && !lands { 1.0 } else { effort };

        // No more than a sharp turn at once.
        let to = aim.with_y(0.0).normalize_or(dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
        let now = dragon.velocity.with_y(0.0).normalize_or(to);
        let turn = now.cross(to).y.atan2(now.dot(to)).clamp(-1.9, 1.9);
        // Around what is too high to get over.
        let turn = if poses && dragon.veer != 0.0 { dragon.veer * (dragon.veer * turn).max(1.2) } else { turn };
        let heading = Quat::from_rotation_y(turn) * now;

        let slope = aim.y.clamp(-0.98, 0.98).asin();
        let slope = if high { slope.min(up * lerp(0.3, 0.5, smoothstep(30.0, 120.0, height))) } else { slope };
        // On key poses, whoever climbs or brakes ends a dive, wherever the player looks.
        let slope = if poses && up > 0.1 { slope.max(up * lerp(0.45, 0.9, smoothstep(9.0, 14.0, speed))) } else { slope };
        let slope = if poses && !high { slope.max(lerp(-1.5, -0.12, brakes)) } else { slope };
        let sink = -CRUISE / GLIDE;
        // Whoever beats the wings is faster, unless it climbs.
        let push = ahead.max(0.0) * (1.0 - 0.8 * up.max(0.0)) * smoothstep(2.0, 5.0, dragon.since / anatomy.pace);
        let brisk = CRUISE * (1.0 + push * if self.burst { 0.40 } else { 0.12 });
        // Speed costs strength that could lift it, and so do turns.
        let part = brisk / CRUISE;
        let bent = 0.5 * turn.abs().min(1.2).powi(2);
        // Flight on key poses knows its own strength.
        let climb = if poses { crate::soar::climb(anatomy, effort) } else { climb(anatomy, effort) };
        let can = climb / unit + sink * (0.5 * (part.powi(3) + 1.0 / part) - 1.0 + bent);
        let sink = sink * (part + bent);
        let (mut fast, mut rise);
        if slope < -0.12 && !lands {
            // Down there: the steeper, the faster. Nobody brakes in a dive.
            let top = match (poses, effort > 0.0) {
                (false, _) => FASTEST,
                (true, false) => PLUNGE,
                (true, true) => STOOP,
            };
            fast = lerp(CRUISE, top, smoothstep(0.08, 0.8, -slope)).max(speed.min(top));
            rise = fast * slope.sin();
            if poses && high {
                // But who comes down to land holds its wings across the path.
                fast = CRUISE;
                rise = fast * slope.sin();
            }
        } else {
            // It keeps its height, or trades speed for more.
            let zooms = if poses { lerp(0.8, 1.0, smoothstep(9.0, 14.0, speed)) } else { 0.8 };
            let spare = smoothstep(SLOW * 1.15, CRUISE * 1.25, speed) * (speed - SLOW).max(0.0) * zooms;
            fast = brisk;
            rise = (fast.max(speed) * slope.max(up * 0.45).sin()).min(can.max(sink) + spare).max(sink);
            let more = rise - can;
            let slower = if poses { smoothstep(0.0, 0.5, more) } else { f32::from(more > 0.2) };
            fast = lerp(fast, (speed - 0.3).clamp(SLOW * 1.1, fast.max(speed)), slower);
        }
        if brakes > 0.0 {
            let before = fast;
            fast = lerp(fast, SLOW * 0.85, brakes);
            // Slower on the same path, not down a steeper one.
            rise *= if poses { fast / before } else { 1.0 };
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
            if poses {
                // On key poses it stops nearly in the air: the nose goes up, and a few strong beats take the
                // rest of its speed. Then it settles on its hind feet.
                let flares = smoothstep(9.0, 3.6, height);
                fast = lerp(CRUISE * 0.92, TOUCHES, flares).max(speed.min(CRUISE * 1.1) - 1.2);
                let least = lerp(0.42, 0.05, smoothstep(3.2, 4.8, speed));
                rise = (0.16 * (height - 2.4)).clamp(least, 3.0) * up + ground;
            }
        }
        // It looks after itself: nobody flies into the ground because the player looks down.
        // Whoever hangs in front of a wall may sink along it.
        let seen = poses && speed > 4.0 && !(lands && speed < 9.0);
        if !seen {
            rise = rise.max(deepest(height).min(-0.25) + ground);
            if clear < height && height > 6.0 {
                rise = rise.max(deepest(clear));
            }
        }
        let mut level = (fast * fast - rise * rise).max(1.0).sqrt();
        if seen {
            // On key poses it sees what lies ahead. The slow only level off in front of it, and the fast
            // have the speed to get over it.
            let least = dragon.escape.min(1.2 * smoothstep(7.5, 10.5, speed));
            let slope = rise.atan2(level).max(least);
            let fast = level.hypot(rise);
            (level, rise) = (fast * slope.cos(), fast * slope.sin());
        }
        // Whoever flies on key poses plans its own way there.
        let [near, sinks, far] = next(dragon.velocity / unit, level, rise);
        let [level, rise] = if poses { [level, rise] } else { [near, sinks] };
        // Whoever glides this low is about to land. Whoever beats the wings wants to stay up.
        let low = height < 3.0
            && dragon.velocity.y < 0.0
            && !dragon.grasp.skims()
            && dragon.since > 4.0 * anatomy.pace
            && up <= 0.0
            && ahead <= 0.0;
        let effort = if lands || brakes > 0.5 { effort.max(0.8) } else { effort };
        let slow = if lands || low || high { 1.0 } else { brakes };
        (Goal { go: (heading * level + Vec3::Y * rise) * unit, look: aim, effort, leap: false, land: lands || low, slow, back: 0.0 }, far)
    }
}
