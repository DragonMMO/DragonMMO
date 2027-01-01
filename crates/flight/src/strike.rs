//! What a body does in a fight: it bites, throws itself aside, and flinches. Its claws are in [`crate::rake`].
//!
//! Nothing here knows who fights whom, or how much a bite hurts. That is the business of the simulation. A
//! bite never bends the path of a dragon either, neither its own nor that of the other one.
//!
//! Lengths are in sizes, times in the pace of the dragon and speeds in its unit, so all sizes move alike.

use defs::{Biting, Dodging};
use dragon_core::glam::{DVec3, Vec3, Vec3A};
use dragon_core::{TICK, lerp};
use serde::{Deserialize, Serialize};

use crate::anatomy::{ARM, Anatomy, BODIES, CHEST, HAND, HEAD, MOUTH, NECK, PELVIS, ROOT, SKULL, TAIL, WING};
use crate::dragon::{Dragon, Mode};
use crate::grasp::{Limb, arrive, mouth};
use crate::hurl::{Hurl, Throw};
use crate::pilot::unit;
use crate::pose::Pose;
use crate::rake::{Rake, Swipe};
use crate::tree::Places;

/// The jaws can close around something once only this share of the way there is left.
const SHUTS: f32 = 0.25; // fixed: the jaws of the model need the rest of the way to open
/// How long the head takes to come back.
const RESTS: f32 = 1.1; // fixed: how fast a neck like this one moves without a jolt
/// How far in front of where the neck begins the head waits, how far above that, and how far it darts.
const COILS: f32 = 1.9; // fixed: follows from the neck of the model
const RAISES: f32 = 0.55; // fixed: follows from the neck of the model
pub const REACHES: f32 = 3.15; // fixed: follows from the neck of the model
/// How long throwing itself aside takes.
const THROWS: f32 = 0.22; // fixed: about half a wingbeat, or one wouldn't see where the push comes from
/// How long a turn of the body by a snap takes, and the fastest one, in radians in its pace.
const SHAKES: f32 = 0.10; // fixed: only for the eye
const WHIRLS: f32 = 2.6; // fixed: only for the eye

/// What a dragon wants in a fight right now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Intent {
    /// Bites as soon as it can, and again and again while this is true.
    pub bite: bool,
    /// Seconds from one bite to the next.
    pub again: f32,
    /// Where it throws itself.
    pub snap: Option<Vec3>,
    /// Where the jaws should go.
    pub aim: Vec3,
    /// Somebody who is close to that and in reach.
    pub mark: Option<Mark>,
    /// Whoever threatens it. Its eyes go there.
    pub watches: Option<Vec3>,
    /// A ball of fire grows between its jaws while this is there, and flies as soon as it is gone.
    pub hurl: Option<Throw>,
    /// Uses its claws as soon as it can, and again and again while this is there.
    pub swipe: Option<Swipe>,
}

/// A place on somebody else.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub at: DVec3,
    pub velocity: Vec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum Bite {
    #[default]
    Rests,
    /// The head is drawn back since so many seconds.
    Winds(f32),
    /// It will be there in so many seconds: a place as the chest sees it, and how fast it goes through that.
    /// Its mark flies straight on from the moment in which this began. So whoever throws itself aside after
    /// that is somewhere else.
    Lunges { left: f32, mark: Option<Mark>, to: Vec3, with: Vec3 },
    /// It goes back for so many seconds.
    Returns(f32),
}

/// What a dragon remembers of its fight from tick to tick.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fight {
    bite: Bite,
    /// How often it has bitten.
    bites: u32,
    /// Seconds until the next bite, and until the next snap.
    waits: f32,
    again: f32,
    /// How far the mouth is open.
    pub(crate) gape: f32,
    /// Whom it keeps its eyes on, while it flies somewhere else.
    pub(crate) eyes: Option<Vec3>,
    /// Where the head waits, as the chest sees it.
    coil: Vec3,
    /// What is left to give of a snap, as speed and as spin.
    snaps: Vec3,
    whirl: Vec3,
    /// What it does with a ball of fire.
    pub hurl: Hurl,
    /// And with its claws.
    pub rake: Rake,
}

impl Fight {
    /// Whether it is about to bite. Others can see that.
    pub fn winds(&self) -> bool {
        matches!(self.bite, Bite::Winds(_))
    }

    /// Whether its jaws are on their way.
    pub fn lunges(&self) -> bool {
        matches!(self.bite, Bite::Lunges { .. })
    }

    /// How often it has bitten.
    pub fn bites(&self) -> u32 {
        self.bites
    }

    /// Whether it could throw itself aside now.
    pub fn snaps(&self) -> bool {
        self.again <= 0.0
    }

    /// How far it is with getting ready to throw itself aside again, from 0 to 1.
    pub fn rested(&self, rules: &Dodging, anatomy: &Anatomy) -> f32 {
        1.0 - (self.again / (rules.dodge_again * anatomy.pace)).clamp(0.0, 1.0)
    }

    /// Whether it threw itself aside in this very tick.
    // fixed: only so that rounding doesn't hide it
    pub fn threw(&self, rules: &Dodging, anatomy: &Anatomy) -> bool {
        self.again >= rules.dodge_again * anatomy.pace - 1e-5
    }

    /// Something turns its body, in radians per second. That comes softly.
    pub(crate) fn jolts(&mut self, spin: Vec3) {
        self.whirl += spin;
    }

    /// Whether it threw itself aside just now. No jaws catch it then, however wide its wings are.
    pub fn slips(&self, rules: &Dodging, anatomy: &Anatomy) -> bool {
        self.again > ((rules.dodge_again - rules.dodge_safe) * anatomy.pace).max(0.0)
    }

    /// Seconds until the next bite.
    pub fn waits(&self) -> f32 {
        self.waits
    }

    /// How far it is with getting ready for the next bite, from 0 to 1, if there are `again` seconds between them.
    // fixed: so that nothing divides by zero
    pub fn ready(&self, again: f32) -> f32 {
        1.0 - (self.waits / again.max(0.01)).clamp(0.0, 1.0)
    }

    /// The jaws have closed around something.
    pub fn lands(&mut self, anatomy: &Anatomy) {
        self.bite = Bite::Returns(RESTS * anatomy.pace);
    }

    /// Whether the jaws are far enough out to close around something.
    pub fn snaps_shut(&self, rules: &Biting, anatomy: &Anatomy) -> bool {
        matches!(self.bite, Bite::Lunges { left, .. } if left < SHUTS * rules.lunges * anatomy.pace)
    }

    /// How its jaws speed up, seen from the chest, if they have something to do in a fight. `rest` is where
    /// they would be without it.
    // fixed: springs that move the head without a jolt
    pub(crate) fn jaws(&self, anatomy: &Anatomy, at: Vec3, speed: Vec3, rest: Vec3) -> Option<Vec3> {
        let pace = anatomy.pace;
        let follow = |to: Vec3, quick: f32, calm: f32| (to - at) * (quick / pace).powi(2) - speed * (2.0 * calm * quick / pace);
        match self.bite {
            Bite::Rests | Bite::Returns(_) if self.hurl.busy() => self.hurl.jaws(anatomy, at, speed, rest),
            Bite::Rests => self.hurl.jaws(anatomy, at, speed, rest),
            Bite::Winds(_) => Some(follow(self.coil, 8.0, 0.9)),
            Bite::Lunges { left, to, with, .. } => Some(arrive(at, speed, to, with, left)),
            // It gives way, and then goes back to where it was.
            Bite::Returns(left) if left > 0.35 * pace => Some(follow(rest, lerp(4.0, 2.0, left / (RESTS * pace)), 1.0)),
            Bite::Returns(_) => None,
        }
    }
}

/// Kinds of parts that can be hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Part {
    Head,
    /// Neck, chest and hips.
    Body,
    Wing,
    Tail,
}

/// A round piece of a dragon that others can touch, from the position of the dragon.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub part: Part,
    pub body: usize,
    pub ends: [Vec3A; 2],
    pub radius: f32,
}

impl Dragon {
    /// All that others can touch, but for the legs and the skin of the wings.
    pub fn pieces(&self, anatomy: &Anatomy, places: &Places) -> Vec<Piece> {
        pieces(anatomy, places, self.open)
    }

    /// Between the teeth.
    pub fn jaws(&self, anatomy: &Anatomy) -> DVec3 {
        self.position + mouth(anatomy, &self.places(anatomy)).as_dvec3()
    }

    /// Where the neck begins. Jaws reach [`REACHES`] sizes from there.
    pub fn throat(&self, anatomy: &Anatomy) -> DVec3 {
        self.position + self.places(anatomy).at[NECK].as_dvec3()
    }

    /// Turns what it wants in a fight into movements. Call it in each tick before the dragon moves, and after
    /// [`Self::hunt`].
    // fixed: how the neck coils and the head turns
    pub fn fights(&mut self, rules: &Biting, dodging: &Dodging, anatomy: &Anatomy, intent: &Intent) {
        let (dt, pace, size) = (TICK as f32, anatomy.pace, anatomy.size);
        let awake = self.mode != Mode::Water;
        let free = awake && !self.grasp.holds(Limb::Jaws) && !self.grasp.reaches();
        // A blow comes from the whole body, so jaws and claws take turns.
        let claws = self.fight.rake.busy(pace);
        // On a back jaws never rest, so claws would never have their turn if they didn't come first.
        let claws = claws || free && self.claws(anatomy, intent.swipe).is_some() && !self.fight.winds() && !self.fight.lunges();
        self.fight.again = (self.fight.again - dt).max(0.0);
        self.fight.waits = (self.fight.waits - dt).max(0.0);
        if let Some(way) = intent.snap.and_then(|way| way.try_normalize()).filter(|_| awake) {
            self.snaps(dodging, anatomy, way);
        }

        // The eyes stay on whoever threatens it, and it still flies where it wants to.
        self.fight.eyes = intent.watches.filter(|_| self.mode == Mode::Air).and_then(|there| there.try_normalize());

        let places = self.places(anatomy);
        let back = places.turn[CHEST].transpose();
        let neck = places.at[NECK];
        let seen = |p: Vec3A| Vec3::from(back * (p - places.at[CHEST]));
        let aim = Vec3A::from(intent.aim.normalize_or(self.ahead()));
        // The way of the jaws, seen from where the neck begins, in so many seconds.
        let target = |mark: Option<Mark>, left: f32| {
            let line = aim * (REACHES * size);
            let Some(mark) = mark else { return line };
            let there = (mark.at - self.position).as_vec3a() - neck + Vec3A::from(mark.velocity - self.velocity) * left;
            // It goes for the mark, as far as it can turn there.
            there.clamp_length(1.2 * size, REACHES * size)
        };
        self.fight.bite = match self.fight.bite {
            _ if !free => Bite::Rests,
            Bite::Rests | Bite::Returns(_) if intent.bite && self.fight.waits <= 0.0 && !self.fight.hurl.busy() && !claws => {
                self.fight.waits = intent.again;
                self.fight.bites += 1;
                Bite::Winds(0.0)
            }
            Bite::Rests => Bite::Rests,
            Bite::Winds(since) if since < rules.winds_up * pace => Bite::Winds(since + dt),
            Bite::Winds(_) => Bite::Lunges { left: rules.lunges * pace, mark: intent.mark, to: Vec3::ZERO, with: Vec3::ZERO },
            Bite::Lunges { left, .. } if left <= -0.12 * pace => Bite::Returns(RESTS * pace),
            Bite::Lunges { left, mark, to, with } => {
                let mark = mark.map(|mark| Mark { at: mark.at + (mark.velocity * dt).as_dvec3(), ..mark });
                Bite::Lunges { left: left - dt, mark, to, with }
            }
            Bite::Returns(left) if left <= 0.0 => Bite::Rests,
            Bite::Returns(left) => Bite::Returns(left - dt),
        };
        match self.fight.bite {
            Bite::Winds(_) => {
                let way = target(intent.mark, rules.lunges * pace).normalize_or(aim);
                let up = (places.turn[CHEST].y_axis - way * places.turn[CHEST].y_axis.dot(way)).normalize_or_zero();
                let coil = seen(neck + way * (COILS * size) + up * (RAISES * size));
                self.fight.coil = self.within(anatomy, &places, coil).0;
            }
            Bite::Lunges { left, mark, .. } if left > 0.0 => {
                let line = target(mark, left);
                let (to, _) = self.within(anatomy, &places, seen(neck + line));
                // It goes through there as fast as it can.
                let with = Vec3::from(back * line.normalize_or(aim)) * (2.4 * size / (rules.lunges * pace));
                self.fight.bite = Bite::Lunges { left, mark, to, with };
            }
            _ => {}
        }
        let bites = matches!(self.fight.bite, Bite::Winds(_) | Bite::Lunges { .. });
        self.hurls(anatomy, &places, intent.hurl, free && !bites && !self.fight.rake.busy(pace));
        self.rakes(anatomy, &places, intent.swipe, aim, free && !bites && !self.fight.hurl.busy());
        // It opens its mouth while it waits, and snaps it shut.
        let (gape, quick) = match self.fight.bite {
            Bite::Winds(_) => (0.70, 6.0),
            Bite::Lunges { left, .. } if left > 0.0 => (1.0, 12.0),
            _ => self.fight.hurl.gape(anatomy).or(self.fight.rake.gape(pace)).unwrap_or((0.0, 24.0)),
        };
        self.fight.gape += (gape - self.fight.gape) * (1.0 - (-quick * dt / pace).exp());
    }

    /// One hard beat of the wings throws it aside. Whoever has its head drawn back keeps that, and bites from there.
    // fixed: how the body turns with a dodge, which is only for the eye
    fn snaps(&mut self, rules: &Dodging, anatomy: &Anatomy, way: Vec3) {
        // On the ground that only helps to shake somebody off.
        if !(self.mode == Mode::Air || self.grapple.bound()) || !self.fight.snaps() || self.reserve < rules.dodge_costs {
            return;
        }
        self.reserve -= rules.dodge_costs;
        self.fight.snaps = way * (rules.dodge_speed * unit(anatomy));
        self.fight.again = rules.dodge_again * anatomy.pace;
        // It rolls to that side, and its nose goes up or down.
        let side = way.dot(self.turn * Vec3::X);
        let up = way.dot(self.turn * Vec3::Y);
        self.fight.whirl += (self.ahead() * side * 2.2 + self.turn * Vec3::X * up * 0.8) / anatomy.pace;
    }

    /// How much it throws itself to its right and up right now, from -1 to 1. Its wings show that.
    pub(crate) fn throws(&self, rules: &Dodging, anatomy: &Anatomy) -> [f32; 2] {
        let snap = self.turn.inverse() * self.fight.snaps / (rules.dodge_speed * unit(anatomy));
        [snap.x.clamp(-1.0, 1.0), snap.y.clamp(-1.0, 1.0)]
    }

    /// Somebody bites a body at a place, from the position of the dragon, and pulls it that `way`. What is hit gives
    /// way, and so does all that it hangs on. One sees that, but it never changes where the dragon flies.
    // fixed: how a bitten part gives way, which is only for the eye
    pub fn flinch(&mut self, anatomy: &Anatomy, places: &Places, body: usize, at: Vec3A, way: Vec3A) {
        self.recoils(anatomy, places, body, at, way, 1.0);
    }

    /// The same for something that pushes softly, but in many ticks. `much` is 1 for a bite.
    // fixed: how a part that is hit gives way, which is only for the eye
    pub fn recoils(&mut self, anatomy: &Anatomy, places: &Places, body: usize, at: Vec3A, way: Vec3A, much: f32) {
        let fastest = 2.5 / anatomy.pace;
        let mut joint = body;
        while joint != PELVIS {
            let arm = at - places.at[joint];
            let bends = places.axis[joint].dot(arm.cross(way)) / arm.length().max(0.2 * anatomy.size);
            self.rates[joint] = (self.rates[joint] + bends * fastest * much).clamp(-2.0 * fastest, 2.0 * fastest);
            joint = anatomy.hinges[joint].parent;
        }
    }

    /// Something throws its body around, in radians per second. It comes back by itself.
    pub fn bucks(&mut self, spin: Vec3) {
        self.fight.jolts(spin);
    }

    /// Ends everything that a fight did to it.
    pub fn calm(&mut self) {
        self.fight = Fight::default();
    }

    /// Gives a part of what a snap does to its speed. The rest of it comes as a spin.
    // fixed: less than anyone could see
    pub(crate) fn shaken(&mut self, anatomy: &Anatomy, dt: f32) -> Vec3 {
        let give = |left: &mut Vec3, long: f32| {
            let part = *left * (1.0 - (-dt / (long * anatomy.pace)).exp());
            *left -= part;
            if left.length_squared() < 1e-8 {
                *left = Vec3::ZERO;
            }
            part
        };
        self.velocity += give(&mut self.fight.snaps, THROWS);
        give(&mut self.fight.whirl, SHAKES).clamp_length_max(WHIRLS / anatomy.pace)
    }
}

impl Pose {
    /// The same as [`Dragon::pieces`], for whoever only sees it.
    pub fn pieces(&self, anatomy: &Anatomy) -> Vec<Piece> {
        pieces(anatomy, &self.places(anatomy), self.open)
    }
}

/// How thick the arm and the hand of a wing are, in sizes.
pub const WINGS: [f32; 2] = [0.16, 0.10]; // fixed: how thick the model is

/// The same for a dragon whose wings are so far open.
pub(crate) fn pieces(anatomy: &Anatomy, places: &Places, open: [f32; 2]) -> Vec<Piece> {
    let trunk = anatomy.tubes.iter().map(|tube| {
        let along = tube.along * (0.5 * tube.length);
        let part = match tube.body {
            PELVIS..HEAD => Part::Body,
            HEAD..TAIL => Part::Head,
            _ => Part::Tail,
        };
        let ends = [tube.middle - along, tube.middle + along].map(|end| places.point(tube.body, end));
        Piece { part, body: tube.body, ends, radius: tube.radius }
    });
    let wings = (0..2).flat_map(|side| {
        let shape = anatomy.wing(side, open[side]);
        let (arm, hand) = (WING[side] + ARM, WING[side] + HAND);
        let [shoulder, wrist, tip] = [places.at[arm], places.at[hand], places.point(hand, shape.tip - shape.wrist)];
        let size = anatomy.size;
        [(arm, [shoulder, wrist], WINGS[0]), (hand, [wrist, tip], WINGS[1])].map(|(body, ends, radius)| Piece {
            part: Part::Wing,
            body,
            ends,
            radius: radius * size,
        })
    });
    trunk.chain(wings).collect()
}

/// The points of two straight lines that are closest to each other.
// fixed: so that nothing divides by zero
pub fn closest([a, b]: [Vec3A; 2], [c, d]: [Vec3A; 2]) -> (Vec3A, Vec3A) {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, uv, vv) = (u.length_squared(), u.dot(v), v.length_squared());
    let (uw, vw) = (u.dot(w), v.dot(w));
    let wide = uu * vv - uv * uv;
    let s = if wide > 1e-9 { ((uv * vw - vv * uw) / wide).clamp(0.0, 1.0) } else { 0.0 };
    let t = (uv * s + vw) / vv.max(1e-9);
    // Beyond an end of the second line, the first one has another closest point.
    let (s, t) = if (0.0..=1.0).contains(&t) {
        (s, t)
    } else {
        let t = t.clamp(0.0, 1.0);
        (((uv * t - uw) / uu.max(1e-9)).clamp(0.0, 1.0), t)
    };
    (a + u * s, c + v * t)
}

const _: () = assert!(SKULL < TAIL && TAIL < WING[0] && WING[1] + HAND < BODIES);

/// How far the jaws of one dragon are from the skin of another one in metres, and how much they point there.
pub fn gap(poses: [&Pose; 2], anatomies: [&Anatomy; 2]) -> (f32, f32) {
    let places = poses[0].places(anatomies[0]);
    let from = (MOUTH - ROOT) * anatomies[0].size - anatomies[0].hinges[SKULL].at;
    let mouth = places.point(SKULL, from) + (poses[0].position - poses[1].position).as_vec3a();
    let look = places.turn[SKULL] * Vec3A::NEG_Z;
    let places = poses[1].places(anatomies[1]);
    let near = anatomies[1].tubes.iter().map(|tube| {
        let along = tube.along * (0.5 * tube.length);
        let [a, b] = [tube.middle - along, tube.middle + along].map(|end| places.point(tube.body, end));
        let t = ((mouth - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        let to = a + (b - a) * t - mouth;
        (to.length() - tube.radius, to)
    });
    let (gap, to) = near.min_by(|a, b| a.0.total_cmp(&b.0)).expect("a dragon has a body");
    (gap, look.dot(to.normalize_or_zero()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_find_their_closest_points() {
        let v = Vec3A::new;
        // Crossing, side by side, and end to end.
        let (p, q) = closest([v(-1.0, 0.0, 0.0), v(1.0, 0.0, 0.0)], [v(0.2, 1.0, -1.0), v(0.2, 1.0, 1.0)]);
        assert!(p.distance(v(0.2, 0.0, 0.0)) < 1e-5 && q.distance(v(0.2, 1.0, 0.0)) < 1e-5, "{p} {q}");
        let (p, q) = closest([v(0.0, 0.0, 0.0), v(2.0, 0.0, 0.0)], [v(1.0, 0.5, 0.0), v(4.0, 0.5, 0.0)]);
        assert!((p.distance(q) - 0.5).abs() < 1e-5);
        let (p, q) = closest([v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0)], [v(3.0, 0.0, 0.0), v(4.0, 1.0, 0.0)]);
        assert!(p.distance(v(1.0, 0.0, 0.0)) < 1e-5 && q.distance(v(3.0, 0.0, 0.0)) < 1e-5, "{p} {q}");
    }
}
