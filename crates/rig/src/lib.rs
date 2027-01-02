//! Puts the model of a dragon on the body that the simulation moves.
//!
//! There are no animation clips. The simulation knows 27 bodies and four feet, and the model has 120
//! bones. The ones between follow from anatomy: legs reach for their feet, fingers bend under the push
//! of the air, toes stay on the ground while the heel lifts, and the chest breathes.

pub mod blast;
pub mod cast;
pub mod clash;
pub mod crash;
pub mod creatures;
pub mod gust;
pub mod hoofed;
mod legs;
pub mod limbs;
pub mod limp;
pub mod scorch;
pub mod trout;
mod wings;
pub mod wounds;

use dragon_core::glam::{Affine3A, DVec3, Mat3A, Quat, Vec3, Vec3A};
use dragon_core::{lerp, smoothstep};
use flight::anatomy::{Anatomy, CHEST, LEGS, MODEL, NECK, PELVIS, ROOT, SKULL};
use flight::grasp::{SNOUT, bitten};
use flight::tree::Places;
use flight::{Dragon, Limb, Mode, Pose};
use limp::{Held, Jaws};
pub use looks::body::{Bearing, Figure};
use world::skin::Bone;

/// Bones along the back, the two bodies that they are between, and how near they are to the second.
const BACK: [(&str, usize, usize, f32); 21] = [
    ("root", PELVIS, PELVIS, 0.0),
    ("pelvis", PELVIS, PELVIS, 0.0),
    ("spine_01", PELVIS, CHEST, 0.2),
    ("spine_02", PELVIS, CHEST, 0.6),
    ("spine_03", PELVIS, CHEST, 1.0),
    ("neck_01", CHEST, 5, 0.6),
    ("neck_02", CHEST, 5, 1.0),
    ("neck_03", 5, 7, 0.2),
    ("neck_04", 5, 7, 0.65),
    ("neck_05", 7, SKULL, 0.1),
    ("neck_06", 7, SKULL, 0.4),
    ("tail_01", PELVIS, 12, 0.5),
    ("tail_02", PELVIS, 12, 1.0),
    ("tail_03", 12, 14, 0.2),
    ("tail_04", 12, 14, 0.65),
    ("tail_05", 14, 16, 0.2),
    ("tail_06", 14, 16, 0.65),
    ("tail_07", 16, 18, 0.2),
    ("tail_08", 16, 18, 0.65),
    ("tail_09", 16, 18, 1.0),
    // The tip goes on in the way that the tail bends.
    ("tail_10", 16, 18, 1.35),
];
/// Where the bones of the neck and of the tail are in that list.
const NECKS: std::ops::Range<usize> = 5..11;
const TAIL_BONES: std::ops::Range<usize> = 11..21;
const HEAD: [&str; 3] = ["head", "eye.L", "eye.R"];
const MOUTH: [&str; 4] = ["jaw", "tongue_01", "tongue_02", "tongue_03"];
/// Radians from the open mouth of the model at rest to a closed one.
const SHUT: f32 = 0.20;
/// How much thicker a gulp of water makes the throat.
const GULP: f32 = 0.13;
/// Bones that raise the head for breath: their places in `BACK`, and their share of the turn.
const RAISE: [(usize, f32); 3] = [(8, 0.15), (9, 0.38), (10, 0.68)];

/// Radians that the neck turns up, from its root to the skull and with the head as the last one: for a dragon that holds it
/// high, for one that bends it like an S, for one with its nose up, and back to level if the whole back is tilted.
const HELD: [[f32; 7]; 4] = [
    [0.30, 0.52, 0.62, 0.58, 0.44, 0.24, 0.0],
    [0.36, 0.56, 0.48, 0.08, -0.36, -0.56, -0.10],
    [0.0, 0.0, 0.0, 0.0, 0.05, 0.16, 0.38],
    [0.0, 0.1, 0.2, 0.4, 0.6, 0.8, 1.0],
];
/// The same for the tail: held high, held low, with its end curled up, and back to level.
const TAILS: [[f32; 10]; 4] = [
    [0.26, 0.36, 0.42, 0.44, 0.42, 0.37, 0.30, 0.22, 0.15, 0.10],
    [-0.16, -0.26, -0.27, -0.20, -0.08, 0.02, 0.06, 0.06, 0.05, 0.04],
    [0.0, 0.0, 0.0, 0.05, 0.22, 0.52, 0.95, 1.45, 1.95, 2.35],
    [0.1, 0.25, 0.4, 0.55, 0.7, 0.85, 1.0, 1.0, 1.0, 1.0],
];
/// How far above the ground the tail of a dragon that stands is at least, for one of the size of the model.
const CLEAR: f32 = 0.10;
/// How much of that is left in the air, for neck and tail.
const ALOFT: [f32; 2] = [0.40, 0.25];
/// How much of the way each bone from the root of the neck to the skull goes if the mouth has to be somewhere else.
const STRETCH: [f32; 6] = [0.06, 0.20, 0.38, 0.58, 0.78, 0.94];

/// A value that follows another one like a weight on a spring.
#[derive(Clone, Copy, Debug, Default)]
struct Spring {
    at: f32,
    speed: f32,
}

impl Spring {
    /// `quick` is in radians per second. Less than 1 of `calm` lets it swing. No step is too long.
    fn follow(&mut self, aim: f32, quick: f32, calm: f32, seconds: f32) -> f32 {
        let k = quick * quick * seconds;
        self.speed = (self.speed + k * (aim - self.at)) / (1.0 + 2.0 * calm * quick * seconds + k * seconds);
        self.at += self.speed * seconds;
        self.at
    }
}

/// The small movements of one dragon that only its looks have.
#[derive(Clone, Debug, Default)]
pub struct Motion {
    started: bool,
    /// Breaths so far, and how hard it breathes.
    breath: f32,
    effort: f32,
    call: f32,
    /// Where its breath goes, whether it breathes fire, and how far the head has turned there.
    toward: Vec3,
    fire: f32,
    raised: Spring,
    /// How much its mouth is needed somewhere, and how much its legs carry it. Both from 0 to 1.
    busy: f32,
    stands: f32,
    wings: [wings::Motion; 2],
    legs: [legs::Motion; LEGS],
}

impl Motion {
    /// Phase of the chest, in turns, and how hard it breathes. The sound follows the same movement.
    pub fn breathing(&self) -> (f32, f32) {
        (self.breath, self.effort)
    }

    /// Notices what neck and legs have to do.
    fn settle(&mut self, pose: &Pose, anatomy: &Anatomy, seconds: f32) {
        // A neck that bends down far is on its way to water or to prey.
        let low = -(pose.angles[NECK] + pose.angles[NECK + 2]);
        let busy = smoothstep(0.05, 0.35, pose.gape).max(smoothstep(0.35, 0.80, low)).max(self.fire);
        let stands = if airborne(pose) || pose.mode == Mode::Water { 0.0 } else { 1.0 };
        let ease = |quick: f32| if self.started { 1.0 - (-seconds * quick / anatomy.pace).exp() } else { 1.0 };
        self.busy += (busy - self.busy) * ease(if busy > self.busy { 14.0 } else { 3.0 });
        self.stands += (stands - self.stands) * ease(4.0);
    }

    /// How wide to open the mouth for a call. The tongue follows the jaw.
    pub fn call(&mut self, open: f32) {
        self.call = open.clamp(0.0, 1.0);
    }

    /// Points the open mouth along the breath: its direction, with how strong it is as the length.
    pub fn breathe(&mut self, breath: Vec3) {
        self.fire = breath.length().min(1.0);
        if let Some(toward) = breath.try_normalize() {
            // It never turns at once.
            self.toward = if self.toward == Vec3::ZERO { toward } else { self.toward.lerp(toward, 0.25).normalize_or(toward) };
        }
    }
}

/// The bones of the model, by their jobs.
pub struct Rig {
    /// Where each one starts while the model is at rest.
    rest: Vec<Vec3A>,
    /// From there to where it starts in a hatchling.
    young: Vec<Vec3A>,
    parents: Vec<Option<usize>>,
    /// The hip of the leg that a bone belongs to, and nothing for the hip itself and all others.
    hips: Vec<Option<usize>>,
    back: [usize; BACK.len()],
    head: [usize; HEAD.len()],
    mouth: [usize; MOUTH.len()],
    wings: [wings::Wing; 2],
    legs: [legs::Leg; LEGS],
    limbs: limbs::Limbs,
}

/// Everything about the pose that all parts need.
struct Body<'a> {
    anatomy: &'a Anatomy,
    pose: &'a Pose,
    places: Places,
    seconds: f32,
    bearing: &'a Bearing,
    /// See [`Figure::tips`].
    tips: [Vec3; 4],
    stance: Stance,
    /// The height of its soles at rest.
    ground: f32,
}

/// How the legs of a dragon carry it, compared with those of the model: higher, and with its front up if those are longer.
#[derive(Clone, Copy, Default)]
struct Stance {
    lift: Vec3A,
    tilt: Quat,
    /// The angle of that, and what stays in place when it tilts.
    angle: f32,
    about: Vec3A,
}

impl Stance {
    fn of(&self, at: Vec3A) -> Vec3A {
        self.about + self.tilt * (at - self.about) + self.lift
    }

    /// Where it would be on the legs of the model.
    fn before(&self, at: Vec3A) -> Vec3A {
        self.about + self.tilt.inverse() * (at - self.lift - self.about)
    }
}

impl Body<'_> {
    fn turn(&self, body: usize) -> Quat {
        self.stance.tilt * Quat::from_mat3a(&self.places.turn[body])
    }

    /// Where a point of the model at rest goes if it moves with a body.
    fn carried(&self, body: usize, rest: Vec3A) -> Vec3A {
        self.stance.of(self.places.point(body, (rest - ROOT) * self.anatomy.size - self.anatomy.hinges[body].at))
    }
}

/// How a bone is turned from its rest, and where it starts, from the position of the dragon.
#[derive(Clone, Copy)]
struct Placed {
    turn: Quat,
    at: Vec3A,
}

/// Turns bones that hang on each other, each by its own turn, and carries along what hangs on the last one. The last turn is
/// for those.
fn bend(placed: &mut [Placed], chain: &[usize], turns: &[Quat], rest: &[usize]) {
    let mut from = placed[chain[0]].at;
    let mut to = from;
    let mut last = Quat::IDENTITY;
    for (&bone, &turn) in chain.iter().zip(turns) {
        let bone = &mut placed[bone];
        let at = to + last * (bone.at - from);
        (from, to) = (bone.at, at);
        last = turn;
        *bone = Placed { turn: last * bone.turn, at };
    }
    let (Some(&first), Some(&turn)) = (rest.first(), turns.last()) else { return };
    let first = placed[first].at;
    let at = to + last * (first - from);
    for &bone in rest {
        let bone = &mut placed[bone];
        *bone = Placed { turn: turn * bone.turn, at: at + turn * (bone.at - first) };
    }
}

impl Rig {
    pub fn new(bones: &[Bone]) -> Result<Self, String> {
        let find = |name: &str| bones.iter().position(|bone| bone.name == name).ok_or_else(|| format!("the bone {name} is missing"));
        fn all<const N: usize>(names: [&str; N], find: impl Fn(&str) -> Result<usize, String>) -> Result<[usize; N], String> {
            let found: Vec<usize> = names.into_iter().map(find).collect::<Result<_, _>>()?;
            Ok(std::array::from_fn(|i| found[i]))
        }
        let model = Anatomy::new(MODEL);
        let pose = Dragon::standing(&model, DVec3::ZERO, Vec3::NEG_Z).pose();
        let standing = Body {
            anatomy: &model,
            pose: &pose,
            places: pose.places(&model),
            seconds: 0.0,
            bearing: &Bearing::USUAL,
            tips: [Vec3::ZERO; 4],
            stance: Stance::default(),
            ground: 0.0,
        };
        let rest: Vec<Vec3A> = bones.iter().map(|bone| bone.at.into()).collect();
        let [back, head] = [&all(BACK.map(|bone| bone.0), find)?[..], &[find(HEAD[0])?]];
        // The skin of a wing is on both sides of its third finger.
        let wing = |side: &str| {
            all(["wing_upper", "wing_hand", "wing_f3_03"].map(|bone| format!("{bone}.{side}")).each_ref().map(|name| &name[..]), find)
        };
        let limbs = limbs::Limbs::new(&model, &rest, &[back, head].concat(), [wing(wings::SIDES[0])?, wing(wings::SIDES[1])?]);
        let legs = [legs::Leg::new(0, &find)?, legs::Leg::new(1, &find)?, legs::Leg::new(2, &find)?, legs::Leg::new(3, &find)?];
        let mut hips = vec![None; bones.len()];
        for leg in &legs {
            leg.below().for_each(|bone| hips[bone] = Some(leg.hip()));
        }
        Ok(Self {
            limbs,
            rest,
            hips,
            young: bones.iter().map(|bone| (bone.young - bone.at).into()).collect(),
            parents: bones.iter().map(|bone| bone.parent.map(|parent| parent as usize)).collect(),
            back: all(BACK.map(|bone| bone.0), find)?,
            head: all(HEAD, find)?,
            mouth: all(MOUTH, find)?,
            wings: [wings::Wing::new(bones, 0, &find, &standing)?, wings::Wing::new(bones, 1, &find, &standing)?],
            legs,
        })
    }

    /// One matrix for each bone, from the model at rest to metres around the position of the dragon.
    pub fn bones(&self, anatomy: &Anatomy, figure: &Figure, pose: &Pose, motion: &mut Motion, seconds: f32) -> Vec<Affine3A> {
        let off: Vec<Vec3A> = (0..self.rest.len()).map(|bone| self.off(anatomy, figure, bone)).collect();
        // Legs reach for their feet with the bones that they have.
        let own = |bone: usize| self.hips[bone].map_or(self.rest[bone], |hip| self.rest[bone] + off[bone] - off[hip]);
        let own: Vec<Vec3A> = (0..self.rest.len()).map(own).collect();
        motion.settle(pose, anatomy, seconds);
        let mut body = Body {
            anatomy,
            pose,
            places: pose.places(anatomy),
            seconds,
            bearing: &figure.bearing,
            tips: figure.tips,
            stance: Stance::default(),
            ground: 0.0,
        };
        body.stance = self.stance(&body, &own, motion.stands);
        body.ground = self.legs.iter().map(|leg| own[leg.sole().0].y - self.rest[leg.sole().0].y).sum::<f32>() / LEGS as f32;
        let none = Placed { turn: body.turn(PELVIS), at: Vec3A::ZERO };
        let mut placed = vec![none; self.rest.len()];
        for (&bone, &(_, from, to, share)) in self.back.iter().zip(&BACK) {
            let at = self.rest[bone];
            placed[bone] = Placed {
                turn: body.turn(from).lerp(body.turn(to), share),
                at: body.carried(from, at).lerp(body.carried(to, at), share.min(1.0)),
            };
        }
        for bone in self.head {
            placed[bone] = Placed { turn: body.turn(SKULL), at: body.carried(SKULL, self.rest[bone]) };
        }

        // It breathes faster and deeper when it works, and through its mouth.
        let ease = 1.0 - (-seconds * 0.25 / anatomy.pace).exp();
        motion.effort += (pose.effort - motion.effort) * if motion.started { ease } else { 1.0 };
        motion.breath = (motion.breath + lerp(0.055, 0.17, motion.effort) / anatomy.pace * seconds).fract();
        // In is quicker than out.
        let full = 0.5 - 0.5 * (std::f32::consts::TAU * motion.breath.powf(0.8)).cos();
        let hard = motion.effort;
        let hinge = self.rest[self.mouth[0]];
        let gape = SHUT - (0.10 * hard + 0.05 * hard * (1.0 - full)).max(0.54 * motion.call.max(motion.raised.at).max(pose.gape));
        let jaw = body.turn(SKULL) * Quat::from_rotation_x(gape);
        for bone in self.mouth {
            let at = body.carried(SKULL, hinge) + jaw * ((self.rest[bone] - hinge) * anatomy.size);
            placed[bone] = Placed { turn: jaw, at };
        }

        let mouth = self.mouth_at(anatomy, &placed, |bone| self.young[bone] * anatomy.young());
        let mouth = body.stance.before(mouth);
        let start: Vec<Vec3A> = self.rest.iter().zip(&off).map(|(&rest, &off)| rest + off).collect();
        self.carry(&body, motion, &start, &figure.below, &mut placed);
        self.raise(&body, motion, &mut placed);

        for (wing, motion) in self.wings.iter().zip(&mut motion.wings) {
            wing.place(&self.rest, &start, &body, motion, &mut placed);
        }
        for (leg, motion) in self.legs.iter().zip(&mut motion.legs) {
            leg.place(&self.rest, &own, &body, motion, &mut placed);
        }
        motion.started = true;
        let rest = self.shorten(anatomy, &off, &mut placed);
        if motion.busy > 1e-3 && !figure.joints.is_empty() {
            self.reach(anatomy, &rest, mouth, motion.busy, &mut placed);
        }

        let mut bones: Vec<Affine3A> = (placed.iter().zip(&rest))
            .map(|(placed, &rest)| {
                let turn = Mat3A::from_quat(placed.turn) * anatomy.size;
                Affine3A { matrix3: turn, translation: placed.at - turn * rest }
            })
            .collect();
        let deep = lerp(0.010, 0.030, hard) * full;
        for (bone, much) in [(self.back[3], 1.0), (self.back[4], 0.6)] {
            let wide = Mat3A::from_diagonal(Vec3::new(1.0 + deep * much, 1.0 + 0.7 * deep * much, 1.0));
            let turn = bones[bone].matrix3 * wide;
            bones[bone] = Affine3A { matrix3: turn, translation: placed[bone].at - turn * rest[bone] };
        }
        self.gulp(anatomy, pose, &placed, &rest, &mut bones);
        bones
    }

    /// What it swallows travels down its neck, and one sees that. Water comes in many small gulps.
    fn gulp(&self, anatomy: &Anatomy, pose: &Pose, placed: &[Placed], rest: &[Vec3A], bones: &mut [Affine3A]) {
        let [gulps, strong] = pose.gulps;
        if pose.gulp <= 0.0 && strong < 1e-3 {
            return;
        }
        // The same meal is large for a small neck, and fills more of it.
        let wide = if pose.gulp > 0.0 { (0.62 / anatomy.size).clamp(0.40, 0.48) } else { 0.0 };
        let long = lerp(0.17, 0.25, anatomy.young());
        for i in 5..=10 {
            let down = (10 - i) as f32 / 5.0;
            let near = (down - lerp(-0.40, 1.45, pose.gulp)) / long;
            // Behind the lump the neck draws together and pushes it on.
            let lump = wide * lerp(1.12, 0.78, down) * ((-near * near).exp() - 0.22 * (-(near + 1.8) * (near + 1.8)).exp());
            let wave = (0.5 + 0.5 * (std::f32::consts::TAU * (gulps - 0.85 * down)).cos()).powi(2);
            let water = GULP * strong * lerp(1.0, 0.45, down) * wave;
            let much = lump + water;
            let [bone, next] = [self.back[i], if i == 10 { self.head[0] } else { self.back[i + 1] }];
            let along = (rest[next] - rest[bone]).normalize();
            // Thicker all around, and as long as before.
            let thicker =
                Mat3A::from_diagonal(Vec3::splat(1.0 + much)) - Mat3A::from_cols(along * along.x, along * along.y, along * along.z) * much;
            let turn = bones[bone].matrix3 * thicker;
            // The spine doesn't give way, so a lump comes out at the throat.
            let throat = along.cross(Vec3A::X) * (if i == 10 { 0.5 } else { 1.0 } * lump * lerp(0.21, 0.33, down));
            bones[bone] = Affine3A { matrix3: turn, translation: placed[bone].at + bones[bone].matrix3 * throat - turn * rest[bone] };
        }
    }

    /// Turns the head and the upper neck until the mouth points along the breath.
    fn raise(&self, body: &Body, motion: &mut Motion, placed: &mut [Placed]) {
        // Up at once, and down with ease.
        let quick = if motion.fire > motion.raised.at { 17.0 } else { 6.0 };
        let much = motion.raised.follow(motion.fire, quick / body.anatomy.pace, 0.75, body.seconds);
        if much < 1e-3 || motion.toward == Vec3::ZERO {
            return;
        }
        let mouth = placed[self.head[0]].turn * Quat::from_rotation_x(-SNOUT) * Vec3::NEG_Z;
        let (axis, angle) = Quat::from_rotation_arc(mouth, motion.toward).to_axis_angle();
        let turn = |share: f32| Quat::from_axis_angle(axis, angle.min(1.0) * much * share);
        let [a, b, c] = RAISE.map(|(_, share)| turn(share));
        bend(placed, &RAISE.map(|(bone, _)| self.back[bone]), &[a, b, c, turn(1.0)], &self.skull());
    }

    /// What legs of this length do to the body. `own` is where their bones start at rest.
    fn stance(&self, body: &Body, own: &[Vec3A], stands: f32) -> Stance {
        let longer = |leg: usize| {
            let paw = self.legs[leg].sole().0;
            (self.rest[paw].y - own[paw].y) * body.anatomy.size * stands
        };
        let [front, hind] = [0, 2].map(|leg| (longer(leg) + longer(leg + 1)) * 0.5);
        let middle = |leg: usize| {
            let hip = |leg: usize| body.carried(Anatomy::leg_body(leg), self.rest[self.legs[leg].hip()]);
            hip(leg).midpoint(hip(leg + 1))
        };
        let [shoulders, hips] = [middle(0), middle(2)];
        let angle = ((front - hind) / shoulders.distance(hips)).atan();
        let tilt = Quat::from_axis_angle(body.turn(PELVIS) * Vec3::X, angle);
        Stance { lift: Vec3A::Y * (front + hind) * 0.5, tilt, angle, about: shoulders.midpoint(hips) }
    }

    /// The bones that stay on the head, with the head as the first.
    fn skull(&self) -> [usize; HEAD.len() + MOUTH.len()] {
        std::array::from_fn(|i| if i < HEAD.len() { self.head[i] } else { self.mouth[i - HEAD.len()] })
    }

    /// How much higher a tail has to be held so that it doesn't lie in the ground, when the dragon stands. `start` is where its
    /// bones start at rest, and `below` how far the skin of the tail reaches below its joints.
    fn clears(&self, body: &Body, start: &[Vec3A], below: &[f32; 10]) -> f32 {
        let (bearing, tilt) = (body.bearing, body.stance.angle);
        let bones = &self.back[TAIL_BONES];
        let middle = self.legs.iter().map(|leg| start[leg.hip()].z).sum::<f32>() / LEGS as f32;
        let lowest = |higher: f32| {
            let by = [bearing.tail.max(0.0) + higher, (-bearing.tail).max(0.0), bearing.curl, tilt];
            let root = start[bones[0]];
            let mut high = root.y - body.ground - (root.z - middle) * tilt.sin();
            let mut lowest = high - below[0];
            for i in 0..bones.len() {
                // The tip is about as long as the part before.
                let [from, to] = if i + 1 < bones.len() { [bones[i], bones[i + 1]] } else { [bones[i - 1], bones[i]] };
                let (way, up) = (start[to] - start[from], (0..4).map(|k| TAILS[k][i] * by[k]).sum::<f32>() - tilt);
                high += way.y * up.cos() + way.z * up.sin();
                lowest = lowest.min(high - below.get(i + 1).unwrap_or(&0.0));
            }
            lowest
        };
        (0..20).map(|i| i as f32 * 0.05).find(|&higher| lowest(higher) > CLEAR).unwrap_or(1.0)
    }

    /// Bends neck and tail the way this dragon holds them. See [`Rig::clears`] for `start` and `below`.
    fn carry(&self, body: &Body, motion: &Motion, start: &[Vec3A], below: &[f32; 10], placed: &mut [Placed]) {
        let (bearing, [neck, tail]) = (body.bearing, ALOFT.map(|aloft| lerp(aloft, 1.0, motion.stands)));
        let side = body.turn(CHEST) * Vec3::X;
        let neck = neck * (1.0 - motion.busy);
        // Whatever its legs do to the back, the head looks ahead.
        let tilt = body.stance.angle;
        let by = [bearing.neck * neck, bearing.arch * neck, bearing.head * neck, -tilt];
        if by.iter().any(|much| much.abs() > 1e-4) {
            let turns: [Quat; 7] = std::array::from_fn(|i| Quat::from_axis_angle(side, (0..4).map(|k| HELD[k][i] * by[k]).sum()));
            bend(placed, &self.back[NECKS], &turns, &self.skull());
        }
        let by = [bearing.tail.max(0.0), (-bearing.tail).max(0.0), bearing.curl].map(|much| much * tail);
        let by = [by[0] + self.clears(body, start, below) * motion.stands, by[1], by[2], tilt];
        if by.iter().any(|much| much.abs() > 1e-4) {
            let side = body.turn(PELVIS) * Vec3::NEG_X;
            let turns: [Quat; 10] = std::array::from_fn(|i| Quat::from_axis_angle(side, (0..4).map(|k| TAILS[k][i] * by[k]).sum()));
            bend(placed, &self.back[TAIL_BONES], &turns, &[]);
        }
    }

    /// Where the tip of the tongue is if all joints are so far from where the model has them.
    fn mouth_at(&self, anatomy: &Anatomy, placed: &[Placed], off: impl Fn(usize) -> Vec3A) -> Vec3A {
        let (head, tip) = (self.head[0], self.mouth[3]);
        let mut at = placed[head].at + placed[head].turn * ((self.rest[tip] + off(tip) - self.rest[head] - off(head)) * anatomy.size);
        let mut bone = head;
        while let Some(parent) = self.parents[bone] {
            at += placed[parent].turn * ((off(bone) - off(parent)) * anatomy.size);
            bone = parent;
        }
        at
    }

    /// Necks of all lengths bring the mouth to where the simulation has it, as far as it is needed there. `rest` is where the
    /// bones of this dragon start at rest.
    fn reach(&self, anatomy: &Anatomy, rest: &[Vec3A], mouth: Vec3A, much: f32, placed: &mut [Placed]) {
        let head = self.head[0];
        let now = placed[head].at + placed[head].turn * ((rest[self.mouth[3]] - rest[head]) * anatomy.size);
        let by = (mouth - now) * much;
        for (&bone, share) in self.back[NECKS].iter().zip(STRETCH) {
            placed[bone].at += by * share;
        }
        self.skull().iter().for_each(|&bone| placed[bone].at += by);
    }

    /// Where the drawn paw or the drawn jaws hold something, from the position of the dragon.
    pub fn hold(&self, anatomy: &Anatomy, figure: &Figure, bones: &[Affine3A], limb: Limb) -> Vec3 {
        let at = |bone: usize, rest: Vec3A| bones[bone].transform_point3a(rest + self.off(anatomy, figure, bone));
        match limb {
            Limb::Jaws => ((at(self.head[0], bitten()) + at(self.mouth[0], bitten())) * 0.5).into(),
            _ => {
                let (paw, sole) = self.legs[limb as usize].sole();
                at(paw, sole).into()
            }
        }
    }

    /// The same for what hangs there, from where the simulation has it.
    pub fn held(&self, anatomy: &Anatomy, figure: &Figure, bones: &[Affine3A], pose: &Pose, limb: Limb) -> Held {
        let at = self.hold(anatomy, figure, bones, limb);
        let jaws = (limb == Limb::Jaws).then(|| {
            let [head, jaw] = [self.head[0], self.mouth[0]].map(|bone| Quat::from_mat3a(&(bones[bone].matrix3 / anatomy.size)).normalize());
            let turned = head.inverse() * jaw;
            let middle = head * Quat::from_rotation_x(-SNOUT);
            let bone = self.mouth[0];
            let joint = bones[bone].transform_point3a(self.rest[bone] + self.off(anatomy, figure, bone));
            Jaws {
                at: pose.position + at.as_dvec3(),
                joint: pose.position + joint.as_dvec3(),
                out: middle * Vec3::NEG_Z,
                up: middle * Vec3::Y,
                shut: 2.0 * turned.x.atan2(turned.w),
                size: anatomy.size,
                young: anatomy.young(),
            }
        });
        Held { shift: at - pose.hold(anatomy, limb).0, jaws }
    }

    /// Between the jaws at the tip of the tongue, where breath comes out. From the position of the dragon.
    pub fn lips(&self, anatomy: &Anatomy, figure: &Figure, bones: &[Affine3A]) -> Vec3 {
        let tip = self.mouth[3];
        let rest = self.rest[tip] + self.off(anatomy, figure, tip) + Vec3A::new(0.0, 0.025, -0.245);
        ((bones[self.head[0]].transform_point3a(rest) + bones[self.mouth[0]].transform_point3a(rest)) * 0.5).into()
    }

    /// How far a bone of this dragon is from where the model has it, at rest. Without a figure it looks like the model.
    fn off(&self, anatomy: &Anatomy, figure: &Figure, bone: usize) -> Vec3A {
        figure.joints.get(bone).map_or_else(|| self.young[bone] * anatomy.young(), |&off| off.into())
    }

    /// The bodies of the simulation have the shape of the model at every size. The young have a shorter neck and tail
    /// and a larger head, and each dragon has its own proportions, so their bones move along the same bends. Gives where
    /// their bones start while the model is at rest. `off` is how far that is from the model.
    fn shorten(&self, anatomy: &Anatomy, off: &[Vec3A], placed: &mut [Placed]) -> Vec<Vec3A> {
        let mut moved = vec![Vec3A::ZERO; placed.len()];
        for (bone, parent) in self.parents.iter().enumerate() {
            let Some(parent) = *parent else { continue };
            // Legs know their own length already.
            let closer = if self.hips[bone].is_some() { Vec3A::ZERO } else { (off[bone] - off[parent]) * anatomy.size };
            moved[bone] = moved[parent] + placed[parent].turn * closer;
            placed[bone].at += moved[bone];
        }
        self.rest.iter().zip(off).map(|(&rest, &off)| rest + off).collect()
    }
}

fn airborne(pose: &Pose) -> bool {
    pose.mode == Mode::Air
}

#[cfg(test)]
mod tests;
