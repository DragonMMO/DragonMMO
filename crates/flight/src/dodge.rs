//! How a dragon dodges in the air: one hard beat throws it aside, it closes its wings and turns over once around its own
//! length, and then it opens them again to catch itself.
//!
//! All of that comes on top of its path. What the player steers goes on below it, so the dragon flies on afterwards as if
//! nothing had happened, only somewhere else. If it hits something on the way, it does so with all of its speed.
//!
//! Lengths are in sizes and times in the pace of the dragon, so all sizes move alike.

use defs::Dodging;
use dragon_core::glam::{Quat, Vec3};
use dragon_core::smoothstep;
use serde::{Deserialize, Serialize};

use crate::anatomy::Anatomy;
use crate::poses::{Key, Poses};

/// When nothing of it is left, as a share of the time in which it turns over.
const ENDS: f32 = 1.4; // fixed: as long as its wings need to catch the air again
/// It goes over a small arc on its way to a side. That is higher close to the ground, or a wing would cut into it: how many
/// sizes it has to be above that, and how much higher the arc is for each size that is missing.
const ARCS: f32 = 0.8; // fixed: how the way of a throw looks
const CLEARS: (f32, f32) = (4.0, 1.5); // fixed: follows from how long the wings of the model are
/// How much of a dodge has to go to a side, or else the body doesn't turn over.
const SIDEWAYS: f32 = 0.35; // fixed: less than that is no dodge to a side
/// How far its nose goes up on the way up and back, and down on the way down, in radians.
const TILTS: [f32; 3] = [0.34, 0.50, 0.42]; // fixed: only for the eye
/// When the wings catch the air again and begin a new beat, as a share of the time in which it turns over. And where in the
/// beat that is.
const CATCHES: f32 = 0.62; // fixed: it is upright again soon after that
pub(crate) const FRESH: f32 = 0.94; // fixed: a stroke down begins there

/// Something that begins, holds and ends, all of it softly.
fn swell(at: f32, [from, full, falls, ends]: [f32; 4]) -> f32 {
    smoothstep(from, full, at) * smoothstep(ends, falls, at)
}

/// What is left of a dodge from tick to tick.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Dodge {
    /// Seconds since it began.
    since: f32,
    /// Where it goes, in metres.
    way: Vec3,
    /// How much of it goes to its right, up and back, from -1 to 1.
    throws: Vec3,
    /// How many sizes high the arc is.
    arc: f32,
}

impl Dodge {
    /// `turn` is that of the body, `way` has a length of 1, and `high` is how many sizes it is above the ground.
    // fixed: nobody flies through the ground, so the arc doesn't get any higher there
    pub fn new(rules: &Dodging, anatomy: &Anatomy, turn: Quat, way: Vec3, high: f32) -> Self {
        let throws = turn.inverse() * way;
        let along = Vec3::new(
            rules.dodge_aside,
            if throws.y > 0.0 { rules.dodge_up } else { rules.dodge_down },
            if throws.z > 0.0 { rules.dodge_back } else { rules.dodge_ahead },
        );
        let arc = throws.x.abs() * (ARCS + CLEARS.1 * (CLEARS.0 - high).clamp(0.0, 3.0));
        Self { since: 0.0, way: way * ((throws * throws).dot(along) * anatomy.size), throws, arc }
    }

    /// Lets a tick pass. Says whether there is something left of it, and whether the wings catch the air just now.
    pub fn pass(&mut self, rules: &Dodging, anatomy: &Anatomy, dt: f32) -> (bool, bool) {
        let before = self.at(rules, anatomy);
        self.since += dt;
        let now = self.at(rules, anatomy);
        (now < ENDS, before < CATCHES && now >= CATCHES)
    }

    /// How far it is with turning over. That is done at 1.
    fn at(&self, rules: &Dodging, anatomy: &Anatomy) -> f32 {
        self.since / (rules.dodge_rolls * anatomy.pace)
    }

    /// What it adds to the velocity right now, in metres per second. It is there at once, and fades slower.
    // fixed: curves that add up to the whole way, and to nothing for the arc
    pub fn speed(&self, rules: &Dodging, anatomy: &Anatomy) -> Vec3 {
        let long = [rules.dodge_takes, rules.dodge_rolls * ENDS].map(|long| long * anatomy.pace);
        let [dash, over] = long.map(|long| (self.since / long).min(1.0));
        // Up fast, and down again more slowly, when its wings have caught it.
        let arc = self.arc * anatomy.size * 28.9 * over * (1.0 - over).powi(2) * (2.0 - 5.0 * over);
        self.way * (20.0 * dash * (1.0 - dash).powi(3) / long[0]) + Vec3::Y * (arc / long[1])
    }

    /// Something is in its way, which only leaves what goes along that.
    pub fn stops(&mut self, out: Vec3) {
        self.way -= out * self.way.dot(out).min(0.0);
    }

    /// How the body is turned against the way that it would have without this.
    // fixed: a curve that turns it over exactly once
    pub fn twist(&self, rules: &Dodging, anatomy: &Anatomy) -> Quat {
        let at = self.at(rules, anatomy).min(1.0);
        let rolls = if self.throws.x.abs() > SIDEWAYS { self.throws.x.signum() } else { 0.0 };
        // It turns the fastest a moment after the beat, and comes to rest softly.
        let over = at.powi(3) * (20.0 + at * (-45.0 + at * (36.0 - 10.0 * at)));
        let [up, back, down] = TILTS;
        let Vec3 { y, z, .. } = self.throws;
        let nose = up * y.max(0.0) + back * z.max(0.0) - down * (-y).max(0.0);
        Quat::from_rotation_x(nose * swell(at, [0.0, 0.26, 0.34, 1.0])) * Quat::from_rotation_z(-rolls * std::f32::consts::TAU * over)
    }

    /// How much the wings leave their beat for this, from 0 to 1.
    // fixed: how the wings look
    pub fn holds(&self, rules: &Dodging, anatomy: &Anatomy) -> f32 {
        swell(self.at(rules, anatomy), [0.0, 0.08, CATCHES + 0.04, CATCHES + 0.28])
    }

    /// How closed the body is, from 0 to 1. Neck and tail are straight then.
    // fixed: how the body looks
    pub fn tucks(&self, rules: &Dodging, anatomy: &Anatomy) -> f32 {
        let much = self.throws.x.abs().max(-self.throws.y).max(0.45 * self.throws.y);
        much.clamp(0.0, 1.0) * swell(self.at(rules, anatomy), [0.12, 0.30, 0.50, 0.72])
    }

    /// How hard the wings catch the air at its end, from 0 to 1.
    // fixed: how the wings look
    pub fn flares(&self, rules: &Dodging, anatomy: &Anatomy) -> f32 {
        swell(self.at(rules, anatomy), [0.54, 0.78, 0.90, ENDS])
    }

    /// Changes the pose of a wing. `right` is 1 for the right one, and -1 for the left one.
    // fixed: how the wings look
    pub fn bend(&self, anatomy: &Anatomy, poses: &Poses, right: f32, key: &mut Key) {
        let rules = &poses.dodging;
        let at = self.at(rules, anatomy);
        let Vec3 { x, y, z } = self.throws;
        // The outer wing comes down hard while the inner one gives way. Up needs both, and down none. To get back, both
        // reach ahead and push the air away.
        let beats = swell(at, [0.0, 0.07, 0.16, 0.34]);
        let long = swell(at, [0.0, 0.08, 0.30, 0.56]);
        let (outer, inner) = ((-x * right).max(0.0), (x * right).max(0.0));
        let (up, down, back, ahead) = (y.max(0.0), (-y).max(0.0), z.max(0.0), (-z).max(0.0));
        *key = key.mix(&poses.brake, (back * long).min(1.0));
        key.up += beats * (30.0 * inner - 58.0 * outer + 40.0 * down) - long * (52.0 * up.max(0.7 * ahead));
        key.back -= 12.0 * beats * outer.max(up) + 14.0 * long * back;
        key.pitch += 12.0 * beats * (outer - inner) + 12.0 * long * back;
        let shut = 1.0 - 0.5 * beats * inner.max(down).min(1.0);
        (key.elbow, key.open) = (key.elbow * shut, key.open * shut);
        *key = key.mix(&poses.stoop, 0.94 * self.tucks(rules, anatomy));
        *key = key.mix(&poses.pull, 0.8 * self.flares(rules, anatomy));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anatomy::{ADULT, HATCHLING};

    /// Each way is as long as it should be, it is over in time, and the body ends as it began.
    #[test]
    fn a_dodge_goes_as_far_as_it_should_and_ends_level() {
        let rules = &crate::poses::tests::poses().dodging;
        for anatomy in [ADULT, HATCHLING].map(Anatomy::new) {
            let turn = Quat::from_rotation_y(0.7);
            let sides = [(Vec3::X, rules.dodge_aside), (Vec3::NEG_X, rules.dodge_aside)];
            let others = [(Vec3::Y, rules.dodge_up), (Vec3::NEG_Y, rules.dodge_down)];
            let along = [(Vec3::Z, rules.dodge_back), (Vec3::NEG_Z, rules.dodge_ahead)];
            for (way, reach) in [sides, others, along].concat() {
                let mut dodge = Dodge::new(rules, &anatomy, turn, turn * way, 50.0);
                let dt = 1.0 / 480.0;
                let (mut gone, mut caught, mut fastest) = (Vec3::ZERO, 0, 0.0f32);
                let mut last = dodge.twist(rules, &anatomy);
                loop {
                    let (left, catches) = dodge.pass(rules, &anatomy, dt);
                    caught += u32::from(catches);
                    gone += dodge.speed(rules, &anatomy) * dt;
                    let now = dodge.twist(rules, &anatomy);
                    fastest = fastest.max(now.angle_between(last) / dt * anatomy.pace);
                    last = now;
                    if !left {
                        break;
                    }
                }
                let far = gone.dot(turn * way) / anatomy.size;
                assert!((far - reach).abs() < 0.05 && caught == 1, "{way}: {far} sizes, {caught}");
                assert!((gone - turn * way * gone.dot(turn * way)).length() < 0.05 * anatomy.size, "{way}: {gone}");
                assert!(last.angle_between(Quat::IDENTITY) < 1e-2 && dodge.speed(rules, &anatomy) == Vec3::ZERO);
                assert!(fastest < 9.0 && (way.x == 0.0 || fastest > 6.0), "{way}: {fastest}");
                assert!([Dodge::tucks, Dodge::flares, Dodge::holds].iter().all(|of| of(&dodge, rules, &anatomy) == 0.0));
            }
        }
    }
}
