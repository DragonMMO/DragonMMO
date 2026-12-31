//! Catching things, carrying them and eating them, without a stop.
//!
//! In the air the player flies, and the dragon only opens its claws. A paw goes to what comes close enough, and
//! gets there in the same moment. Whoever passes right over something a little too high dips down to it, and is
//! back on its old way after that. On foot it runs to its prey, and its neck darts out.
//!
//! What it caught still has its own speed. The leg swings back with it and pulls it along, as far as a spring
//! lets it.
//!
//! Lengths are in sizes and times in the pace of the dragon, so all sizes hunt alike. Places of paws and
//! jaws are seen from the chest.

use dragon_core::glam::{DVec3, Mat3A, Quat, Vec3, Vec3A};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{Anatomy, CHEST, GRAVITY, HEAD, MOUTH, NECK, ROOT, SKULL};
use crate::dragon::{Around, Dragon, Goal, Mode};
use crate::legs::{Foot, level};
use crate::pilot::unit;
use crate::pose::Pose;
use crate::tree::Places;

/// Where an open claw waits for something, and where the jaws do while it flies.
const WAITS: Vec3 = Vec3::new(0.46, -1.70, -1.75);
const SNAPS: [f32; 2] = [3.8, 1.0];
/// How far ahead of its shoulder and below it a paw takes hold at best, while it flies over its prey.
const MEETS: [f32; 2] = [0.87, 1.59];
/// How far something may be behind that place and ahead of it, and how far to the side, so that a paw still
/// gets it.
const ALONG: [f32; 2] = [-1.4, 0.3];
const ASIDE: f32 = 1.5;
/// The farthest that it dips down to something, how long before that it begins, how long it takes to come back
/// up, and how hard it goes down and up, in weights.
const DIPS: f32 = 1.5;
/// How high its shoulders are when it lies on its belly, in sizes.
const BELLY: f32 = 0.75;
/// How far above its chest a paw still takes something, in sizes.
const HIGHEST: f32 = 0.9;
const EARLY: f32 = 3.4;
const BACK: f32 = 4.0;
const SOFT: f32 = 1.2;
/// Where a paw carries something, and where it holds it for the jaws to take.
const CARRIES: Vec3 = Vec3::new(0.40, -1.30, -1.15);
const OFFERS: Vec3 = Vec3::new(0.10, -1.05, -2.45);
/// How long before that a paw and the jaws set out in the air, how long a strike on the ground takes, and how
/// long a paw needs to bring something to the jaws.
const SWINGS: [f32; 2] = [1.3, 2.1];
const STRIKES: f32 = 1.5;
const PASSES: f32 = 2.3;
/// The hardest that a paw is pulled along, in weights.
const JERKS: f32 = 45.0;
/// How far from its middle a paw and the jaws can take hold of something, besides how thick that is.
const GRIPS: [f32; 2] = [0.34, 0.36];
/// The farthest and the nearest that jaws reach from where the neck begins.
const NECKS: [f32; 2] = [3.25, 1.0];
/// The fastest that the jaws move, in sizes in its pace.
const FLICKS: f32 = 9.0;
/// How long the first bite takes, which also turns the prey, how long each later one, and swallowing.
const TURNS: f32 = 2.1;
const BITE: f32 = 1.5;
const GULP: f32 = 3.6;
/// How far each later bite throws the prey in, as a share of its whole way.
const THROWS: f32 = 0.08;
/// How much of its swallowing is over when the lump begins to slide, which is when the jaws first close behind it.
const SINKS: f32 = 0.26;
/// How strong each bite is. No bite is like the one before.
const ODD: [f32; 5] = [1.0, 0.80, 1.10, 0.72, 0.95];
/// Radians that the way out of the throat points below the way of the skull. It runs in the middle between the jaws.
pub const SNOUT: f32 = 0.47;
/// How far behind the bite the throat begins, in sizes.
pub const THROAT: f32 = 0.80;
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
    /// Whether its claws are open to catch something.
    open: bool,
    /// The way from its position to another dragon that it is about to grab.
    #[serde(skip)]
    pub grabs: Option<Vec3>,
    /// How many sizes it is below the way that it flies, to get at something, and how fast that grows in its pace.
    dip: [f32; 2],
    /// Where its eyes go instead of where it flies.
    pub(crate) eyes: Option<Vec3>,
    /// Seconds until something that it tossed has fallen back.
    waits: f32,
    /// Seconds since it began to eat what is in its jaws, and how many bites that needs.
    meal: Option<(f32, u32)>,
    /// How far the last meal is down its throat, from 0 to 1.
    pub gulp: f32,
    /// Radians that the head is lifted to swallow, or tossed with each bite.
    nod: f32,
    /// How far it pushes its head ahead over the prey, and how far it tilts it to one side to bite, from -1 to 1.
    push: f32,
    tilt: f32,
}

/// Which bite it is at after so much of a meal, and how far that one is, from 0 to 1.
fn chewing(now: f32) -> (usize, f32) {
    if now < TURNS {
        return (0, now / TURNS);
    }
    let later = (now - TURNS) / BITE;
    (1 + later as usize, later.fract())
}

/// How long it chews with so many bites.
fn chews(bites: u32) -> f32 {
    TURNS + BITE * (bites - 1) as f32
}

/// Rises from 0 to 1 between the first two moments, and falls back between the last two.
fn swell(t: f32, [a, b, c, d]: [f32; 4]) -> f32 {
    smoothstep(a, b, t) * smoothstep(d, c, t)
}

/// Whole ticks until something happens.
fn ticks(left: f32) -> f32 {
    (left / TICK as f32).round().max(1.0)
}

/// The speed-up that gets something to a place in `left` seconds with a certain speed, with the least effort.
/// In the last few ticks only the place counts.
pub(crate) fn arrive(from: Vec3, speed: Vec3, to: Vec3, with: Vec3, left: f32) -> Vec3 {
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

/// The middle of the bite in the model at rest, behind the front teeth.
pub fn bitten() -> Vec3A {
    MOUTH + Vec3A::new(0.0, 0.02, 0.30)
}

/// The same from the position of the dragon.
pub(crate) fn mouth(anatomy: &Anatomy, places: &Places) -> Vec3A {
    places.point(SKULL, (bitten() - ROOT) * anatomy.size - anatomy.hinges[SKULL].at)
}

/// The point on the way from `a` to `b` that is closest to zero.
fn nearest(a: Vec3, b: Vec3) -> Vec3 {
    let way = b - a;
    a + way * (-a.dot(way) / way.length_squared().max(1e-9)).clamp(0.0, 1.0)
}

/// How it can get something on foot.
#[derive(Clone, Copy, Debug)]
struct Plan {
    /// Seconds until it has it.
    left: f32,
    /// How hard that is, where more than 1 is too hard.
    hard: f32,
    /// The way that it has to go now, and how fast in units.
    way: Vec3,
    fast: f32,
    /// How fast it has to step back, because the prey lies under its chest.
    back: f32,
}

/// How a paw or the jaws get something while the dragon only flies on.
#[derive(Clone, Copy, Debug)]
struct Pass {
    limb: Limb,
    /// Seconds until it is as close as it gets. Without `fast`, both move nearly alike, and it can take its time.
    left: f32,
    fast: bool,
    /// How many sizes away from the limb that is.
    miss: f32,
    /// How many sizes the prey is below the chest then, on the way that the dragon flies, and how many are the
    /// best for a paw.
    deep: f32,
    best: f32,
}

impl Pass {
    /// How many sizes it has to dip down for it.
    fn dips(&self) -> f32 {
        let far = self.deep - self.best;
        far.clamp(0.0, DIPS) * smoothstep(DIPS + 1.0, DIPS + 0.4, far) * smoothstep(ASIDE, 0.7 * ASIDE, self.miss)
    }
}

impl Grasp {
    pub fn holds(&self, limb: Limb) -> bool {
        self.jobs[limb as usize].holds()
    }

    /// Whether it is about to take something.
    pub fn reaches(&self) -> bool {
        self.jobs.iter().any(|job| matches!(job, Job::Reach { .. }))
    }

    /// Whether something that it tossed up is about to fall back to it.
    pub(crate) fn waits(&self) -> bool {
        self.waits > 0.0
    }

    /// Whether it is close to the ground to catch something, and not to land.
    pub(crate) fn skims(&self) -> bool {
        self.open || self.dip != [0.0; 2]
    }

    /// Whether a paw or the jaws are on their way to something, or it dips down for that.
    pub(crate) fn busy(&self) -> bool {
        self.reaches() || self.dip != [0.0; 2]
    }

    /// How many sizes it is below the way that it flies, and how fast it leaves that, in metres per second.
    pub fn dipped(&self) -> f32 {
        self.dip[0]
    }

    pub(crate) fn sinks(&self, anatomy: &Anatomy) -> f32 {
        self.dip[1] * anatomy.size / anatomy.pace
    }

    /// Goes on with a dip that should be so deep in `left` seconds, or comes back up.
    fn dips(&mut self, anatomy: &Anatomy, aim: Option<(f32, f32)>, dt: f32) {
        let dt = dt / anatomy.pace;
        let [at, speed] = self.dip;
        let (aim, left, calm) = aim.map_or((0.0, BACK, 5.0), |(aim, left)| (aim, (left / anatomy.pace).max(0.5), 4.0));
        let pull = ((aim - at) * (6.0 / (left * left)) - speed * (calm / left)).clamp(-SOFT, SOFT);
        let speed = speed + pull * dt;
        self.dip = [at + speed * dt, speed];
        if aim == 0.0 && self.dip.iter().all(|part| part.abs() < 1e-3) {
            self.dip = [0.0; 2];
        }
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
                // The more of it there is, the longer it chews. Even a small one is bitten twice.
                let bites = (share / 0.022).ceil().clamp(2.0, 5.0) as u32;
                self.meal = Some((0.0, bites));
            }
        } else if self.jobs[2] == Job::Free && !self.jobs.iter().any(|job| matches!(job, Job::Offer { .. })) {
            let paw = self.jobs[..2].iter_mut().find(|job| job.holds());
            if let Some((job, share)) = paw.and_then(|job| if let Job::Hold { share, .. } = *job { Some((job, share)) } else { None }) {
                *job = Job::Offer { left: PASSES * anatomy.pace, share };
            }
        }
    }

    /// Whether a front paw has something, and no time to walk on.
    pub(crate) fn carries(&self) -> bool {
        self.jobs[..2].iter().any(Job::holds)
    }

    /// Whether a paw has something that its jaws have room for. It begins to bring it there if that is `sure`.
    pub(crate) fn hands_over(&mut self, anatomy: &Anatomy, sure: bool) -> bool {
        let brings = self.carries() && self.jobs[2] == Job::Free;
        if brings && sure {
            self.eat(anatomy);
        }
        brings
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
        let now = time / anatomy.pace;
        // It only moves while the jaws are open. Then the head pushes ahead over it.
        let (bite, t) = chewing(now.min(chews(bites) - 1e-3));
        let throws = THROWS * (bite as f32 - 1.0 + smoothstep(0.10, 0.42, t)).max(0.0);
        let sinks = (now - chews(bites)) / GULP;
        let slides = 0.45 * smoothstep(0.10, 0.32, sinks) + 0.55 * smoothstep(0.40, 0.64, sinks);
        [smoothstep(0.06 * TURNS, 0.52 * TURNS, now), if slides < 1.0 { lerp(throws, 1.0, slides) } else { 1.0 }]
    }

    /// The end of a meal.
    pub fn done(&mut self) {
        self.free(Limb::Jaws);
        self.gulp = self.gulp.max(1e-3);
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
        for job in &mut self.jobs {
            match job {
                Job::Reach { left, .. } | Job::Offer { left, .. } | Job::Toss { left, .. } => *left -= dt,
                Job::Hold { since, .. } => *since += dt,
                Job::Free => {}
            }
        }
        for (grip, job) in self.grip.iter_mut().zip(&self.jobs) {
            let (aim, quick) = match job {
                Job::Free if self.open => (-1.0, 5.0),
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
        let (mut push, mut tilt) = (0.0, 0.0);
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
            let chews = chews(*bites);
            if now < chews {
                let (bite, t) = chewing(now);
                let odd = ODD[bite % ODD.len()];
                // The jaws let go and open wide over it, snap shut deep into it, and press once more.
                let opens = swell(t, [0.03, 0.30, 0.37, 0.52]);
                let grinds = swell(t, [0.62, 0.71, 0.76, 0.86]);
                let shut = if bite == 0 && t < 0.33 { 1.0 } else { 0.68 };
                gape = lerp(shut * least, (least + 0.38 * odd).min(1.0), opens) + 0.10 * odd * grinds;
                quick = 18.0;
                // The head goes ahead with open jaws, and jerks back up with closed ones.
                push = odd * swell(t, [0.02, 0.28, 0.38, 0.52]);
                nod = odd * (0.36 * swell(t, [0.40, 0.54, 0.58, 0.95]) - 0.16 * push);
                tilt = odd * [1.0, -1.0][bite % 2] * swell(t, [0.30, 0.55, 0.78, 1.0]);
            } else {
                // Twice it throws its head ahead over the prey, and what is outside gets less each time.
                let t = (now - chews) / GULP;
                let pulls = [swell(t, [0.04, 0.16, 0.26, 0.34]), swell(t, [0.36, 0.48, 0.58, 0.68])];
                // The jaws stay open in between, or they would pinch what is left.
                let between = 0.24 * swell(t, [0.24, 0.32, 0.36, 0.46]);
                gape = 0.78 * least * smoothstep(0.66, 0.52, t) + 0.45 * pulls[0] + 0.38 * pulls[1] + between;
                push = 0.9 * pulls[0] + 0.7 * pulls[1];
                nod = 0.52 * smoothstep(0.0, 0.26, t) + 0.16 * (swell(t, [0.26, 0.36, 0.38, 0.46]) - pulls[1]);
                quick = 14.0;
                if t > SINKS && self.gulp == 0.0 {
                    self.gulp = 1e-3;
                }
            }
        } else if self.gulp > 0.0 && self.jobs[2] == Job::Free {
            // The neck works it down, the head sinks again, and the tongue looks for what is left.
            let works = swell(self.gulp, [0.20, 0.40, 0.55, 0.90]);
            nod = 0.52 * smoothstep(0.62, 0.34, self.gulp) + 0.07 * works * (self.gulp * 26.0).sin();
            push = 0.35 * works * (self.gulp * 26.0 - 1.2).sin();
            gape = f32::max(gape, 0.17 * swell(self.gulp, [0.56, 0.62, 0.64, 0.70]) + 0.11 * swell(self.gulp, [0.74, 0.79, 0.80, 0.86]));
        }
        self.gape += (gape.min(1.0) - self.gape) * ease(quick);
        self.nod += (nod - self.nod) * ease(if nod.abs() > 0.6 || self.meal.is_some() { 9.0 } else { 6.0 });
        self.push += (push - self.push) * ease(9.0);
        self.tilt += (tilt - self.tilt) * ease(7.0);
    }

    /// Moves the aims of neck and head for a meal.
    pub(crate) fn nods(&self, aim: &mut [f32]) {
        aim[NECK] += 0.35 * self.nod - 0.34 * self.push;
        aim[NECK + 2] += 0.35 * self.nod + 0.06 * self.push;
        aim[HEAD] += 0.75 * self.nod + 0.30 * self.push;
        aim[HEAD + 1] += 0.12 * self.tilt;
        aim[HEAD + 2] += 0.26 * self.tilt;
        // Something large slides down better through a straight neck.
        let straight = smoothstep(0.02, 0.2, self.gulp) * smoothstep(0.9, 0.5, self.gulp);
        aim[HEAD] += 0.10 * straight;
    }
}

/// Where a front leg begins, from the chest at rest.
fn shoulder(anatomy: &Anatomy, leg: usize) -> Vec3A {
    anatomy.hips[leg] - anatomy.hinges[CHEST].at
}

/// The place closest to this one that a front paw can reach, and how far that is from it.
fn stretched(anatomy: &Anatomy, leg: usize, to: Vec3) -> (Vec3, f32) {
    let hip = Vec3::from(shoulder(anatomy, leg));
    let within = hip + (to - hip).clamp_length_max(0.98 * anatomy.reach[leg]);
    (within, within.distance(to))
}

/// Where a paw or the jaws hold something, from the position of the dragon, and how they are turned. For the jaws
/// that is the way between them, with the throat behind.
fn holds(anatomy: &Anatomy, places: &Places, limb: Limb, foot: impl Fn(usize) -> Vec3) -> (Vec3, Quat) {
    match limb {
        Limb::Jaws => (mouth(anatomy, places).into(), Quat::from_mat3a(&places.turn[SKULL]) * Quat::from_rotation_x(-SNOUT)),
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

    /// How hard it is to get something for a dragon that only flies on, where less is better. There is nothing if it
    /// doesn't come close enough.
    pub fn meets(&self, anatomy: &Anatomy, around: &impl Around, prey: &Prey) -> Option<f32> {
        let pass = self.pass(anatomy, &self.places(anatomy), around, prey)?;
        Some(pass.miss + (pass.deep - pass.best - DIPS).max(0.0) + 0.3 * pass.left / anatomy.pace)
    }

    fn pass(&self, anatomy: &Anatomy, places: &Places, around: &impl Around, prey: &Prey) -> Option<Pass> {
        if self.mode != Mode::Air {
            None
        } else if prey.falls {
            self.snap(anatomy, places, prey)
        } else {
            self.sweep(anatomy, places, around, prey)
        }
    }

    /// Something that falls, or was tossed, comes past its jaws.
    fn snap(&self, anatomy: &Anatomy, places: &Places, prey: &Prey) -> Option<Pass> {
        if self.grasp.jobs[2].holds() {
            return None;
        }
        let (size, pace) = (anatomy.size, anatomy.pace);
        let ahead = Vec3::from(level(places.turn[CHEST]).z_axis * -1.0);
        // The jaws are that far in front of the chest, and higher, because it comes from above.
        let chest = self.position + places.at[CHEST].as_dvec3() + ((ahead * SNAPS[0] + Vec3::Y * SNAPS[1]) * size).as_dvec3();
        let begun = if let Job::Reach { left, .. } = self.grasp.jobs[2] { Some(left) } else { None };
        let (from, step) = begun.map_or((0.12, 0.12), |left| ((left / pace - 0.4).max(0.01), 0.0125));
        let there = (0..60).map(|i| {
            let left = (from + step * i as f32) * pace;
            (left, ((prey.soon(left) - chest).as_vec3() - self.velocity * left).length() / size)
        });
        let (left, miss) = there.min_by(|a, b| a.1.total_cmp(&b.1))?;
        // The neck does the rest of the way, if it can.
        (miss < 2.6).then_some(Pass { limb: Limb::Jaws, left, fast: true, miss, deep: 0.0, best: 0.0 })
    }

    /// Something on the ground comes under its claws.
    fn sweep(&self, anatomy: &Anatomy, places: &Places, around: &impl Around, prey: &Prey) -> Option<Pass> {
        let (size, pace) = (anatomy.size, anatomy.pace);
        let ahead = Vec3::from(level(places.turn[CHEST]).z_axis * -1.0);
        let right = ahead.cross(Vec3::Y);
        let chest = self.position + places.at[CHEST].as_dvec3();
        let off = (prey.at - chest).as_vec3().with_y(0.0) / size;
        let closing = (prey.velocity - self.velocity).with_y(0.0) * (pace / size);
        let fast = closing.length() > 1.5;
        let mut best: Option<Pass> = None;
        for limb in [Limb::Right, Limb::Left] {
            let job = &self.grasp.jobs[limb as usize];
            if job.holds() {
                continue;
            }
            let shoulder = Vec3::from(places.turn[CHEST] * shoulder(anatomy, limb as usize)) / size;
            let off = off - shoulder.with_y(0.0) - ahead * MEETS[0];
            let left = (-off.dot(closing) / closing.length_squared().max(0.1)).clamp(0.0, EARLY + 1.0);
            let off = off + closing * left;
            let along = off.dot(ahead);
            let miss = off.dot(right).hypot(along - along.clamp(ALONG[0], ALONG[1]));
            // A paw that is on its way goes on.
            let begun = if matches!(job, Job::Reach { .. }) { 0.6 } else { 0.0 };
            if left <= EARLY && miss < ASIDE && best.is_none_or(|best| miss - begun < best.miss) {
                best = Some(Pass { limb, left: left * pace, fast, miss, deep: 0.0, best: MEETS[1] - shoulder.y });
            }
        }
        let mut pass = best?;
        // How high it is then, on its own way. Lower than on its belly it can't be.
        let below = prey.runs(around, pass.left);
        let rises = self.velocity.y + self.grasp.sinks(anatomy);
        let high = chest.y + f64::from(self.grasp.dipped() * size + rises * pass.left);
        let least = around.floor(below + DVec3::Y * 4.0).height + f64::from(BELLY * size);
        pass.deep = ((high.max(least) - below.y) / f64::from(size)) as f32;
        // Whoever flies much too high doesn't try. Right above the ground, it takes what is in front of its chest.
        (-HIGHEST..pass.best + DIPS + 1.0).contains(&pass.deep).then_some(pass)
    }

    /// A few steps, and then the neck darts out. What falls, it takes out of the air.
    fn strike(&self, anatomy: &Anatomy, places: &Places, prey: &Prey) -> Option<Plan> {
        if self.mode != Mode::Ground || self.grasp.jobs[2].holds() {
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
            return Some(Plan { left: time, hard, way, fast: fast.clamp(0.0, 3.0), back });
        }
        let left = if far <= 0.0 { least } else { far / closing.max(0.35 * unit(anatomy)) };
        // Whoever is close enough only turns to it.
        let fast = (0.8 * far / size).clamp(lerp(0.02, 0.10, smoothstep(0.2, 0.4, angle)), 3.6);
        let hard = if prey.falls { 2.0 } else { hard };
        Some(Plan { left: left.max(least), hard, way, fast, back })
    }

    /// Sends out a paw or the jaws in time. `open` says whether it wants to catch something, and `prey` what could
    /// be next. On foot this also bends the wish of the player towards that. In the air it leaves the way alone.
    /// Call it in each tick before the dragon moves. Without prey it ends what it began.
    pub fn hunt(&mut self, anatomy: &Anatomy, around: &impl Around, open: bool, prey: Option<&Prey>, goal: &mut Goal) {
        let dt = TICK as f32;
        self.grasp.tick(anatomy, dt);
        let flies = self.mode == Mode::Air;
        self.grasp.open = open && flies;
        self.grasp.eyes = None;
        let places = self.places(anatomy);
        let open = open && !self.crash.tumbles();
        let prey = prey.filter(|_| open);
        let pass = prey.and_then(|prey| self.pass(anatomy, &places, around, prey));
        let plan = prey.and_then(|prey| self.strike(anatomy, &places, prey));
        let limb = pass.map(|pass| pass.limb).or(plan.map(|_| Limb::Jaws));
        for (i, job) in self.grasp.jobs.iter_mut().enumerate() {
            // Too late, or something else is nearer now.
            let still = limb.is_some_and(|limb| limb as usize == i);
            if matches!(job, Job::Reach { left, .. } if !still || *left < -0.25 * anatomy.pace) {
                *job = Job::Free;
            }
        }
        if limb.is_none() {
            self.grasp.gaps = [None; 3];
        }
        let dips = pass.filter(|pass| pass.limb != Limb::Jaws && !goal.land);
        if flies {
            let aim = dips.map(|pass| (pass.dips(), if pass.fast { pass.left } else { 2.5 * anatomy.pace }));
            self.grasp.dips(anatomy, aim.filter(|aim| aim.0 > 0.0), dt);
            // Wings that beat this low would hit the ground, so whoever is fast enough only glides.
            let speed = self.velocity.length() / unit(anatomy);
            goal.effort *= 1.0 - smoothstep(0.1, 0.5, self.grasp.dip[0]) * smoothstep(4.6, 6.0, speed);
        } else {
            self.grasp.dip = [0.0; 2];
        }
        if let Some(prey) = prey {
            if let Some(pass) = pass {
                self.sends(anatomy, &places, prey, &pass);
            } else if let Some(plan) = plan {
                self.go_for(anatomy, &places, prey, &plan, goal);
            }
        }

        let level = self.velocity.with_y(0.0);
        if flies && self.grasp.waits > 0.0 && goal.slow < 0.5 && goal.go.with_y(0.0).length() < level.length() {
            // What it tossed falls back to it if it doesn't slow down.
            goal.go = level + Vec3::Y * goal.go.y;
        }
    }

    /// In the air a paw or the jaws set out when it is time, and correct their way until they are there.
    fn sends(&mut self, anatomy: &Anatomy, places: &Places, prey: &Prey, pass: &Pass) {
        let (size, pace) = (anatomy.size, anatomy.pace);
        self.grasp.eyes = (prey.at - self.position - mouth(anatomy, places).as_dvec3()).as_vec3().try_normalize();
        let limb = pass.limb as usize;
        let begun = match self.grasp.jobs[limb] {
            Job::Free => None,
            Job::Reach { left, .. } => Some(left),
            _ => return,
        };
        if begun.is_none() && pass.left > SWINGS[usize::from(pass.limb == Limb::Jaws)] * pace {
            return;
        }
        let left = match begun {
            // It is past that already.
            Some(_) if pass.fast && pass.left <= 0.0 => return,
            None if pass.fast && pass.left < 0.3 * pace => return,
            _ if pass.fast => pass.left,
            Some(left) => left,
            None => 0.9 * pace,
        };
        let chest = self.pace_of(places);
        let ahead = ticks(left) * TICK as f32;
        let mut to = (prey.soon(ahead) - self.position).as_vec3a() - places.at[CHEST] - Vec3A::from(chest * ahead);
        if !prey.falls {
            // How deep that is follows from the dip that it is in.
            to.y = lerp(to.y, (pass.dips() - pass.deep) * size, smoothstep(0.1, 0.7, left / pace));
        }
        let falls = if prey.falls { Vec3::NEG_Y * (GRAVITY * ahead) } else { Vec3::ZERO };
        let back = places.turn[CHEST].transpose();
        let with = Vec3::from(back * Vec3A::from(prey.velocity + falls - chest)).clamp_length_max(1.7 * size / pace);
        let to = Vec3::from(back * to);
        let (within, off) = if pass.limb == Limb::Jaws { self.within(anatomy, places, to) } else { stretched(anatomy, limb, to) };
        let most = GRIPS[usize::from(pass.limb == Limb::Jaws)] * size + prey.thick;
        if off > if begun.is_none() { 0.7 * most } else { 1.5 * size } {
            self.grasp.jobs[limb] = Job::Free;
            return;
        }
        self.grasp.jobs[limb] = Job::Reach { to: within, with, left };
    }

    /// On foot it goes to its prey, and the jaws strike.
    fn go_for(&mut self, anatomy: &Anatomy, places: &Places, prey: &Prey, plan: &Plan, goal: &mut Goal) {
        let (unit, pace) = (unit(anatomy), anatomy.pace);
        goal.look = (prey.at - self.position - mouth(anatomy, places).as_dvec3()).as_vec3().normalize_or(goal.look);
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

        let now = match self.grasp.jobs[2] {
            Job::Free => None,
            Job::Reach { left, .. } => Some(left),
            _ => return,
        };
        if now.is_none() && (plan.hard > 1.0 || plan.left > STRIKES * pace) {
            return;
        }
        // The strike has a time of its own, but what falls doesn't wait.
        let left = now.filter(|_| !prey.falls).unwrap_or(plan.left);
        let mut chest = self.pace_of(places);
        if prey.falls {
            // By then it runs nearly as fast as it has to.
            chest += (plan.way * (plan.fast * unit) - self.velocity) * (0.4 * smoothstep(0.3, 1.5, left / pace));
        }
        let ahead = ticks(left) * TICK as f32;
        let to = (prey.soon(ahead) - self.position).as_vec3a() - places.at[CHEST] - Vec3A::from(chest * ahead);
        let falls = if prey.falls { Vec3::NEG_Y * (GRAVITY * ahead) } else { Vec3::ZERO };
        let back = places.turn[CHEST].transpose();
        let with = Vec3::from(back * Vec3A::from(prey.velocity + falls - chest));
        let (to, off) = self.within(anatomy, places, Vec3::from(back * to));
        self.grasp.jobs[2] = if off > if now.is_none() { 0.25 } else { 1.5 } * anatomy.size {
            Job::Free
        } else {
            Job::Reach { to, with: with.clamp_length_max(1.7 * anatomy.size / pace), left }
        };
    }

    /// The place closest to this one that the jaws can reach, and how far that is from it.
    pub(crate) fn within(&self, anatomy: &Anatomy, places: &Places, to: Vec3) -> (Vec3, f32) {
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
                Job::Reach { to, with, left } => {
                    arrive(foot.local, foot.drift, to, with, left).clamp_length_max(JERKS * size / (pace * pace))
                }
                Job::Offer { left, .. } if left > 0.0 => arrive(foot.local, foot.drift, OFFERS * side * size, Vec3::ZERO, left),
                Job::Offer { .. } => (OFFERS * side * size - foot.local) * (4.0 / pace).powi(2) - foot.drift * (8.0 / pace),
                // It gives way at first, and then holds what it has close to its chest.
                Job::Hold { since, .. } => {
                    let quick = lerp(1.7, 2.8, smoothstep(0.2, 2.0, since / pace)) / pace;
                    (CARRIES * side * size - foot.local) * (quick * quick) - foot.drift * (1.7 * quick)
                }
                // Open claws wait for what is coming, and the one that reaches takes the other one along.
                Job::Free if self.grasp.open => {
                    let quick = 3.0 / pace;
                    let mut aim = WAITS * side * size;
                    if let Job::Reach { to, left, .. } = other {
                        aim = aim.lerp(to * Vec3::new(-0.9, 0.80, 0.92), 0.6 * smoothstep(1.2, 0.0, left / pace));
                    }
                    (aim - foot.local) * (quick * quick) - foot.drift * (1.8 * quick)
                }
                Job::Free | Job::Toss { .. } => continue,
            };
            let foot = &mut self.legs.feet[leg];
            foot.drift = before[leg].drift + pull * dt;
            foot.local = before[leg].local + foot.drift * dt;
            let (within, off) = stretched(anatomy, leg, foot.local);
            if off > 0.0 {
                let way = (foot.local - within) / off;
                foot.local = within;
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
        let fights = self.fight.jaws(anatomy, at, speed, here);
        let pull = match (self.grasp.jobs[2], offered) {
            (Job::Free, None) if fights.is_some() => fights.unwrap_or_default(),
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
