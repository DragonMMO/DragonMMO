//! What happens to a dragon that flies into something.
//!
//! How fast it goes into the land decides that. A graze only jolts it, and it slides along. A hard hit throws it
//! back and turns it around the part that was hit, and for a moment it doesn't obey well. In a crash it loses hold of
//! itself: it is a limp body with weight in all its parts then, which tumbles, slides and falls, until it finds its
//! wings or its feet again. Whatever hangs on the trunk still flies on when that stops, so neck, tail and wings swing.
//!
//! Speeds are in units of the dragon here, see [`unit`], and times in its pace, so all sizes crash alike. `tumbles` is the
//! speed from which on it loses hold of itself. That one is in the ontology.

use dragon_core::glam::{DVec3, Vec3, Vec3A};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{ARM, Anatomy, BODIES, CHEST, GRAVITY, HAND, HEAD, MOUTH, NECK, PELVIS, ROOT, SKULL, SPINE, TAIL, WING};
use crate::dragon::{Around, CALM, Dragon, Goal, Mode, Moment, WILLS};
use crate::grasp::Limb;
use crate::legs::Way;
use crate::pilot::unit;
use crate::room::outline;
use crate::tree::{Drive, Places, Push, momentum};

/// So fast into something, it only grazes that.
pub const GRAZES: f32 = 1.2;
/// The fastest that still makes a difference.
const WORST: f32 = 18.0;
/// How long it has no hold of itself after the lightest crash and after the worst one.
const LIMP: [f32; 2] = [2.0, 4.6];
/// How long it doesn't obey well after a hit that is nearly a crash.
const DAZED: f32 = 2.2;
/// How fast a wall and the ground throw it back at most, and at which speed into them that is half as much. A body is
/// no ball, and what falls onto the ground stays there.
const BOUNCE: [f32; 2] = [2.4, 1.2];
const HALF: f32 = 6.0;
/// How much of its speed into something it also loses along the way, from a graze to a crash.
const RUBS: [f32; 2] = [0.30, 0.55];
/// How hard it brakes while it slides over something, in weights.
const SCRAPES: f32 = 0.35;
/// How hard a limp body does that.
pub(crate) const DRAGS: f32 = 0.80;
/// How fast the ground pushes it out at most.
pub(crate) const THROWS: f32 = 0.6;
/// The square of how far its weight is from its middle, in sizes, for how fast a blow turns it.
const SPREAD: f32 = 2.4;
/// The fastest that a blow turns it, in radians.
const WHIRLS: f32 = 3.4;
/// The fastest that its joints bend, in radians.
const WHIPS: f32 = 8.0;
/// How much of a blow turns it, and how much of that the ground takes away again if it throws the nose up.
const ROLLS: f32 = 0.55;
const SLAMS: f32 = 0.75;
/// How fast it may still be to stand up.
const STANDS: f32 = 3.0;
/// Without its feet below it, it tries this long to turn over.
const TURNS: f32 = 3.0;
/// So much of the weight is behind a wing that hits something, and so long it stays closed after that.
const LIGHT: f32 = 0.16;
const SHUTS: f32 = 1.6;
/// Between two blows that hurt.
const AGAIN: f32 = 1.0;

/// Points of a wing that a limp body drags over the ground: the wrist, the longest finger and the last one.
pub(crate) const TIPS: usize = 3;
pub(crate) type Tips = [[(f32, Vec3A); TIPS]; 2];

/// Where it touches the land. All of it is seen from the position of the dragon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Touch {
    pub at: Vec3,
    /// Out of what it touches. Zero if it touches nothing.
    pub out: Vec3,
    /// How fast that part slides along it, in metres per second.
    pub slides: Vec3,
}

/// What collisions do to a dragon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Crash {
    /// How long it still has no hold of itself, and how long that was at first. Less than 0 while it turns over.
    limp: f32,
    long: f32,
    tumbles: bool,
    /// How badly it obeys, from 0 to 1.
    pub(crate) daze: f32,
    /// How long each wing stays closed because it hit something.
    pub(crate) shut: [f32; 2],
    /// How long it is since the last blow, and how hard that was.
    since: f32,
    last: f32,
    /// The hardest blow of this tick that counts, in units. A body that bounces doesn't hurt itself in each tick.
    pub blow: f32,
}

impl Crash {
    /// Whether it has no hold of itself.
    pub fn tumbles(&self) -> bool {
        self.tumbles
    }

    /// How much hold of its muscles it has, from 0 to 1.
    pub(crate) fn tone(&self) -> f32 {
        if self.tumbles { smoothstep(0.55, 0.0, self.limp / self.long.max(0.01)) } else { 1.0 }
    }

    /// Lets a tick pass.
    pub(crate) fn pass(&mut self, pace: f32, dt: f32) {
        let quick = dt / pace;
        self.blow = 0.0;
        self.since += quick;
        self.daze = (self.daze - quick / DAZED).max(0.0);
        self.shut = self.shut.map(|left| (left - quick).max(0.0));
    }

    /// Remembers a blow, if it isn't a part of the last one.
    fn counts(&mut self, hard: f32) {
        if self.since > AGAIN || hard > 1.2 * self.last {
            (self.since, self.last) = (0.0, hard);
            self.blow = self.blow.max(hard);
        }
    }
}

/// A part of the body that hits something.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Blow {
    pub body: usize,
    pub at: Vec3A,
    pub out: Vec3A,
    /// Metres per second.
    pub into: f32,
}

/// The velocity after a hit. `into` is how fast it was in the way that is not free, in metres per second.
pub(crate) fn bounced(velocity: Vec3, out: Vec3, into: f32, unit: f32, tumbles: f32) -> Vec3 {
    let hard = smoothstep(GRAZES, tumbles, into / unit);
    let slide = velocity + out * into;
    let loses = (lerp(RUBS[0], RUBS[1], hard) * into / slide.length().max(0.1)).min(lerp(0.5, 0.8, hard));
    let fast = into / unit;
    let back = lerp(BOUNCE[0], BOUNCE[1], smoothstep(0.3, 0.8, out.y));
    slide * (1.0 - loses) + out * (back * unit * fast * fast / (fast * fast + HALF * HALF))
}

/// How long a blow leaves it without hold of itself.
fn limps(hard: f32, tumbles: f32) -> f32 {
    // Somebody may tune it beyond the worst crash there is.
    lerp(LIMP[0], LIMP[1], smoothstep(tumbles, WORST.max(tumbles), hard))
}

impl Dragon {
    /// How fast a blow at a place turns the body that gets this change of its velocity from it.
    fn whirls(&self, anatomy: &Anatomy, places: &Places, at: Vec3A, changed: Vec3) -> Vec3 {
        let middle = (places.at[PELVIS] + places.at[NECK]) * 0.5;
        Vec3::from((at - middle).cross(changed.into())) * ROLLS / (SPREAD * anatomy.size * anatomy.size)
    }

    /// Its trunk got another velocity all at once, and the rest of its body still flies on as before.
    pub(crate) fn whips(&mut self, anatomy: &Anatomy, places: &Places, changed: Vec3, most: f32) {
        let nose = places.point(SKULL, (MOUTH - ROOT) * anatomy.size - anatomy.hinges[SKULL].at);
        let least = (0.6 * anatomy.size).powi(2);
        let most = most / anatomy.pace;
        for i in NECK..BODIES {
            // All joints of a chain share the way of its end.
            let (end, share) = match i {
                NECK..HEAD => (nose, 0.45),
                HEAD..TAIL => (nose, 0.25),
                _ if i < WING[0] => (places.at[TAIL + 7], 0.40),
                _ => {
                    let wing = if i < WING[1] { WING[0] } else { WING[1] };
                    match i - wing {
                        ARM => continue,
                        HAND => (places.at[i] + (places.at[i] - places.at[wing]), 0.6),
                        _ => (places.at[wing + HAND], 0.8),
                    }
                }
            };
            let arm = end - places.at[i];
            let kick = -places.axis[i].dot(arm.cross(changed.into())) / arm.length_squared().max(least);
            self.rates[i] = (self.rates[i] + share * kick).clamp(-most, most);
        }
    }

    /// Something hits a part of the body, which gives way. `before` is how fast it flew until now. Gives how fast that
    /// turns the whole body, or nothing if it loses hold of itself.
    pub(crate) fn struck(&mut self, anatomy: &Anatomy, blow: &Blow, before: Vec3, tumbles: f32) -> Option<Vec3> {
        let (unit, pace) = (unit(anatomy), anatomy.pace);
        let out = Vec3::from(blow.out);
        self.touch = Touch { at: blow.at.into(), out, slides: before - out * before.dot(out) };
        let hard = blow.into / unit;
        if hard < 0.1 {
            return Some(Vec3::ZERO);
        }
        self.crash.counts(hard);
        let places = self.places(anatomy);
        let changed = self.velocity - before;
        self.whips(anatomy, &places, changed, lerp(3.0, 9.0, smoothstep(GRAZES, 2.0 * tumbles, hard)));
        // Neck and tail bend before they turn the trunk.
        let trunk = matches!(blow.body, PELVIS..=CHEST);
        let mut whirl = self.whirls(anatomy, &places, blow.at, changed) * if trunk { 1.0 } else { 0.4 };
        // The ground throws its nose up, but then its belly slams down behind that. Over its head it can still go.
        let right = self.turn * Vec3::X;
        whirl -= right * (whirl.dot(right).max(0.0) * SLAMS * smoothstep(0.4, 0.8, out.y));
        if hard < tumbles {
            self.crash.daze = self.crash.daze.max(smoothstep(0.8 * GRAZES, tumbles, hard));
            return Some(whirl);
        }
        self.falls(anatomy, limps(hard, tumbles));
        self.spin = (self.spin + whirl).clamp_length_max(WHIRLS / pace);
        // It turns around its middle, and not around the root of its tail.
        let flies = self.velocity;
        self.velocity -= Vec3::from(momentum(&anatomy.weights, &self.places(anatomy)).force) / anatomy.mass - flies;
        None
    }

    /// Loses hold of itself for so long, and of all that it holds.
    fn falls(&mut self, anatomy: &Anatomy, limps: f32) {
        let long = limps * anatomy.pace;
        let crash = &mut self.crash;
        if !crash.tumbles || long > crash.limp {
            (crash.limp, crash.long) = (long, long);
        }
        (crash.tumbles, crash.daze) = (true, 0.0);
        (self.soar, self.tread) = (None, None);
        for limb in [Limb::Right, Limb::Left, Limb::Jaws] {
            self.grasp.free(limb);
        }
    }

    /// Wings that hit a trunk or a rock snap shut, and turn the body a little. Gives how fast.
    pub(crate) fn clips(&mut self, anatomy: &Anatomy, around: &impl Around) -> Vec3 {
        let (unit, pace) = (unit(anatomy), anatomy.pace);
        let places = self.places(anatomy);
        let mut whirl = Vec3::ZERO;
        for side in 0..2 {
            if self.crash.shut[side] > 0.0 || self.open[side] < 0.3 {
                continue;
            }
            let ends = outline(self, anatomy, &places, side);
            let shoulder = places.at[WING[side]];
            let Some((at, out)) = self.catches_on(anatomy, around, [shoulder, ends[0], ends[1]]) else { continue };
            let into = -self.velocity.dot(out);
            if into < 0.8 * unit {
                continue;
            }
            let changed = out * (LIGHT * into);
            whirl += self.whirls(anatomy, &places, at, changed);
            self.velocity += changed;
            self.crash.shut[side] = SHUTS;
            // It sweeps back and up around the shoulder.
            let arm = at - shoulder;
            for i in [WING[side], WING[side] + 1] {
                let kick = places.axis[i].dot(arm.cross((out * into).into())) / arm.length_squared().max(1e-3);
                self.rates[i] = (self.rates[i] + 0.6 * kick).clamp(-7.0 / pace, 7.0 / pace);
            }
            self.hit = self.hit.max(0.5 * into);
            self.touch = Touch { at: at.into(), out, slides: self.velocity - out * self.velocity.dot(out) };
        }
        whirl
    }

    /// Where the front edge of a wing is in a wall or a trunk, and the way out of that. Goes from the shoulder to the
    /// wrist and on to the longest finger, in steps that no trunk fits between.
    fn catches_on(&self, anatomy: &Anatomy, around: &impl Around, edge: [Vec3A; 3]) -> Option<(Vec3A, Vec3)> {
        // It gets there within this tick.
        let near = 0.05 * anatomy.size + 0.5 * TICK as f32 * self.velocity.length();
        let mut along = 1.2 * anatomy.size;
        for ends in edge.windows(2) {
            let (way, long) = ((ends[1] - ends[0]).normalize_or_zero(), ends[0].distance(ends[1]));
            while along < long {
                let at = ends[0] + way * along;
                // Whatever is farther away than a few metres is not there.
                let far = around.wall(self.position + at.as_dvec3());
                match far {
                    Some((far, out)) if far < near => return Some((at, out)),
                    Some((far, _)) => along += far.max(0.1 * anatomy.size),
                    None => along += 3.5,
                }
            }
            along -= long;
        }
        None
    }

    /// Slides along what it touches.
    pub(crate) fn scrapes(&mut self, out: Vec3, dt: f32) {
        let slide = self.velocity - out * self.velocity.dot(out);
        self.velocity -= slide.clamp_length_max(SCRAPES * GRAVITY * dt);
    }

    /// Goes on for one tick as a limp body.
    pub(crate) fn tumble(&mut self, anatomy: &Anatomy, around: &impl Around, goal: &Goal, tumbles: f32) {
        let dt = TICK as f32;
        let (unit, pace) = (unit(anatomy), anatomy.pace);
        self.since += dt;
        self.hit = 0.0;
        self.touch = Touch::default();
        self.crash.pass(pace, dt);
        self.crash.limp -= dt;
        let tone = self.crash.tone();
        let whirl = self.shaken(anatomy, dt);
        self.spin += whirl;

        let mut moment = self.look_around(anatomy, around);
        if moment.swims(anatomy) {
            self.plunges(anatomy, &moment);
            return;
        }
        moment.tips = self.tips(anatomy, around);
        // Its wings give way, and the air holds them less. They open again when it falls.
        let falls = self.above * anatomy.span > 5.0 * anatomy.size;
        let ease = |quick: f32| 1.0 - (-quick * dt / pace).exp();
        let opens = lerp(0.42, if falls { 0.9 } else { 0.25 }, tone);
        self.spread += (lerp(0.35, if falls { 1.0 } else { 0.3 }, tone) - self.spread) * ease(2.5);
        for side in 0..2 {
            self.open[side] += (opens - self.open[side]) * ease(2.0);
            self.elbow[side] += (opens - self.elbow[side]) * ease(1.7);
            self.give[side] -= self.give[side] * ease(2.0);
        }
        for i in 0..WILLS {
            self.will[i] += (CALM[i] - self.will[i]) * ease(2.0);
        }
        self.power -= self.power * ease(0.8);

        let steps = if anatomy.size > 0.6 { 4 } else { 8 };
        let still = Way { go: Vec3::ZERO, turn: 0.0 };
        for _ in 0..steps {
            self.substep(anatomy, goal, &still, &moment, dt / steps as f32);
            // What the ground does to a light wing would be too fast to see.
            for rate in &mut self.rates[SPINE..] {
                *rate = rate.clamp(-WHIPS / pace, WHIPS / pace);
            }
        }
        self.lands(anatomy, &moment, tumbles, dt);
        self.drapes(anatomy, &moment);
        let lies = self.touch.out != Vec3::ZERO && self.under.y > 0.7;
        let places = self.places(anatomy);
        if self.touch.out == Vec3::ZERO {
            self.touch = self.trails(anatomy, &places, &moment.tips);
        }
        self.legs.hang(anatomy, &places, self.position, lerp(0.5, 0.8, tone), dt);
        // Its legs lie on the ground too.
        for (leg, foot) in self.legs.feet.iter_mut().enumerate() {
            let (floor, up) = moment.bumps[usize::from(leg >= 2)];
            let off = (foot.at - self.position).as_vec3a();
            let deep = (floor - off.y) * up.y;
            if deep > 0.0 && deep < 2.0 * anatomy.size {
                foot.at += (up * deep).as_dvec3();
            }
        }
        self.bite(anatomy, dt);
        self.tire(goal, dt);

        if self.crash.limp > 0.0 {
            return;
        }
        let speed = self.velocity.length() / unit;
        let upright = (self.turn * Vec3::Y).y > 0.45;
        if !lies || speed > STANDS {
            // Its wings carry it again.
            self.crash = Crash { daze: 0.45, since: self.crash.since, last: self.crash.last, ..Crash::default() };
        } else if upright || self.crash.limp < -TURNS * pace {
            self.crash.tumbles = false;
            self.legs.release();
            self.legs.leap = 0.0;
            self.legs.crouch = 1.0;
            self.change(Mode::Ground);
        }
    }

    /// Falls or dives into the water, which takes it up.
    pub(crate) fn plunges(&mut self, anatomy: &Anatomy, moment: &Moment) {
        let into = -self.velocity.y;
        if self.mode == Mode::Air && into > 0.0 {
            self.hit = into;
            let at = Vec3::Y * moment.water.unwrap_or(0.0);
            self.touch = Touch { at, out: Vec3::Y, slides: self.velocity.with_y(0.0) };
            self.crash.counts(into / unit(anatomy));
        }
        self.crash.tumbles = false;
        self.change(Mode::Water);
    }

    /// The ground below the ends of its wings, from its position.
    fn tips(&self, anatomy: &Anatomy, around: &impl Around) -> Tips {
        let places = self.places(anatomy);
        [0, 1].map(|side| {
            ends(outline(self, anatomy, &places, side)).map(|end| {
                let floor = around.floor(self.position + end.as_dvec3() + DVec3::Y * f64::from(anatomy.size));
                ((floor.height - self.position.y) as f32, floor.up.into())
            })
        })
    }

    /// The ground catches a trunk that falls too fast for its springs, and that is a blow.
    fn lands(&mut self, anatomy: &Anatomy, moment: &Moment, tumbles: f32, dt: f32) {
        let (unit, size) = (unit(anatomy), anatomy.size);
        let places = self.places(anatomy);
        let before = self.velocity;
        let mut worst: Option<Blow> = None;
        for (i, bump) in anatomy.bumps.iter().enumerate().take(4) {
            let at = places.point(bump.body, bump.at);
            let (floor, up) = moment.bumps[i];
            let ground = ((floor - at.y) * up.y + bump.radius, up);
            let wall = moment.walls[i].map(|(far, out)| (bump.radius - far - at.dot(out), out));
            for (deep, out) in [Some(ground), wall].into_iter().flatten() {
                if deep <= -0.02 * size {
                    continue;
                }
                let into = -self.velocity.dot(out.into());
                if worst.is_none_or(|worst| into > worst.into) {
                    worst = Some(Blow { body: bump.body, at: at - out * bump.radius, out, into });
                }
                let soft = 0.3 * bump.radius;
                if i < 2 && deep > soft {
                    let out = Vec3::from(out);
                    self.position += (out * (deep - soft).min((2.0 * unit + into.max(0.0)) * dt)).as_dvec3();
                    if into > 0.0 {
                        self.velocity = bounced(self.velocity, out, into, unit, tumbles);
                    }
                }
            }
        }
        let Some(blow) = worst else { return };
        let out = Vec3::from(blow.out);
        self.hit = blow.into.max(0.0);
        self.touch = Touch { at: blow.at.into(), out, slides: before - out * before.dot(out) };
        let hard = blow.into / unit;
        if hard > GRAZES {
            self.crash.counts(hard);
            // Another crash takes its hold away again, but not for ever.
            if hard > tumbles {
                self.crash.limp = self.crash.limp.max(0.6 * limps(hard, tumbles) * anatomy.pace);
                self.crash.long = self.crash.long.max(self.crash.limp);
            }
        }
    }

    /// The tail bends where it meets the ground, and lies on that.
    pub(crate) fn drapes(&mut self, anatomy: &Anatomy, moment: &Moment) {
        for tube in anatomy.tubes.iter().filter(|tube| (TAIL..WING[0]).contains(&tube.body)) {
            let places = self.places(anatomy);
            let end = places.point(tube.body, tube.middle + tube.along * (0.5 * tube.length * tube.along.z.signum()));
            let near = if tube.body > anatomy.bumps[4].body { 5 } else { 4 };
            let (floor, up) = moment.bumps[near];
            let bump = &anatomy.bumps[near];
            let mut ground = places.point(bump.body, bump.at);
            ground.y = floor;
            let deep = (ground - end).dot(up) + tube.radius;
            if deep <= 0.0 || deep > 2.0 * anatomy.size {
                continue;
            }
            // All joints before it help, those with the longest arms the most.
            let arms: [f32; 8] = std::array::from_fn(|i| {
                let i = TAIL + i;
                if i <= tube.body { places.axis[i].cross(end - places.at[i]).dot(up) } else { 0.0 }
            });
            let all = arms.iter().map(|arm| arm * arm).sum::<f32>().max(0.01 * anatomy.size * anatomy.size);
            let into = -arms.iter().zip(&self.rates[TAIL..]).map(|(arm, rate)| arm * rate).sum::<f32>();
            for (i, arm) in arms.iter().enumerate() {
                let i = TAIL + i;
                self.angles[i] = (self.angles[i] + (arm * deep / all).clamp(-0.12, 0.12)).clamp(-0.8, 0.8);
                self.rates[i] += arm * into.max(0.0) / all;
            }
        }
    }

    /// Where a wing drags over the ground.
    fn trails(&self, anatomy: &Anatomy, places: &Places, tips: &Tips) -> Touch {
        for (side, floors) in tips.iter().enumerate() {
            for (at, &(floor, up)) in ends(outline(self, anatomy, places, side)).into_iter().zip(floors) {
                let deep = (floor - at.y) * up.y;
                if deep > -0.08 * anatomy.size && deep < 2.0 * anatomy.size {
                    let slides = self.velocity - Vec3::from(up) * self.velocity.dot(up.into());
                    return Touch { at: at.into(), out: up.into(), slides };
                }
            }
        }
        Touch::default()
    }

    /// Wings of a limp body lie and drag on the ground.
    pub(crate) fn drags(&self, anatomy: &Anatomy, places: &Places, tips: &Tips, pushes: &mut [Push; BODIES], dt: f32) {
        let quick = 0.16 / dt;
        for (side, floors) in tips.iter().enumerate() {
            let points = ends(outline(self, anatomy, places, side));
            for (i, (at, &(floor, up))) in points.into_iter().zip(floors).enumerate() {
                let deep = (floor - at.y) * up.y + 0.06 * anatomy.size;
                if deep <= 0.0 || deep > 3.0 * anatomy.size {
                    continue;
                }
                let body = WING[side] + if i == 0 { ARM } else { HAND };
                let mass = 0.2 * anatomy.weights[body].mass;
                let speed = places.speed(body, at);
                let into = -speed.dot(up);
                let press = (deep.min(0.3 * anatomy.size) * quick * quick + into * 1.2 * quick).max(0.0) * mass;
                let press = press.min(mass * GRAVITY * 40.0);
                let rub = ((speed + up * into) * (mass * quick)).clamp_length_max(press * 0.5);
                pushes[body].add(at, up * press - rub);
            }
        }
    }

    /// Muscles without hold: they only keep the joints from flapping, and pull it together at the end.
    pub(crate) fn slack(&mut self, anatomy: &Anatomy, goal: &Goal, places: &Places, dt: f32) -> [Drive; BODIES] {
        let tone = self.crash.tone();
        let aims = self.posture(anatomy, goal, places, dt);
        let falls = self.above * anatomy.span > 5.0 * anatomy.size;
        let mut drives = [Drive::Pull(0.0, 0.0); BODIES];
        for i in SPINE..BODIES {
            let (aim, loose, firm, calm) = match i {
                SPINE..NECK => (0.0, 2.6, 6.0, 0.7),
                NECK..HEAD => (aims[i], 1.0, 3.6, 0.45),
                HEAD..TAIL => (aims[i], 1.6, 5.0, 0.5),
                _ if i < WING[0] => (aims[i], 0.8, 2.4, 0.40),
                _ => {
                    // Held out to the air in a fall, or over its back.
                    let aim = [if falls { -0.1 } else { -0.35 }, if falls { 0.1 } else { 0.75 }, 0.0, -0.1][(i - WING[0]) % 4];
                    (aim, [1.1, 1.1, 2.4, 2.4][(i - WING[0]) % 4], 4.5, 0.55)
                }
            };
            let quick = lerp(loose, firm, tone) / anatomy.pace;
            let k = anatomy.inertia[i] * quick * quick;
            let d = anatomy.inertia[i] * 2.0 * calm * quick;
            drives[i] = Drive::Pull(k * (aim - self.angles[i] - dt * self.rates[i]) - d * self.rates[i], k * dt * dt + d * dt);
        }
        drives
    }
}

fn ends(outline: [Vec3A; 5]) -> [Vec3A; TIPS] {
    [outline[0], outline[1], outline[4]]
}
