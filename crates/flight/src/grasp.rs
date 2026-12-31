//! Catching things, carrying them and eating them, without a stop.
//!
//! A hunt is no state of its own. While the dragon flies or runs as always, its path bends until it meets
//! the prey, and a paw or the jaws get there in the same moment. Then the prey still has its own speed. The
//! leg swings back with it and pulls it along, as far as a spring lets it.
//!
//! Lengths are in sizes and times in the pace of the dragon, so all sizes hunt alike. Places of paws and
//! jaws are seen from the chest.

use dragon_core::glam::{DVec3, Mat3A, Quat, Vec2, Vec3, Vec3A};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

use crate::anatomy::{Anatomy, CHEST, GRAVITY, HEAD, MOUTH, NECK, ROOT, SKULL};
use crate::dragon::{Around, Dragon, Goal, Mode, STEADY};
use crate::legs::{Foot, level};
use crate::pilot::Steer;
use crate::pilot::{CRUISE, SLOW, unit};
use crate::pose::Pose;
use crate::tree::Places;

/// Where a paw meets its prey while the dragon flies over it, and where the jaws do.
const MEETS: Vec3 = Vec3::new(0.37, -1.80, -2.05);
const SNAPS: [f32; 2] = [3.8, 1.0];
/// Where a paw carries something, and where it holds it for the jaws to take.
const CARRIES: Vec3 = Vec3::new(0.40, -1.30, -1.15);
const OFFERS: Vec3 = Vec3::new(0.10, -1.05, -2.45);
/// The nose is a little up when a paw takes hold, in radians.
const NOSE: f32 = 0.10;
/// How long before that a paw and the jaws set out, and how long a paw needs to bring something to them.
const SWINGS: f32 = 2.1;
const STRIKES: f32 = 1.5;
const PASSES: f32 = 2.3;
/// How far from its middle a paw and the jaws can take hold of something, besides how thick that is.
const GRIPS: [f32; 2] = [0.34, 0.36];
/// The farthest and the nearest that jaws reach from where the neck begins.
const NECKS: [f32; 2] = [3.25, 1.0];
/// The fastest that the jaws move, in sizes in its pace.
const FLICKS: f32 = 9.0;
/// How fast it is when it comes round for another try, in units. The slower, the tighter it turns.
const ROUNDS: f32 = 5.6;
/// How hard it turns then, in weights, and how many sizes it flies until it leans over.
const TIGHT: f32 = 2.0;
const LEANS: f32 = 4.0;
/// How fast it is when it brakes for a steep way down, in units.
const BRAKED: f32 = 5.6;
/// The fastest that it flies when it takes something from the ground, in units.
const FAST: f32 = 11.5;
/// Seconds that its path is behind what it plans.
const LATE: f32 = 0.95;
/// How long it goes up after a catch.
const RISES: f32 = 5.0;
/// How long each bite takes, and swallowing.
const BITE: f32 = 1.7;
const GULP: f32 = 3.6;
/// How long its head swings for a toss, and how fast that is then, in units.
const TOSSES: f32 = 1.1;
const TOSSED: f32 = 3.4;
/// How long a lump needs to slide down the neck.
const SLIDES: f32 = 4.5;

/// How much the air slows down what flies through it, for each metre.
pub const AIR: f32 = 0.0025;

/// How fast a dragon tosses up what its jaws hold, so that it falls back into them if it flies straight on.
pub fn throw(anatomy: &Anatomy, velocity: Vec3) -> Vec3 {
    let up = TOSSED * unit(anatomy);
    let flies = 2.0 * up / GRAVITY;
    let level = velocity.with_y(0.0);
    // A little further ahead, because a neck stretches more easily than it draws back.
    let ahead = level.normalize_or_zero() * (0.3 * anatomy.size / flies);
    velocity + Vec3::Y * up + level * (0.5 * AIR * velocity.length().hypot(0.6 * up) * flies) + ahead
}

/// Something to catch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prey {
    /// The part to take hold of.
    pub at: DVec3,
    pub velocity: Vec3,
    /// Whether nothing holds it up.
    pub falls: bool,
    /// Metres from there to its skin.
    pub thick: f32,
    /// Kilograms.
    pub mass: f32,
    /// Out of the ground below it.
    pub ground: Vec3,
}

impl Prey {
    /// Where it will be, if it goes on like this.
    fn soon(&self, seconds: f32) -> DVec3 {
        if !self.falls {
            return self.at + (self.velocity * seconds).as_dvec3();
        }
        let steps = (seconds / 0.2).ceil().max(1.0);
        let dt = seconds / steps;
        let (mut off, mut velocity) = (Vec3::ZERO, self.velocity);
        for _ in 0..steps as usize {
            let faster = velocity * (-AIR * velocity.length()) - Vec3::Y * GRAVITY;
            off += (velocity + 0.5 * dt * faster) * dt;
            velocity += faster * dt;
        }
        self.at + off.as_dvec3()
    }

    /// The same for one that runs, on the land that is there.
    fn runs(&self, around: &impl Around, seconds: f32) -> DVec3 {
        let floor = |p: DVec3| around.floor(p + DVec3::Y * 4.0).height;
        let there = self.at + (self.velocity * seconds).with_y(0.0).as_dvec3();
        let most = 0.3 + 1.2 * f64::from(self.velocity.with_y(0.0).length() * seconds);
        there + DVec3::Y * (floor(there) - floor(self.at)).clamp(-most, most)
    }
}

/// What it catches and holds with. The numbers are those of the legs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Limb {
    Right,
    Left,
    Jaws,
}

impl Limb {
    pub const ALL: [Self; 3] = [Self::Right, Self::Left, Self::Jaws];
}

/// What a paw or the jaws are busy with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Job {
    #[default]
    Free,
    /// On its way to a place, where it will be in `left` seconds with a speed.
    Reach { to: Vec3, with: Vec3, left: f32 },
    /// Holds something since so many seconds, that weighs a share of the dragon.
    Hold { since: f32, share: f32 },
    /// Holds it, and brings it to the jaws.
    Offer { left: f32, share: f32 },
    /// Swings its head to toss it up, and lets go after so many seconds.
    Toss { left: f32, share: f32 },
}

impl Job {
    fn holds(&self) -> bool {
        matches!(self, Self::Hold { .. } | Self::Offer { .. } | Self::Toss { .. })
    }
}

/// What a dragon remembers of its hunt from tick to tick.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Grasp {
    /// Right paw, left paw and jaws.
    jobs: [Job; 3],
    /// From the paw or the jaws to the prey, one tick ago.
    gaps: [Option<Vec3>; 3],
    /// How far the toes are closed: -1 is spread and 1 a fist.
    pub grip: [f32; 2],
    /// How far the mouth is open for a bite.
    pub gape: f32,
    /// Where the jaws are and how fast they move, while they do something.
    jaws: Option<[Vec3; 2]>,
    /// How near it dares to get to the ground, from 0 to 1.
    pub(crate) dares: f32,
    /// Seconds that it still goes up after a catch, and until something that it tossed has fallen back.
    rises: f32,
    waits: f32,
    /// Seconds since it began to eat what is in its jaws, and how many bites that needs.
    meal: Option<(f32, u32)>,
    /// How far the last meal is down its throat, from 0 to 1.
    pub gulp: f32,
    /// Radians that the head is lifted to swallow, or tossed with each bite.
    nod: f32,
    /// To which side it turns while it comes round for another try: 1 is left and -1 right. It is half of that
    /// while it still flies away.
    round: Option<f32>,
    /// Seconds that it has looked for a way down, and whether it lands beside its prey instead.
    looks: f32,
    lands: bool,
    /// How much is in the way of a swoop, in sizes.
    shut: f32,
    /// The way that it flies to get to its prey. Its eyes look somewhere else.
    pub(crate) course: Option<Vec3>,
    /// Metres to its prey in a swoop. What lies behind that is no reason to pull up yet.
    pub(crate) ends: Option<f32>,
}

/// Whole ticks until something happens.
fn ticks(left: f32) -> f32 {
    (left / TICK as f32).round().max(1.0)
}

/// The speed-up that gets something to a place in `left` seconds with a certain speed, with the least effort.
/// In the last few ticks only the place counts.
fn arrive(from: Vec3, speed: Vec3, to: Vec3, with: Vec3, left: f32) -> Vec3 {
    let (n, dt) = (ticks(left), TICK as f32);
    if n < 4.0 {
        return (to - from - speed * (n * dt)) * (2.0 / (dt * dt * n * (n + 1.0)));
    }
    (to - from) * (6.0 / (left * left)) - (speed * 4.0 + with * 2.0) / left
}

/// How far something keeps the teeth apart, that weighs a share of the dragon.
fn apart(share: f32) -> f32 {
    (1.7 * share.cbrt()).min(0.85)
}

/// How much the land rises along a way over a place.
fn steep(around: &impl Around, at: DVec3, way: Vec3, size: f32) -> f32 {
    let floor = |far: f32| around.floor(at + (way * (far * size)).as_dvec3() + DVec3::Y * f64::from(4.0 * size)).height;
    ((floor(6.0) - floor(-6.0)) as f32 / (12.0 * size)).clamp(-0.5, 0.5)
}

/// The middle of the bite in the model at rest, behind the front teeth.
pub fn bitten() -> Vec3A {
    MOUTH + Vec3A::new(0.0, 0.02, 0.30)
}

/// The same from the position of the dragon.
fn mouth(anatomy: &Anatomy, places: &Places) -> Vec3A {
    places.point(SKULL, (bitten() - ROOT) * anatomy.size - anatomy.hinges[SKULL].at)
}

/// The point on the way from `a` to `b` that is closest to zero.
fn nearest(a: Vec3, b: Vec3) -> Vec3 {
    let way = b - a;
    a + way * (-a.dot(way) / way.length_squared().max(1e-9)).clamp(0.0, 1.0)
}

/// How it can get something.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub limb: Limb,
    /// Seconds until it has it.
    pub left: f32,
    /// How hard that is, where more than 1 is too hard.
    pub hard: f32,
    /// The way that it has to go now, and how fast in units. In the air, up and down count too.
    way: Vec3,
    fast: f32,
    /// How fast it has to step back, because the prey lies under its chest.
    back: f32,
}

impl Grasp {
    pub fn holds(&self, limb: Limb) -> bool {
        self.jobs[limb as usize].holds()
    }

    /// Whether it is about to take something.
    pub fn reaches(&self) -> bool {
        self.jobs.iter().any(|job| matches!(job, Job::Reach { .. }))
    }

    /// Whether it is close to the ground because of a hunt, and not to land.
    pub(crate) fn skims(&self) -> bool {
        self.reaches() || self.rises > 0.0
    }

    /// Whether what a paw offers can go to the jaws now.
    pub fn passes(&self) -> Option<Limb> {
        let ready = |limb: &Limb| matches!(self.jobs[*limb as usize], Job::Offer { left, .. } if left <= 0.0);
        [Limb::Right, Limb::Left].into_iter().find(ready)
    }

    /// Opens a paw or the jaws.
    pub fn free(&mut self, limb: Limb) {
        self.jobs[limb as usize] = Job::Free;
        if limb == Limb::Jaws {
            self.meal = None;
        }
    }

    /// Something gets into a paw or the jaws, that weighs a share of the dragon.
    pub fn take(&mut self, limb: Limb, share: f32) {
        self.jobs[limb as usize] = Job::Hold { since: 0.0, share };
    }

    /// The jaws have what a paw held.
    pub fn pass(&mut self, from: Limb) {
        if let Job::Offer { share, .. } = self.jobs[from as usize] {
            self.jobs[from as usize] = Job::Free;
            self.jobs[Limb::Jaws as usize] = Job::Hold { since: 0.0, share };
        }
    }

    /// Eats what is in the jaws, or brings what a paw holds there.
    pub fn eat(&mut self, anatomy: &Anatomy) {
        if self.holds(Limb::Jaws) {
            if self.meal.is_none() {
                let share = if let Job::Hold { share, .. } = self.jobs[2] { share } else { 0.0 };
                // The more of it there is, the longer it chews.
                let bites = (share / 0.022).ceil().clamp(1.0, 5.0) as u32;
                self.meal = Some((0.0, bites));
            }
        } else if self.jobs[2] == Job::Free && !self.jobs.iter().any(|job| matches!(job, Job::Offer { .. })) {
            let paw = self.jobs[..2].iter_mut().find(|job| job.holds());
            if let Some((job, share)) = paw.and_then(|job| if let Job::Hold { share, .. } = *job { Some((job, share)) } else { None }) {
                *job = Job::Offer { left: PASSES * anatomy.pace, share };
            }
        }
    }

    /// Begins to toss up what is in its jaws, unless it already eats that.
    pub fn toss(&mut self, anatomy: &Anatomy) {
        if let Job::Hold { share, .. } = self.jobs[2]
            && self.meal.is_none()
        {
            self.jobs[2] = Job::Toss { left: TOSSES * anatomy.pace, share };
        }
    }

    /// Whether what it tosses leaves its jaws now.
    pub fn tossed(&self) -> bool {
        matches!(self.jobs[2], Job::Toss { left, .. } if left <= 0.0)
    }

    /// Whether it is about to toss up what its jaws hold.
    pub fn tosses(&self) -> bool {
        matches!(self.jobs[2], Job::Toss { .. })
    }

    pub fn eats(&self) -> bool {
        self.meal.is_some()
    }

    /// How far what it eats is turned with its nose to the throat, and how much of it has slid in there, both
    /// from 0 to 1. Then it is gone.
    pub fn swallowed(&self, anatomy: &Anatomy) -> [f32; 2] {
        let Some((time, bites)) = self.meal else { return [0.0; 2] };
        let now = time / anatomy.pace / BITE;
        // Each bite after the first one pulls it in a little.
        let pulls = (1..bites).map(|i| smoothstep(0.10, 0.45, now - i as f32)).sum::<f32>() * 0.10;
        let slides = smoothstep(0.30, 0.72, (now - bites as f32) * BITE / GULP);
        [smoothstep(0.55, 1.35, now), if slides < 1.0 { lerp(pulls, 1.0, slides) } else { 1.0 }]
    }

    /// The end of a meal.
    pub fn done(&mut self) {
        self.free(Limb::Jaws);
        self.gulp = 1e-3;
    }

    /// Lets time pass for all that doesn't depend on where the dragon is.
    fn tick(&mut self, anatomy: &Anatomy, dt: f32) {
        self.waits = if self.tosses() {
            2.0 * TOSSED * anatomy.pace
        } else if self.jobs[2].holds() {
            0.0
        } else {
            (self.waits - dt).max(0.0)
        };
        let pace = anatomy.pace;
        let ease = |quick: f32| 1.0 - (-quick * dt / pace).exp();
        self.rises = (self.rises - dt).max(0.0);
        for job in &mut self.jobs {
            match job {
                Job::Reach { left, .. } | Job::Offer { left, .. } | Job::Toss { left, .. } => *left -= dt,
                Job::Hold { since, .. } => *since += dt,
                Job::Free => {}
            }
        }
        for (grip, job) in self.grip.iter_mut().zip(&self.jobs) {
            let (aim, quick) = match job {
                Job::Free => (0.0, 3.0),
                Job::Reach { left, .. } => (-1.0, if *left < 0.0 { 1.0 } else { 5.0 }),
                Job::Hold { .. } | Job::Offer { .. } | Job::Toss { .. } => (1.0, 16.0),
            };
            *grip += (aim - *grip) * ease(quick);
        }
        if self.gulp > 0.0 {
            self.gulp += dt / (SLIDES * pace);
            if self.gulp >= 1.0 {
                self.gulp = 0.0;
            }
        }

        // The mouth opens on its way, and snaps shut around the prey.
        let (mut gape, mut nod, mut quick) = (0.0, 0.0, 14.0);
        match self.jobs[2] {
            Job::Reach { left, .. } => {
                gape = smoothstep(1.3, 0.5, left / pace);
                quick = 7.0;
            }
            Job::Hold { share, .. } => gape = apart(share),
            // Down first, and then up with it.
            Job::Toss { left, share } => {
                let t = 1.0 - left / (TOSSES * pace);
                gape = apart(share);
                nod = lerp(-0.35, 0.95, smoothstep(0.30, 0.55, t));
            }
            _ if self.jobs[..2].iter().any(|job| matches!(job, Job::Offer { left, .. } if *left < 0.9 * pace)) => gape = 0.75,
            _ => {}
        }
        if let Some((time, bites)) = &mut self.meal {
            let least = gape;
            *time += dt;
            let now = *time / pace;
            let chews = BITE * *bites as f32;
            if now < chews {
                let t = (now / BITE).fract();
                gape = least + 0.35 * smoothstep(0.05, 0.40, t) * smoothstep(0.66, 0.50, t);
                nod = 0.20 * smoothstep(0.10, 0.45, t) * smoothstep(0.95, 0.55, t);
            } else {
                let t = (now - chews) / GULP;
                gape = least * smoothstep(0.78, 0.60, t) + 0.45 * smoothstep(0.10, 0.30, t) * smoothstep(0.75, 0.55, t);
                nod = 0.55 * smoothstep(0.0, 0.30, t) * smoothstep(1.0, 0.70, t);
                quick = 9.0;
            }
        }
        self.gape += (gape.min(1.0) - self.gape) * ease(quick);
        self.nod += (nod - self.nod) * ease(if nod.abs() > 0.6 { 9.0 } else { 6.0 });
    }

    /// Moves the aims of neck and head for a meal.
    pub(crate) fn nods(&self, aim: &mut [f32]) {
        aim[NECK] += 0.35 * self.nod;
        aim[NECK + 2] += 0.35 * self.nod;
        aim[HEAD] += 0.75 * self.nod;
        // Something large slides down better through a straight neck.
        let straight = smoothstep(0.02, 0.2, self.gulp) * smoothstep(0.9, 0.5, self.gulp);
        aim[HEAD] += 0.10 * straight;
    }
}

/// Where a paw or the jaws hold something, from the position of the dragon, and how they are turned.
fn holds(anatomy: &Anatomy, places: &Places, limb: Limb, foot: impl Fn(usize) -> Vec3) -> (Vec3, Quat) {
    match limb {
        Limb::Jaws => (mouth(anatomy, places).into(), Quat::from_mat3a(&places.turn[SKULL])),
        _ => (foot(limb as usize), Quat::from_mat3a(&places.turn[CHEST])),
    }
}

impl Pose {
    /// See [`Dragon::hold`].
    pub fn hold(&self, anatomy: &Anatomy, limb: Limb) -> (Vec3, Quat) {
        holds(anatomy, &self.places(anatomy), limb, |leg| self.feet[leg].at)
    }
}

impl Dragon {
    /// How fast its chest moves.
    fn pace_of(&self, places: &Places) -> Vec3 {
        places.speed(CHEST, places.at[CHEST]).into()
    }

    /// How it could get something from where it is now. There is none if it is out of the question.
    pub fn plan(&self, anatomy: &Anatomy, around: &impl Around, prey: &Prey) -> Option<Plan> {
        let places = self.places(anatomy);
        match self.mode {
            Mode::Air if prey.falls => self.snap(anatomy, &places, prey),
            Mode::Air => self.swoop(anatomy, &places, around, prey),
            Mode::Ground => self.strike(anatomy, &places, prey),
            Mode::Water => None,
        }
    }

    /// Towards something that falls, or was tossed, to snap it out of the air.
    fn snap(&self, anatomy: &Anatomy, places: &Places, prey: &Prey) -> Option<Plan> {
        if self.grasp.jobs[2].holds() {
            return None;
        }
        let (size, unit, pace) = (anatomy.size, unit(anatomy), anatomy.pace);
        let ahead = self.velocity.normalize_or(self.ahead());
        // The jaws are that far in front of the chest, and higher, because it comes from above.
        let chest = self.position + places.at[CHEST].as_dvec3() + ((ahead * SNAPS[0] + Vec3::Y * SNAPS[1]) * size).as_dvec3();
        // The moment at which it can be there with the least pull. The neck does a part of the way.
        let begun = if let Job::Reach { left, .. } = self.grasp.jobs[2] { Some(left) } else { None };
        let (from, step) = begun.map_or((0.12, 0.12), |left| ((left / pace - 0.4).max(0.01), 0.0125));
        let mut best = (f32::MAX, 0.0, Vec3::ZERO);
        for i in 0..60 {
            let left = (from + step * i as f32) * pace;
            let off = (prey.soon(left) - chest).as_vec3() - self.velocity * left;
            let far = off.length().max(1e-3);
            let pull = off * ((far - 0.3 * size).max(0.0) / far * 2.0 / left.max(0.6 * pace).powi(2));
            // Once the neck is on its way, only how close they get counts.
            let cost = if begun.is_some() { far } else { pull.length() / GRAVITY + 0.012 * i as f32 };
            if cost < best.0 {
                best = (cost, left, pull);
            }
        }
        let (_, left, pull) = best;
        // Its path lags behind what it wants.
        let speed = self.velocity + pull * left.min(1.6 * pace);
        let hard = pull.length() / (1.3 * GRAVITY) * smoothstep(0.0, 1.2 * pace, left);
        Some(Plan { limb: Limb::Jaws, left, hard, way: speed.normalize_or(ahead), fast: speed.length() / unit, back: 0.0 })
    }

    /// A path through the air that is level when it meets what is on the ground.
    fn swoop(&self, anatomy: &Anatomy, places: &Places, around: &impl Around, prey: &Prey) -> Option<Plan> {
        let (size, unit) = (anatomy.size, unit(anatomy));
        let chest = self.position + places.at[CHEST].as_dvec3();
        let flat = self.velocity.with_y(0.0);
        let speed = flat.length().max(2.0 * unit);
        let ahead = flat.normalize_or(self.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
        let off = (prey.at - chest).as_vec3();
        // The paw on this side takes it, or the other one if that is full.
        let full = |side: usize| self.grasp.jobs[side].holds();
        let before = (0..2).find(|&side| matches!(self.grasp.jobs[side], Job::Reach { .. }));
        let side = before.unwrap_or(usize::from(off.dot(ahead.cross(Vec3::Y)) < 0.0));
        let side = if full(side) { 1 - side } else { side };
        if full(side) {
            return None;
        }
        let limb = [Limb::Right, Limb::Left][side];
        let meets = MEETS * Vec3::new([1.0, -1.0][side], 1.0, 1.0);
        let tilted = Quat::from_rotation_x(NOSE) * meets * size;
        // From the chest to where it takes hold, for a way that it flies.
        let hold = |ahead: Vec3| ahead.cross(Vec3::Y) * tilted.x + Vec3::Y * tilted.y - ahead * tilted.z;

        // Both move, so it looks a few times where they meet.
        let (mut left, mut way) = (0.0, ahead);
        let mut to = off - hold(way);
        for _ in 0..4 {
            to = (prey.runs(around, left) - chest).as_vec3() - hold(way);
            let far = to.with_y(0.0);
            way = if far.dot(ahead) > 0.0 { far.normalize_or(ahead) } else { ahead };
            left = far.length() / speed;
        }
        let flat = to.with_y(0.0);
        let far = (flat.length() / size).max(0.05);
        let fast = speed / unit;
        let turn = ahead.cross(flat).y.atan2(ahead.dot(flat));

        // Down a straight way, and then a bend that ends along the ground.
        let holds = lerp(1.5, 4.5, smoothstep(8.5, 14.0, fast));
        let along = steep(around, prey.runs(around, left), way, size) + 0.03;
        let high = along * far - to.y / size;
        // It gets faster on its way down.
        let quick = fast * fast + 0.8 * high.max(0.0);
        let least = 2.0 * high.abs() * quick / (far * far);
        let pull = least.max(0.6 * holds);
        let down = (far - (far * far - 2.0 * high.abs() * quick / pull).max(0.0).sqrt()) * pull / quick * high.signum();
        let bend = down.abs() * quick / pull;
        // Its path lags behind what it wants, so it asks for the slope that it needs a moment later.
        let late = LATE * fast;
        let slope = if far > bend + late {
            along - down
        } else {
            // From here on it corrects its way until it is there.
            let now = self.velocity.y / speed;
            let far = far.max(1.2 * late);
            let curve = 6.0 * to.y / size / (far * far) - (4.0 * now + 2.0 * along) / far;
            now + curve.clamp(-1.2 / quick, holds / quick) * late
        };

        // How hard its wings have to pull for that, and how tightly it has to turn.
        let turns = fast * fast * 2.0 * turn.sin().abs() / far / 1.7;
        // The last bit is up to the paw.
        let near = smoothstep(0.0, 0.5 * SWINGS * anatomy.pace, left);
        let past = f32::from(flat.dot(ahead) < 0.0) * 2.0;
        let hard = ((least / holds).max(turns) * near)
            .max(past)
            .max(smoothstep(0.9, 1.4, turn.abs()) * 2.0)
            .max((down.abs() - 1.3).max(0.0) * 4.0);
        // It takes a while to lean over, so the closer it is, the more it leans. The last bit is up to the paw.
        let soon = left / anatomy.pace;
        let turn = (turn * (6.0 / soon.max(0.1)).clamp(1.6, 3.0) * smoothstep(0.2, 1.8, soon)).clamp(-1.3, 1.3);
        let way = (Quat::from_rotation_y(turn) * ahead + Vec3::Y * slope).normalize();
        Some(Plan { limb, left, hard, way, fast: (speed / unit).clamp(CRUISE, FAST), back: 0.0 })
    }

    /// How much land and trees are in the way of a swoop over a place, in sizes. It is 0 for a free way.
    fn shut(&self, anatomy: &Anatomy, around: &impl Around, at: DVec3, way: Vec3) -> f32 {
        let size = anatomy.size;
        let slope = steep(around, at, way, size).clamp(-0.35, 0.35);
        let mut worst = 0.0f32;
        for far in [-38.0f32, -30.0, -23.0, -17.0, -12.0, -7.0, 6.0, 12.0, 20.0, 30.0] {
            let p = at + (way * (far * size)).as_dvec3() + DVec3::Y * f64::from(30.0 * size);
            let floor = around.floor(p).height.max(around.water(p).unwrap_or(f64::MIN));
            let top = around.tree(p, 4.0 + 1.5 * size).map_or(floor, |top| top.max(floor));
            // A straight way down or up, and a bend before and after it.
            let bent = 0.012 * far * far;
            let free = slope * far + bent.min(0.7 * far.abs() - 8.0f32.min(0.35 * far.abs()));
            worst = worst.max(((top - at.y) as f32 / size - free - 0.6) / (1.0 + 0.05 * far.abs()));
        }
        worst
    }

    /// Which way to fly to get into a place from which it can swoop, and how much is in the way of that swoop.
    /// It flies on for a bit if it has to, and then comes round in one turn that ends towards its prey, with
    /// room left for the way down. Meanwhile it trades speed for height, because slower turns are tighter.
    fn around(&mut self, anatomy: &Anatomy, around: &impl Around, prey: &Prey) -> (Vec3, f32) {
        let (size, pace) = (anatomy.size, anatomy.pace);
        let chest = self.position + self.places(anatomy).at[CHEST].as_dvec3();
        let flat = self.velocity.with_y(0.0);
        let ahead = flat.normalize_or(self.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
        let left = Vec3::Y.cross(ahead);
        let high = (chest.y - prey.at.y) as f32 / size;
        let speed = self.velocity.length() / unit(anatomy);
        // All lengths are in sizes.
        let round = (0.5 * (speed + ROUNDS)).powi(2) / TIGHT;
        let room = 28.0 + 0.8 * high.clamp(4.0, 20.0);
        // Once it turns, it doesn't fly away again for a little more room.
        let needs = if self.grasp.round.is_some_and(|before| before.abs() == 1.0) { 0.6 * room } else { room };
        let mut best = (f32::MAX, 0.0, 0.0);
        for side in [1.0f32, -1.0] {
            for on in [0.0, 12.0, 25.0, 45.0, 70.0, 100.0] {
                // It has to lean over first.
                let leans = if on == 0.0 { (self.leans() * side).clamp(0.0, 1.0) } else { 0.0 };
                let begins = on + LEANS * (1.0 - leans);
                let (mut turn, mut rest, mut soon, mut at) = (0.0, 0.0, 0.0, prey.at);
                for _ in 0..3 {
                    at = prey.runs(around, soon);
                    let to = (at - chest).as_vec3() / size;
                    // From the middle of its turn.
                    let to = Vec2::new(to.dot(ahead) - begins, to.dot(left) * side - round);
                    rest = (to.length_squared() - round * round).max(0.0).sqrt();
                    turn = (to.to_angle() + round.atan2(rest)).rem_euclid(TAU);
                    soon = ((begins + turn * round + rest) / ROUNDS * pace).min(6.0);
                }
                let way = Quat::from_rotation_y(turn * side) * ahead;
                let shut = self.shut(anatomy, around, at, way);
                let again = if self.grasp.round.is_some_and(|before| before * side < 0.0) { 14.0 } else { 0.0 };
                let cost = begins + turn * round + rest + 40.0 * shut.min(2.5) + 5.0 * (needs - rest).max(0.0) + again;
                if cost < best.0 {
                    let turn = if on == 0.0 { side * (1.5 * turn).min(1.5) } else { 0.0 };
                    best = (cost, turn, shut);
                }
            }
        }
        let (_, turn, shut) = best;
        self.grasp.round = Some(if turn == 0.0 { self.grasp.round.unwrap_or(0.0).clamp(-0.5, 0.5) } else { turn.signum() });
        let turn = if self.veer != 0.0 { self.veer * (self.veer * turn).max(1.2) } else { turn };
        // Up there, no tree is in its way.
        let (mut heading, mut p, mut needs) = (ahead, chest, f32::MIN);
        for step in 1..=6 {
            let step = 3.0 * step as f32;
            heading = Quat::from_rotation_y(turn.clamp(-step / round, step / round)) * heading;
            p += (heading * (step * size)).as_dvec3();
            let floor = around.floor(p + DVec3::Y * f64::from(30.0 * size)).height;
            let top = around.tree(p, 4.0 + 1.5 * size).map_or(floor, |top| top.max(floor));
            let far = (p - chest).as_vec3().with_y(0.0).length() / size;
            needs = needs.max(((top - chest.y) as f32 / size + 4.5) / far.max(8.0));
        }
        let climb = (0.035 * (6.0 - high) + 0.09 * (speed - ROUNDS - 0.5).max(0.0)).clamp(-0.22, 0.45);
        let climb = climb.max(needs.min(0.8));
        ((Quat::from_rotation_y(turn) * ahead + Vec3::Y * climb).normalize(), shut)
    }

    /// A few steps, and then the neck darts out. What falls, it takes out of the air.
    fn strike(&self, anatomy: &Anatomy, places: &Places, prey: &Prey) -> Option<Plan> {
        if self.grasp.jobs[2].holds() {
            return None;
        }
        let (size, pace) = (anatomy.size, anatomy.pace);
        let neck = self.position + places.at[NECK].as_dvec3();
        let ahead = Vec3::from(level(places.turn[CHEST]).z_axis * -1.0);
        // The moment at which it comes down past the head.
        let high = (neck.y - prey.at.y) as f32 + 0.9 * size;
        let falls = prey.velocity.y * prey.velocity.y - 2.0 * GRAVITY * high;
        let time = (prey.falls && falls > 0.0).then(|| (prey.velocity.y + falls.sqrt()) / GRAVITY).filter(|time| *time > 0.0);
        // It cuts off the way of one that runs.
        let away = (prey.at - neck).as_vec3().with_y(0.0).length();
        let ahead_of = (away / (3.2 * unit(anatomy))).min(2.5) * smoothstep(5.0, 12.0, away / size);
        let off = (prey.soon(time.unwrap_or(ahead_of)) - neck).as_vec3();
        let flat = off.with_y(0.0);
        let way = flat.normalize_or(ahead);
        let angle = ahead.cross(way).y.atan2(ahead.dot(way)).abs();
        let closing = (self.velocity - prey.velocity).with_y(0.0).dot(way);
        // As far ahead as the neck reaches with some ease.
        let deep = (off.y / size).abs().min(2.9);
        let reach = (NECKS[0] * NECKS[0] - deep * deep).sqrt() * size;
        let far = flat.length() - 0.80 * reach;
        let least = 0.75 * STRIKES * pace;
        // Nobody can bite what lies under its own chest.
        let along = ahead.dot(off) / size;
        let begun = matches!(self.grasp.jobs[2], Job::Reach { .. });
        let under = !begun && along < 0.7 && along > -3.0 && ahead.cross(flat).length() < 1.4 * size;
        let back = if under { (1.3 - along).clamp(0.3, 1.0) } else { 0.0 };
        let hard = (flat.length() / (14.0 * size)).max(smoothstep(0.8, 1.5, angle) * 2.0).max((off.y / size).abs() / 3.4);
        let hard = if under { 2.0 } else { hard };
        if let Some(time) = time {
            let hard = hard.max(far.max(0.0) / size / (0.5 + 1.2 * time / pace));
            let fast = far.max(0.0) / (time.max(0.4 * pace) * unit(anatomy));
            return Some(Plan { limb: Limb::Jaws, left: time, hard, way, fast: fast.clamp(0.0, 3.0), back });
        }
        let left = if far <= 0.0 { least } else { far / closing.max(0.35 * unit(anatomy)) };
        // Whoever is close enough only turns to it.
        let fast = (0.8 * far / size).clamp(lerp(0.02, 0.10, smoothstep(0.2, 0.4, angle)), 3.6);
        let hard = if prey.falls { 2.0 } else { hard };
        Some(Plan { limb: Limb::Jaws, left: left.max(least), hard, way, fast, back })
    }

    /// Bends the wish of the player towards the prey, and sends out a paw or the jaws in time. Call it in each
    /// tick before the dragon moves. Without prey it ends what it began.
    pub fn hunt(&mut self, anatomy: &Anatomy, around: &impl Around, prey: Option<&Prey>, goal: &mut Goal) {
        let dt = TICK as f32;
        let (unit, pace, size) = (unit(anatomy), anatomy.pace, anatomy.size);
        self.grasp.tick(anatomy, dt);
        (self.grasp.course, self.grasp.ends) = (None, None);
        let ease = |quick: f32| 1.0 - (-quick * dt / pace).exp();
        let plan = prey.and_then(|prey| self.plan(anatomy, around, prey).map(|plan| (prey, plan)));
        let near = plan.filter(|(_, plan)| self.mode == Mode::Air && plan.limb != Limb::Jaws && self.grasp.round.is_none());
        let dares = near.map_or(0.0, |(_, plan)| smoothstep(9.0, 5.0, plan.left / pace));
        self.grasp.dares += (dares - self.grasp.dares) * ease(if dares > self.grasp.dares { 4.0 } else { 0.6 });
        for (i, job) in self.grasp.jobs.iter_mut().enumerate() {
            // Too late, or something else is nearer now.
            let still = plan.is_some_and(|(_, plan)| plan.limb as usize == i);
            if matches!(job, Job::Reach { left, .. } if !still || *left < -0.25 * pace) {
                *job = Job::Free;
            }
        }
        if let Some((prey, plan)) = plan {
            self.go_for(anatomy, around, prey, &plan, goal);
        } else {
            self.grasp.gaps = [None; 3];
            (self.grasp.round, self.grasp.looks, self.grasp.lands, self.grasp.shut) = (None, 0.0, false, 0.0);
        }

        let level = self.velocity.with_y(0.0);
        if self.mode == Mode::Air
            && self.grasp.waits > 0.0
            && plan.is_none()
            && goal.slow < 0.5
            && goal.go.with_y(0.0).length() < level.length()
        {
            // What it tossed falls back to it if it doesn't slow down.
            goal.go = level + Vec3::Y * goal.go.y;
        }
        if self.mode == Mode::Air && self.grasp.rises > 0.0 && plan.is_none() && goal.slow < 0.5 {
            // Out of the swoop it goes up again, on the speed that it still has.
            let much = smoothstep(0.0, 0.5 * RISES * pace, self.grasp.rises);
            let speed = goal.go.length().max(0.9 * CRUISE * unit);
            let slope = goal.go.normalize_or_zero().y.asin();
            let level = goal.go.with_y(0.0).normalize_or(self.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
            let high = lerp(0.30, 0.05, smoothstep(5.0, 11.0, self.above * anatomy.span / size));
            let slope = slope.max(high * much);
            goal.go = (level * slope.cos() + Vec3::Y * slope.sin()) * speed;
            // Whoever had to brake for it beats its wings harder.
            let slow = smoothstep(8.0, 6.0, self.velocity.length() / unit);
            goal.effort = goal.effort.max(lerp(0.6, 1.0, slow) * much);
            goal.land = false;
        }
    }

    fn go_for(&mut self, anatomy: &Anatomy, around: &impl Around, prey: &Prey, plan: &Plan, goal: &mut Goal) {
        let (unit, pace) = (unit(anatomy), anatomy.pace);
        let places = self.places(anatomy);
        let limb = plan.limb as usize;
        let mut begun = matches!(self.grasp.jobs[limb], Job::Reach { .. });
        if begun && self.mode == Mode::Air && !prey.falls && plan.hard > 2.0 && plan.left > 0.5 * pace {
            // Missed.
            self.grasp.jobs[limb] = Job::Free;
            begun = false;
        }
        goal.look = (prey.at - self.position - mouth(anatomy, &places).as_dvec3()).as_vec3().normalize_or(goal.look);
        if self.mode == Mode::Air {
            let speed = self.velocity.length() / unit;
            // It sees the ground too, and dares to get as low as it has to.
            let off = (prey.at - self.position).as_vec3().with_y(0.0);
            let slow = speed < 4.5 && self.above * anatomy.span < 9.0 * anatomy.size;
            if self.grasp.lands && (slow || off.length() < 24.0 * anatomy.size) {
                let aim = off.normalize_or(self.ahead());
                let look = goal.look;
                *goal = Steer { aim, up: -1.0, ..Steer::default() }.goal(self, anatomy);
                goal.look = look;
                return;
            }
            let round = self.grasp.round.is_some();
            // Close to it, a hard try is better than another round.
            let mut misses = plan.hard > if round { 0.75 } else { lerp(2.6, 1.25, smoothstep(1.2, 4.5, plan.left / pace)) };
            if misses && prey.falls {
                return;
            }
            if !misses && !prey.falls && plan.left > 2.5 * pace {
                // Something may be in the way, so that it could never get down in time.
                let at = prey.runs(around, plan.left);
                let way = (at - self.position).as_vec3().with_y(0.0).normalize_or_zero();
                // The prey turns this way and that, so it takes a moment to change its mind, and from far away it
                // is too early to tell.
                let shut = self.shut(anatomy, around, at, way).min(3.0) * smoothstep(12.0, 8.0, plan.left / pace);
                self.grasp.shut += (shut - self.grasp.shut) * (1.0 - (-1.2 * TICK as f32 / pace).exp());
                misses = self.grasp.shut > if round { 0.6 } else { 1.4 };
            }
            misses &= !begun;
            let way = if misses {
                let (way, shut) = self.around(anatomy, around, prey);
                self.grasp.looks += TICK as f32;
                // Between trees and rocks there is no way down and up again. It lands there, and runs.
                let looks = self.grasp.looks / pace;
                self.grasp.lands |=
                    slow && (self.hit > 2.0 || shut > 0.4) || shut > 0.8 && looks > 2.0 || shut > 0.3 && looks > 25.0 || looks > 70.0;
                if self.grasp.lands {
                    // Straight there, and high enough.
                    let high = (self.position.y - prey.at.y) as f32 / anatomy.size;
                    (off.normalize_or(way) + Vec3::Y * (0.05 * (8.0 - high)).clamp(-0.4, 0.4)).normalize()
                } else {
                    way
                }
            } else {
                self.grasp.round = None;
                // What is behind it can wait until then.
                let meets = if prey.falls { prey.soon(plan.left) } else { prey.runs(around, plan.left) };
                let far = (meets - self.position).as_vec3().with_y(0.0).length();
                self.grasp.ends = Some(far + if prey.falls { 9.0 } else { 5.0 } * anatomy.size);
                if self.veer != 0.0 && plan.left > 4.0 * pace {
                    // Around what is too high to get over.
                    Quat::from_rotation_y(1.2 * self.veer) * plan.way
                } else {
                    plan.way
                }
            };
            self.grasp.course = Some(way);
            let slope = way.y.asin().max(self.escape);
            let flat = way.with_y(0.0).normalize_or_zero();
            // Wings that beat this low would hit the ground, so in the end it lives on its speed.
            let beats = if prey.falls { 1.0 } else { smoothstep(1.5, 3.5, plan.left / pace) };
            // Whoever comes in too steeply holds its wings across the path. Slower, it can bend that more tightly.
            let steep = smoothstep(0.45, 0.95, plan.hard) * smoothstep(2.0, 3.5, plan.left / pace);
            let fast = if prey.falls {
                plan.fast
            } else if misses {
                ROUNDS
            } else {
                let fast = lerp((speed - 1.5).max(SLOW), plan.fast.max((goal.go.length() / unit).min(FAST)), beats);
                lerp(fast, fast.min(BRAKED), steep)
            };
            goal.go = (flat * slope.cos() + Vec3::Y * slope.sin()) * (fast * unit);
            if slope < 0.0 {
                // From where it stands in the air it gets faster first, or it would only sink.
                goal.go.y *= lerp(1.0, (speed / fast).min(1.0), smoothstep(5.5, 3.5, speed));
            }
            let brakes = if prey.falls { 0.5 * smoothstep(0.5, 2.0, speed - fast) } else { 0.6 * smoothstep(FAST, FAST + 2.0, speed) };
            goal.slow = if misses { 0.0 } else { brakes.max(steep) };
            goal.land = false;
            goal.effort = goal.effort.max(STEADY) * if misses { 1.0 } else { beats * (1.0 - steep) };
        } else {
            // Close to it, it goes along with the prey. Whoever steers somewhere else does that.
            let wish = goal.go.with_y(0.0);
            if plan.back > 0.0 && wish.length() < 0.05 * unit {
                goal.back = plan.back * unit;
            } else if wish.length() < 0.05 * unit || wish.normalize().dot(plan.way.with_y(0.0).normalize_or_zero()) > 0.4 {
                let fastest = if self.reserve > 0.02 { 3.6 } else { 1.25 };
                // What falls comes to it.
                let along = if prey.falls { Vec3::ZERO } else { prey.velocity.with_y(0.0) / unit };
                let go = along + plan.way * plan.fast;
                goal.go = go.clamp_length_max(fastest) * unit;
                goal.effort = if go.length() > 1.3 { 1.0 } else { goal.effort };
            }
        }

        // The paw or the jaws set out when it is time, and correct their way until they are there.
        let (now, early) = match self.grasp.jobs[limb] {
            Job::Free => (None, if plan.limb == Limb::Jaws && self.mode == Mode::Ground { STRIKES } else { SWINGS }),
            Job::Reach { left, .. } => (Some(left), f32::MAX),
            _ => return,
        };
        if plan.hard > 1.0 && now.is_none() || plan.left > early * pace {
            return;
        }
        let left = match now {
            // On the ground the strike has a time of its own, and in the air the path decides.
            Some(left) if self.mode == Mode::Ground && !prey.falls => left,
            _ => plan.left,
        };
        let mut chest = self.pace_of(&places);
        if self.mode == Mode::Air {
            // At the end of its swoop it flies level.
            let rises = (plan.way.y / plan.way.with_y(0.0).length().max(0.2)) * chest.with_y(0.0).length();
            chest.y = lerp(chest.y, rises, 0.5);
        }
        if prey.falls {
            // By then it flies nearly as fast as it has to.
            chest += (plan.way * (plan.fast * unit) - self.velocity) * (0.4 * smoothstep(0.3, 1.5, left / pace));
        }
        let ahead = ticks(left) * TICK as f32;
        let to = (prey.soon(ahead) - self.position).as_vec3a() - places.at[CHEST] - Vec3A::from(chest * ahead);
        let falls = if prey.falls { Vec3::NEG_Y * (GRAVITY * ahead) } else { Vec3::ZERO };
        let back = places.turn[CHEST].transpose();
        let with = Vec3::from(back * Vec3A::from(prey.velocity + falls - chest));
        let most = 1.7 * anatomy.size / pace;
        let mut to = Vec3::from(back * to);
        if plan.limb == Limb::Jaws {
            let (within, off) = self.within(anatomy, &places, to);
            if off > if now.is_none() { 0.25 } else { 1.5 } * anatomy.size {
                self.grasp.jobs[limb] = Job::Free;
                return;
            }
            to = within;
        }
        self.grasp.jobs[limb] = Job::Reach { to, with: with.clamp_length_max(most), left };
    }

    /// The place closest to this one that the jaws can reach, and how far that is from it.
    fn within(&self, anatomy: &Anatomy, places: &Places, to: Vec3) -> (Vec3, f32) {
        let neck = Vec3::from(places.turn[CHEST].transpose() * (places.at[NECK] - places.at[CHEST]));
        let line = to - neck;
        let far = line.length().clamp(NECKS[1] * anatomy.size, NECKS[0] * anatomy.size);
        // A neck doesn't bend straight back.
        let way = line.normalize_or(Vec3::NEG_Z);
        let turn = way.dot(Vec3::NEG_Z).clamp(-1.0, 1.0).acos();
        let axis = Vec3::NEG_Z.cross(way).normalize_or(Vec3::X);
        let way = Quat::from_axis_angle(axis, turn.min(1.75)) * Vec3::NEG_Z;
        let within = neck + way * far;
        (within, within.distance(to))
    }

    /// Where the paw or the jaws hold something, from the position of the dragon, and how they are turned.
    pub fn hold(&self, anatomy: &Anatomy, limb: Limb) -> (Vec3, Quat) {
        holds(anatomy, &self.places(anatomy), limb, |leg| (self.legs.feet[leg].at - self.position).as_vec3())
    }

    /// Whether it got hold of the prey in the last tick, and how far from there the middle of the prey is. Call
    /// it after both have moved.
    pub fn catches(&mut self, anatomy: &Anatomy, prey: &Prey) -> Option<(Limb, Vec3)> {
        let places = self.places(anatomy);
        for limb in Limb::ALL {
            let i = limb as usize;
            let Job::Reach { left, .. } = self.grasp.jobs[i] else {
                self.grasp.gaps[i] = None;
                continue;
            };
            let at = self.hold(anatomy, limb).0;
            let gap = (prey.at - self.position).as_vec3() - at;
            let before = self.grasp.gaps[i].replace(gap).unwrap_or(gap);
            // They pass each other quickly, so the closest moment may be between two ticks.
            let closest = nearest(before, gap);
            let near = closest.length();
            let grips = GRIPS[usize::from(limb == Limb::Jaws)] * anatomy.size + prey.thick;
            // Not before it is as close as it gets.
            if near > grips || (gap.length() < before.length() && left > -0.15 * anatomy.pace && near > 0.2 * grips) {
                continue;
            }
            let share = prey.mass / anatomy.mass;
            self.grasp.jobs[i] = Job::Hold { since: 0.0, share };
            self.grasp.gaps = [None; 3];
            self.grasp.rises = if self.mode == Mode::Air { RISES * anatomy.pace } else { 0.0 };
            // From now on it goes with the prey, and pulls it along.
            let moves = prey.velocity - self.pace_of(&places);
            let moves = Vec3::from(places.turn[CHEST].transpose() * Vec3A::from(moves));
            if limb == Limb::Jaws {
                self.grasp.jaws = self.grasp.jaws.map(|[at, _]| [at, moves.clamp_length_max(3.0 * anatomy.size / anatomy.pace)]);
            } else {
                self.legs.feet[i].drift = moves;
            }
            return Some((limb, closest));
        }
        None
    }

    /// Moves the front paws that have a job from where they were `before`, instead of letting them hang.
    pub(crate) fn paws(&mut self, anatomy: &Anatomy, places: &Places, before: &[Foot; 2], dt: f32) {
        let (size, pace) = (anatomy.size, anatomy.pace);
        for leg in 0..2 {
            let side = Vec3::new([1.0, -1.0][leg], 1.0, 1.0);
            let foot = &before[leg];
            let other = self.grasp.jobs[1 - leg];
            let pull = match self.grasp.jobs[leg] {
                Job::Reach { to, with, left } => arrive(foot.local, foot.drift, to, with, left),
                Job::Offer { left, .. } if left > 0.0 => arrive(foot.local, foot.drift, OFFERS * side * size, Vec3::ZERO, left),
                Job::Offer { .. } => (OFFERS * side * size - foot.local) * (4.0 / pace).powi(2) - foot.drift * (8.0 / pace),
                // It gives way at first, and then holds what it has close to its chest.
                Job::Hold { since, .. } => {
                    let quick = lerp(1.7, 2.8, smoothstep(0.2, 2.0, since / pace)) / pace;
                    (CARRIES * side * size - foot.local) * (quick * quick) - foot.drift * (1.7 * quick)
                }
                // The free paw swings along with the one that reaches, and takes less of the way.
                Job::Free if matches!(other, Job::Reach { .. }) => {
                    let Job::Reach { to, left, .. } = other else { continue };
                    let quick = 3.4 / pace;
                    let aim = (to * Vec3::new(-0.9, 0.80, 0.92)).lerp(CARRIES * side * size, smoothstep(0.0, 1.6, left / pace) * 0.5);
                    (aim - foot.local) * (quick * quick) - foot.drift * (1.8 * quick)
                }
                Job::Free | Job::Toss { .. } => continue,
            };
            let foot = &mut self.legs.feet[leg];
            foot.drift = before[leg].drift + pull * dt;
            foot.local = before[leg].local + foot.drift * dt;
            // No longer than the leg.
            let hip = Vec3::from(anatomy.hips[leg] - anatomy.hinges[CHEST].at);
            let line = foot.local - hip;
            let longest = 0.98 * anatomy.reach[leg];
            if line.length() > longest {
                let way = line.normalize();
                foot.local = hip + way * longest;
                foot.drift -= way * foot.drift.dot(way).max(0.0);
            }
            foot.at = self.position + places.point(CHEST, foot.local.into()).as_dvec3();
        }
    }

    /// Bends neck and head so that the jaws are where they should be, after they moved as always.
    pub(crate) fn bite(&mut self, anatomy: &Anatomy, dt: f32) {
        let (size, pace) = (anatomy.size, anatomy.pace);
        let places = self.places(anatomy);
        let back = places.turn[CHEST].transpose();
        let seen = |p: Vec3A| Vec3::from(back * (p - places.at[CHEST]));
        let here = seen(mouth(anatomy, &places));
        let offered = (0..2).find_map(|leg| if let Job::Offer { left, .. } = self.grasp.jobs[leg] { Some((leg, left)) } else { None });
        // What it does by itself moves on, and what the jaws do comes on top.
        let [at, speed] = self.grasp.jaws.unwrap_or_else(|| {
            let moves = (SKULL - 6..=SKULL).map(|i| places.axis[i].cross(mouth(anatomy, &places) - places.at[i]) * self.rates[i]);
            [here, Vec3::from(back * moves.sum::<Vec3A>())]
        });
        let pull = match (self.grasp.jobs[2], offered) {
            (Job::Reach { to, with, left }, _) if left > 0.0 => arrive(at, speed, to, with, left),
            (Job::Reach { .. }, _) => -speed * (4.0 / pace),
            (Job::Free, Some((leg, left))) => {
                let paw = self.legs.feet[leg];
                let to = OFFERS * Vec3::new([1.0, -1.0][leg], 1.0, 1.0) * size;
                if left > 0.0 {
                    arrive(at, speed, to.lerp(paw.local, smoothstep(0.6 * pace, 0.0, left)), Vec3::ZERO, left)
                } else {
                    (paw.local - at) * (6.0 / pace).powi(2) - speed * (12.0 / pace)
                }
            }
            // Whoever has caught something gives way a little. Then neck and head move as always again.
            (Job::Hold { since, .. }, _) if since < 0.5 * pace && self.grasp.jaws.is_some() => {
                (here - at) * (5.0 / pace).powi(2) - speed * (9.0 / pace)
            }
            _ => {
                self.grasp.jaws = None;
                return;
            }
        };
        let speed = (speed + pull * dt).clamp_length_max(FLICKS * size / pace);
        let at = self.within(anatomy, &places, at + speed * dt).0;
        self.grasp.jaws = Some([at, speed]);
        self.stretch(anatomy, at, dt);
    }

    /// Turns the joints of neck and head by the least that brings the jaws to a place.
    fn stretch(&mut self, anatomy: &Anatomy, to: Vec3, dt: f32) {
        let before = self.angles;
        for _ in 0..4 {
            let places = self.places(anatomy);
            let at = mouth(anatomy, &places);
            let miss = places.point(CHEST, to.into()) - at;
            let arms: [Vec3A; 6] = std::array::from_fn(|i| places.axis[NECK + i].cross(at - places.at[NECK + i]));
            let soft = (0.12 * anatomy.size).powi(2);
            let mut sum = Mat3A::from_diagonal(Vec3::splat(soft));
            for arm in arms {
                sum += Mat3A::from_cols(arm * arm.x, arm * arm.y, arm * arm.z);
            }
            let share = sum.inverse() * miss;
            for (i, arm) in arms.into_iter().enumerate() {
                let most = [1.15, 0.8, 1.15, 0.8, 1.1, 0.8][i];
                self.angles[NECK + i] = (self.angles[NECK + i] + arm.dot(share).clamp(-0.4, 0.4)).clamp(-most, most);
            }
        }
        // It doesn't get there faster than something alive.
        let most = 4.4 / anatomy.pace * dt;
        for i in NECK..=SKULL {
            let moved = (self.angles[i] - before[i]).clamp(-most, most);
            self.angles[i] = before[i] + moved;
            self.rates[i] = (self.rates[i] + moved / dt).clamp(-most / dt, most / dt);
        }
    }
}
