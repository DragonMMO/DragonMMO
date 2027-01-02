//! What a dragon does with the claws of its front paws in a fight.
//!
//! It swipes with one of them, and with the other one the next time. Whoever hangs on the back of another dragon rears up
//! there instead, rakes it with both, and kicks itself off with that.
//!
//! A blow comes from the whole body, as with all animals that do this: the chest turns away and comes around first, the
//! shoulder follows, and the paw comes last and is the fastest. Neck and tail swing against that. What it hits is the
//! business of the simulation. Lengths are in sizes and times in the pace of the dragon, as in [`crate::strike`].

use dragon_core::glam::{Quat, Vec3, Vec3A};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{Anatomy, BODIES, CHEST, HEAD, NECK, SPINE, TAIL};
use crate::dragon::{Dragon, Mode};
use crate::grapple::Side;
use crate::grasp::Limb;
use crate::legs::Foot;
use crate::soar::Spring;
use crate::strike::Mark;
use crate::tree::Places;

/// How long it takes after the way of the claws until all of it is still again: after a swipe, and after a rake with both.
const RESTS: [f32; 2] = [1.20, 1.50]; // fixed: how fast a body like this one comes to rest without a jolt
/// The share of the way of the claws in which they catch on what is there, and at which a swipe is at its mark.
const CATCHES: [f32; 2] = [0.36, 0.80]; // fixed: the paw is in front of its dragon then
const MARKS: f32 = 0.55; // fixed: follows from how the paw speeds up
/// The share of a rake at which claws tear loose, and the body leaves.
const TEARS: f32 = 0.46; // fixed: the paws are at the end of the back then
/// The way of the right paw from its shoulder: where it waits, and where it ends. In between it goes through its mark.
const RAISED: Vec3 = Vec3::new(0.74, 0.50, -0.74); // fixed: follows from the front legs of the model
const CROSSED: Vec3 = Vec3::new(-1.10, -0.92, -0.98); // fixed: follows from the front legs of the model
/// The same for a rake with both: they wait above the head, and end below the belly.
const REARED: Vec3 = Vec3::new(0.50, 1.02, -1.08); // fixed: follows from the front legs of the model
const KICKED: Vec3 = Vec3::new(0.34, -1.62, 0.10); // fixed: follows from the front legs of the model
/// How far a paw goes out for its mark at least and at most, and how far from straight ahead that can be, in radians.
const OUT: [f32; 2] = [0.95, 1.94]; // fixed: follows from the front legs of the model
const ASIDE: f32 = 1.05; // fixed: follows from the front legs of the model
/// How far in front of where the neck begins somebody can be, and be hit.
pub const REACHES: f32 = 1.9; // fixed: follows from the front legs of the model

/// When claws land after a swipe begins that draws the paw back for so long and then is on its way for so long.
pub fn lands(winds: f32, cuts: f32) -> f32 {
    winds + MARKS * cuts
}

/// What a dragon that wants to use its claws needs to know.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Swipe {
    /// Seconds from one to the next.
    pub again: f32,
    /// The share of its strength that this one costs.
    pub costs: f32,
    /// How long it draws its paw back, and how long the way of the claws takes, in its pace.
    pub winds: f32,
    pub cuts: f32,
    /// Somebody who is in reach. Without one, the paw goes where the jaws would go.
    pub mark: Option<Mark>,
}

/// Where in all of that it is. The number says how much of that part is over, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Rests,
    Winds(f32),
    Cuts(f32),
    Returns(f32),
}

/// What a dragon remembers of its claws from tick to tick.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rake {
    /// Seconds since it began, while it goes on.
    since: Option<f32>,
    /// Whether that is a rake with both paws, and which paw it is otherwise. The right one is 0.
    both: bool,
    paw: usize,
    /// How long it draws its paws back this time, and how long their way takes, in its pace.
    winds: f32,
    cuts: f32,
    /// How often it has used its claws.
    count: u32,
    /// Seconds until the next time.
    waits: f32,
    /// Whether the claws have caught on something.
    caught: bool,
    mark: Option<Mark>,
    /// The middle of the way of its paw, from the shoulder and as the chest sees it.
    to: Vec3,
    /// How much each front paw belongs to a blow and not to a leg that walks, from 0 to 1. Others can see that.
    pub(crate) shown: [f32; 2],
}

/// Rises from 0 to 1 between the first two moments, and falls back between the last two.
fn swell(t: f32, [a, b, c, d]: [f32; 4]) -> f32 {
    smoothstep(a, b, t) * smoothstep(d, c, t)
}

/// How far along its way the paw is at some share of the time. It speeds up all the way to its mark.
// fixed: how the paw looks fast
fn along(share: f32) -> f32 {
    let t = share.clamp(0.0, 1.0).powf(1.25);
    t * t * (3.0 - 2.0 * t)
}

impl Rake {
    fn stage(&self, pace: f32) -> Stage {
        let Some(since) = self.since else { return Stage::Rests };
        let (time, winds, cuts) = (since / pace, self.winds, self.cuts);
        if time < winds {
            Stage::Winds(time / winds)
        } else if time < winds + cuts {
            Stage::Cuts((time - winds) / cuts)
        } else {
            Stage::Returns(((time - winds - cuts) / RESTS[usize::from(self.both)]).min(1.0))
        }
    }

    /// Whether it draws a paw back. Others can see that.
    pub fn winds(&self, anatomy: &Anatomy) -> bool {
        matches!(self.stage(anatomy.pace), Stage::Winds(_))
    }

    /// Whether its claws are on their way.
    pub fn cuts(&self, anatomy: &Anatomy) -> bool {
        matches!(self.stage(anatomy.pace), Stage::Cuts(_))
    }

    /// Whether it is about to strike, or does that.
    pub(crate) fn busy(&self, pace: f32) -> bool {
        matches!(self.stage(pace), Stage::Winds(_) | Stage::Cuts(_))
    }

    /// Whether it rakes somebody on whose back it hangs, or has just kicked itself off there.
    pub fn both(&self) -> bool {
        self.both && self.since.is_some()
    }

    /// The paw that swings.
    pub fn paw(&self) -> usize {
        self.paw
    }

    /// How often it has used its claws.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// Whether the claws of a swipe would catch on somebody now.
    pub fn catches(&self, anatomy: &Anatomy) -> bool {
        let there = matches!(self.stage(anatomy.pace), Stage::Cuts(share) if (CATCHES[0]..CATCHES[1]).contains(&share));
        there && !self.both && !self.caught
    }

    /// Whether this is the last moment for that.
    // fixed: a little more than one tick before it is too late
    pub fn passes(&self, anatomy: &Anatomy) -> bool {
        let next = CATCHES[1] - 1.5 * TICK as f32 / (self.cuts * anatomy.pace);
        self.catches(anatomy) && matches!(self.stage(anatomy.pace), Stage::Cuts(share) if share > next)
    }

    /// How far the claws of a rake have come along the back of the other one, from 0 to 1, until they tear loose.
    pub(crate) fn rips(&self, pace: f32) -> Option<f32> {
        match self.stage(pace) {
            Stage::Cuts(share) if self.both && !self.caught => Some(smoothstep(0.0, TEARS, share)),
            _ => None,
        }
    }

    /// Whether the claws of a rake tear loose now.
    pub fn tears(&self, anatomy: &Anatomy) -> bool {
        self.both && !self.caught && matches!(self.stage(anatomy.pace), Stage::Cuts(share) if share >= TEARS)
    }

    /// The claws have caught on something.
    pub fn lands(&mut self) {
        self.caught = true;
    }

    /// How far it is with getting ready for the next time, from 0 to 1, if there are `again` seconds in between.
    // fixed: so that nothing divides by zero
    pub fn ready(&self, again: f32) -> f32 {
        1.0 - (self.waits / again.max(0.01)).clamp(0.0, 1.0)
    }

    /// Seconds until the next time.
    pub fn waits(&self) -> f32 {
        self.waits
    }

    /// How far its body is drawn back for the blow, and how far it is into that, each from 0 to 1. Something that hangs
    /// on it comes `late`.
    // fixed: the body comes around before the paw does
    fn sways(&self, pace: f32, late: f32) -> [f32; 2] {
        let Some(since) = self.since else { return [0.0; 2] };
        let (time, winds, cuts) = (since / pace - late, self.winds, self.cuts);
        let back = swell(time, [0.0, 0.55 * winds, 0.68 * winds, 1.05 * winds]);
        let ends = winds + cuts;
        let through = swell(time, [0.72 * winds, winds + 0.45 * cuts, ends + 0.10, ends + 0.80 * RESTS[usize::from(self.both)]]);
        [back, through]
    }

    /// How far its nose goes up, in radians: it rears a little, and comes down with the blow. After a rake it throws itself
    /// up and back.
    // fixed: how the body moves with a blow, which is only for the eye
    pub(crate) fn nose(&self, pace: f32, stands: bool) -> f32 {
        let [back, through] = self.sways(pace, 0.0);
        match (self.both, stands) {
            (true, _) => 0.34 * back + 0.30 * through,
            (_, true) => 0.19 * back - 0.05 * through,
            (_, false) => 0.17 * back - 0.03 * through,
        }
    }

    /// How far whoever flies rolls into a swipe, in radians, with the right side down: that shoulder goes up with its paw
    /// first, and then comes down with it.
    // fixed: how the body moves with a blow, which is only for the eye
    pub(crate) fn rolls(&self, pace: f32) -> f32 {
        if self.both {
            return 0.0;
        }
        let [back, through] = self.sways(pace, 0.0);
        [1.0, -1.0][self.paw] * (0.40 * through - 0.22 * back)
    }

    /// How far whoever hangs on a back rears up there, from 0 to 1.
    pub(crate) fn rears(&self, pace: f32) -> f32 {
        if self.both { self.sways(pace, 0.0)[0] } else { 0.0 }
    }

    /// How many degrees both wings go up with it. They beat down with the blow.
    // fixed: how the body moves with a blow, which is only for the eye
    pub(crate) fn flaps(&self, pace: f32) -> f32 {
        let [back, through] = self.sways(pace, 0.0);
        if self.both { 44.0 * back - 52.0 * through } else { 15.0 * back - 17.0 * through }
    }

    /// How far whoever stands on the ground opens its wings for it, from 0 to 1.
    // fixed: how the body moves with a blow, which is only for the eye
    pub(crate) fn flares(&self, pace: f32) -> f32 {
        let Some(since) = self.since.filter(|_| !self.both) else { return 0.0 };
        let ends = self.winds + self.cuts;
        0.44 * swell(since / pace, [0.05, 0.75 * self.winds, ends, ends + 0.9])
    }

    /// How far its mouth is open with that, and how quickly it gets there.
    // fixed: only for the eye
    pub(crate) fn gape(&self, pace: f32) -> Option<(f32, f32)> {
        match self.stage(pace) {
            Stage::Winds(_) => Some((0.28, 6.0)),
            Stage::Cuts(_) => Some((if self.both { 0.85 } else { 0.62 }, 10.0)),
            Stage::Returns(share) if share < 0.25 => Some((0.35, 5.0)),
            _ => None,
        }
    }

    /// How much a front paw belongs to a blow and not to a leg that walks, from 0 to 1.
    // fixed: how a paw leaves the ground and gets back there without a jolt
    pub(crate) fn swings(&self, pace: f32, leg: usize) -> f32 {
        if !(self.both || self.paw == leg) {
            return 0.0;
        }
        match self.stage(pace) {
            Stage::Rests => 0.0,
            Stage::Winds(share) => smoothstep(0.0, 0.5, share),
            Stage::Cuts(_) => 1.0,
            Stage::Returns(share) => smoothstep(0.45, 0.08, share),
        }
    }

    /// Where a paw is on its way after some seconds, from its shoulder and as the chest sees it, and where its palm
    /// points. None once it stands or hangs as always.
    // fixed: follows from the front legs of the model
    fn way(&self, anatomy: &Anatomy, leg: usize, seconds: f32) -> Option<(Vec3, Vec3)> {
        let at = Self { since: Some(seconds.max(0.0)), ..self.clone() };
        let side = Vec3::new([1.0, -1.0][leg], 1.0, 1.0);
        let stage = at.stage(anatomy.pace);
        if self.both {
            let (to, palm) = match stage {
                Stage::Winds(share) => (REARED + Vec3::new(0.0, 0.05, 0.10) * share, Vec3::new(-0.15, -0.55, -0.85)),
                Stage::Cuts(_) => (KICKED, Vec3::new(-0.10, -0.55, 0.85)),
                Stage::Returns(share) if share < 0.12 => (KICKED, Vec3::new(-0.10, -0.40, 0.90)),
                _ => return None,
            };
            return Some((to * side * anatomy.size, palm * side));
        }
        let (from, to, end) = (RAISED * side, self.to / anatomy.size, CROSSED * side);
        // A bend that goes through all three.
        let bend = 2.0 * to - 0.5 * (from + end);
        let point = |u: f32| from * (1.0 - u).powi(2) + bend * (2.0 * u * (1.0 - u)) + end * (u * u);
        let slope = |u: f32| (bend - from) * (1.0 - u) + (end - bend) * u;
        let (at, palm) = match stage {
            Stage::Winds(share) => {
                // It goes on drawing back until it strikes.
                (from + Vec3::new(0.06, 0.05, 0.10) * side * share, slope(0.12))
            }
            Stage::Cuts(share) => (point(along(share)), slope(along(share).clamp(0.12, 0.85))),
            Stage::Returns(share) if share < 0.10 => (end, slope(0.85)),
            _ => return None,
        };
        Some((at * anatomy.size, palm))
    }
}

impl Dragon {
    /// Whether its front paws are free to strike.
    fn paws_free(&self) -> bool {
        let able = (self.poses() || self.grapple.clings()) && self.mode != Mode::Water && !self.crash.tumbles();
        able && ![Limb::Right, Limb::Left].into_iter().any(|limb| self.grasp.holds(limb))
    }

    /// The wish to use the claws, if they are ready for that and it has the strength.
    pub(crate) fn claws(&self, anatomy: &Anatomy, wish: Option<Swipe>) -> Option<Swipe> {
        let rake = &self.fight.rake;
        let ready = rake.waits <= 0.0 && !rake.busy(anatomy.pace) && self.paws_free();
        wish.filter(|wish| ready && self.reserve >= wish.costs)
    }

    /// Turns the wish to use the claws into the next step of that. `free` says whether it has nothing else to do.
    // fixed: how soon others see that a paw is no longer a leg that walks
    pub(crate) fn rakes(&mut self, anatomy: &Anatomy, places: &Places, wish: Option<Swipe>, aim: Vec3A, free: bool) {
        let (dt, pace, size) = (TICK as f32, anatomy.pace, anatomy.size);
        let hangs = self.grapple.side() == Some(Side::Back);
        let (able, begins) = (self.paws_free(), self.claws(anatomy, wish).filter(|_| free));
        let rake = &mut self.fight.rake;
        rake.waits = (rake.waits - dt).max(0.0);
        rake.since = rake.since.map(|since| since + dt).filter(|_| able);
        let ends = rake.winds + rake.cuts;
        // Whoever is thrown off before its claws come down has nothing to rake any more.
        if rake.both != hangs && rake.winds(anatomy) {
            rake.since = Some(ends * pace);
        }
        if rake.stage(pace) == Stage::Returns(1.0) {
            rake.since = None;
        }
        if let Some(wish) = begins {
            self.reserve -= wish.costs;
            *rake = Rake {
                since: Some(0.0),
                both: hangs,
                // The paws take turns.
                paw: rake.count as usize % 2,
                winds: wish.winds,
                cuts: wish.cuts,
                count: rake.count + 1,
                waits: wish.again,
                caught: false,
                mark: wish.mark,
                to: Vec3::ZERO,
                shown: rake.shown,
            };
        }
        let shown = [0, 1].map(|leg| rake.swings(pace, leg));
        for (now, aim) in rake.shown.iter_mut().zip(shown) {
            *now += (aim - *now) * (1.0 - (-14.0 * dt / pace).exp());
        }
        // It sees its mark until the claws are on their way. After that they go to where that would be.
        rake.mark = match wish.filter(|_| rake.winds(anatomy)) {
            Some(wish) => wish.mark,
            None => rake.mark.map(|mark| Mark { at: mark.at + (mark.velocity * dt).as_dvec3(), ..mark }),
        };
        let Some(since) = rake.since.filter(|_| !rake.both) else { return };
        let shoulder = places.point(CHEST, anatomy.hips[rake.paw] - anatomy.hinges[CHEST].at);
        let left = (lands(rake.winds, rake.cuts) * pace - since).max(0.0);
        let line = rake.mark.map_or(aim * (OUT[1] * size), |mark| {
            (mark.at - self.position).as_vec3a() - shoulder + Vec3A::from(mark.velocity - self.velocity) * left
        });
        let line = Vec3::from(places.turn[CHEST].transpose() * line);
        let way = line.normalize_or(Vec3::NEG_Z);
        let turn = way.dot(Vec3::NEG_Z).clamp(-1.0, 1.0).acos();
        let axis = Vec3::NEG_Z.cross(way).normalize_or(Vec3::X);
        let way = Quat::from_axis_angle(axis, turn.min(ASIDE)) * Vec3::NEG_Z;
        rake.to = way * line.length().clamp(OUT[0] * size, OUT[1] * size);
    }

    /// What back, neck and tail do with a blow. That comes on top of all else.
    // fixed: how the body moves with a blow, which is only for the eye
    pub(crate) fn swings(&self, anatomy: &Anatomy, aim: &mut [f32; BODIES]) {
        let (rake, pace) = (&self.fight.rake, anatomy.pace);
        if rake.since.is_none() {
            return;
        }
        let [back, through] = rake.sways(pace, 0.0);
        let [neck_back, neck_through] = rake.sways(pace, 0.10);
        if rake.both {
            aim[SPINE] += 0.40 * back - 0.44 * through;
            // The head goes up and back like that of a snake, and comes down between the paws.
            aim[NECK] += 0.62 * neck_back - 0.10 * neck_through;
            aim[NECK + 2] += 0.12 * neck_back - 0.20 * neck_through;
            aim[HEAD] += -0.55 * neck_back + 0.10 * neck_through;
        } else {
            let side = [1.0, -1.0][rake.paw];
            aim[SPINE] += 0.16 * back - 0.13 * through;
            aim[SPINE + 1] += side * (0.44 * back - 0.50 * through);
            aim[SPINE + 2] += side * (-0.30 * back + 0.42 * through);
            // The eyes stay on whom it hits, and the neck leans out of the way of the paw.
            aim[NECK] += 0.16 * neck_back + 0.12 * neck_through;
            aim[NECK + 1] += side * (-0.34 * neck_back + 0.18 * neck_through);
            aim[NECK + 3] += side * (-0.10 * neck_back + 0.26 * neck_through);
            aim[HEAD] -= 0.14 * neck_back + 0.06 * neck_through;
            aim[HEAD + 2] += side * (0.14 * neck_back - 0.24 * neck_through);
        }
        for part in 0..4 {
            let [back, through] = rake.sways(pace, 0.12 + 0.16 * part as f32);
            if rake.both {
                aim[TAIL + 2 * part] += [0.16, 0.18, 0.18, 0.16][part] * (through - 1.2 * back);
            } else {
                let side = [1.0, -1.0][rake.paw];
                aim[TAIL + 2 * part] += 0.06 * back + 0.07 * through;
                aim[TAIL + 2 * part + 1] += side * [0.16, 0.22, 0.26, 0.28][part] * (back - 1.35 * through);
            }
        }
    }

    /// Moves the paws that strike on their way, from where they were `before`, instead of where they would stand or hang.
    // fixed: springs that move a paw without a jolt
    pub(crate) fn slashes(&mut self, anatomy: &Anatomy, places: &Places, before: &[Foot; 2], dt: f32) {
        let pace = anatomy.pace;
        let Some(since) = self.fight.rake.since else { return };
        let stands = self.mode == Mode::Ground && !self.grapple.clings();
        let floor = self.legs.height + f64::from(0.10 * anatomy.size);
        for (leg, foot) in before.iter().enumerate() {
            if !(self.fight.rake.both || self.fight.rake.paw == leg) {
                continue;
            }
            let rake = &self.fight.rake;
            let Some((now, palm)) = rake.way(anatomy, leg, since) else { continue };
            // Where it would have been a tick ago is on the same part of the way, or the paw would jump to it.
            let last = if rake.starts(pace, since, dt) { now } else { rake.way(anatomy, leg, since - dt).map_or(now, |way| way.0) };
            let hip = Vec3::from(anatomy.hips[leg] - anatomy.hinges[CHEST].at);
            let (now, last) = (hip + now, hip + last);
            let moves = (now - last) / dt;
            let quick = if rake.winds(anatomy) { 7.5 } else { 13.0 } / pace;
            let mut local = Vec3::ZERO;
            let mut drift = Vec3::ZERO;
            for i in 0..3 {
                let mut off = Spring { at: foot.local[i] - last[i], speed: foot.drift[i] - moves[i] };
                off.follow(0.0, quick, 0.95, dt);
                (local[i], drift[i]) = (now[i] + off.at, moves[i] + off.speed);
            }
            local = hip + (local - hip).clamp_length_max(0.985 * anatomy.reach[leg]);
            let mut at = self.position + places.point(CHEST, local.into()).as_dvec3();
            if stands && at.y < floor {
                at.y = floor;
                local = (places.turn[CHEST].transpose() * ((at - self.position).as_vec3a() - places.at[CHEST])).into();
            }
            let up = Vec3::from(places.turn[CHEST] * Vec3A::from(-palm)).normalize_or(Vec3::Y);
            let up = foot.up.lerp(up, 1.0 - (-14.0 * dt / pace).exp()).normalize_or(up);
            self.legs.lifts(leg, at, up, 0.62 * pace);
            (self.legs.feet[leg].local, self.legs.feet[leg].drift) = (local, drift);
        }
        self.hooks(anatomy, dt);
    }

    /// Spreads the toes of a paw that is drawn back, and hooks its claws when it strikes.
    // fixed: how the toes of the model bend
    pub(crate) fn hooks(&mut self, anatomy: &Anatomy, dt: f32) {
        let pace = anatomy.pace;
        for leg in 0..2 {
            if !(self.fight.rake.both || self.fight.rake.paw == leg) {
                continue;
            }
            let (aim, quick) = match self.fight.rake.stage(pace) {
                Stage::Winds(_) => (-0.85, 9.0),
                Stage::Cuts(share) => (lerp(-0.20, 0.60, smoothstep(0.15, 0.8, share)), 16.0),
                _ => continue,
            };
            let grip = &mut self.grasp.grip[leg];
            *grip += (aim - *grip) * (1.0 - (-quick * dt / pace).exp());
        }
    }
}

impl Rake {
    /// Whether a new part of all that has just begun.
    fn starts(&self, pace: f32, since: f32, dt: f32) -> bool {
        let before = Self { since: Some((since - dt).max(0.0)), ..self.clone() }.stage(pace);
        std::mem::discriminant(&before) != std::mem::discriminant(&self.stage(pace))
    }
}
