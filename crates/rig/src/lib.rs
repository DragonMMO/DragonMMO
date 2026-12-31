//! Puts the model of a dragon on the body that the simulation moves.
//!
//! There are no animation clips. The simulation knows 27 bodies and four feet, and the model has 120
//! bones. The ones between follow from anatomy: legs reach for their feet, fingers bend under the push
//! of the air, toes stay on the ground while the heel lifts, and the chest breathes.

pub mod cast;
mod legs;
pub mod sheep;
mod wings;

use dragon_core::glam::{Affine3A, DVec3, Mat3A, Quat, Vec3, Vec3A};
use dragon_core::lerp;
use flight::anatomy::{Anatomy, CHEST, LEGS, MODEL, PELVIS, ROOT, SKULL};
use flight::tree::Places;
use flight::{Dragon, Mode, Pose};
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
const HEAD: [&str; 3] = ["head", "eye.L", "eye.R"];
const MOUTH: [&str; 4] = ["jaw", "tongue_01", "tongue_02", "tongue_03"];
/// Radians from the open mouth of the model at rest to a closed one.
const SHUT: f32 = 0.20;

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
    wings: [wings::Motion; 2],
    legs: [legs::Motion; LEGS],
}

impl Motion {
    /// Phase of the chest, in turns, and how hard it breathes. The sound follows the same movement.
    pub fn breathing(&self) -> (f32, f32) {
        (self.breath, self.effort)
    }

    /// How wide to open the mouth for a call. The tongue follows the jaw.
    pub fn call(&mut self, open: f32) {
        self.call = open.clamp(0.0, 1.0);
    }
}

/// The bones of the model, by their jobs.
pub struct Rig {
    /// Where each one starts while the model is at rest.
    rest: Vec<Vec3A>,
    /// From there to where it starts in a female and in a hatchling. The rest is that of a male.
    female: Vec<Vec3A>,
    young: Vec<Vec3A>,
    parents: Vec<Option<usize>>,
    back: [usize; BACK.len()],
    head: [usize; HEAD.len()],
    mouth: [usize; MOUTH.len()],
    wings: [wings::Wing; 2],
    legs: [legs::Leg; LEGS],
}

/// Everything about the pose that all parts need.
struct Body<'a> {
    anatomy: &'a Anatomy,
    pose: &'a Pose,
    places: Places,
    seconds: f32,
}

impl Body<'_> {
    fn turn(&self, body: usize) -> Quat {
        Quat::from_mat3a(&self.places.turn[body])
    }

    /// Where a point of the model at rest goes if it moves with a body.
    fn carried(&self, body: usize, rest: Vec3A) -> Vec3A {
        self.places.point(body, (rest - ROOT) * self.anatomy.size - self.anatomy.hinges[body].at)
    }
}

/// How a bone is turned from its rest, and where it starts, from the position of the dragon.
#[derive(Clone, Copy)]
struct Placed {
    turn: Quat,
    at: Vec3A,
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
        let standing = Body { anatomy: &model, pose: &pose, places: pose.places(&model), seconds: 0.0 };
        Ok(Self {
            rest: bones.iter().map(|bone| bone.at.into()).collect(),
            female: bones.iter().map(|bone| (bone.female - bone.at).into()).collect(),
            young: bones.iter().map(|bone| (bone.young - bone.at).into()).collect(),
            parents: bones.iter().map(|bone| bone.parent.map(|parent| parent as usize)).collect(),
            back: all(BACK.map(|bone| bone.0), find)?,
            head: all(HEAD, find)?,
            mouth: all(MOUTH, find)?,
            wings: [wings::Wing::new(bones, 0, &find, &standing)?, wings::Wing::new(bones, 1, &find, &standing)?],
            legs: [
                legs::Leg::new(bones, 0, &find)?,
                legs::Leg::new(bones, 1, &find)?,
                legs::Leg::new(bones, 2, &find)?,
                legs::Leg::new(bones, 3, &find)?,
            ],
        })
    }

    /// One matrix for each bone, from the model at rest to metres around the position of the dragon.
    pub fn bones(&self, anatomy: &Anatomy, female: bool, pose: &Pose, motion: &mut Motion, seconds: f32) -> Vec<Affine3A> {
        let body = Body { anatomy, pose, places: pose.places(anatomy), seconds };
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
        let gape = SHUT - (0.10 * hard + 0.05 * hard * (1.0 - full)).max(0.54 * motion.call);
        let jaw = body.turn(SKULL) * Quat::from_rotation_x(gape);
        for bone in self.mouth {
            let at = body.carried(SKULL, hinge) + jaw * ((self.rest[bone] - hinge) * anatomy.size);
            placed[bone] = Placed { turn: jaw, at };
        }

        for (wing, motion) in self.wings.iter().zip(&mut motion.wings) {
            wing.place(&self.rest, &body, motion, &mut placed);
        }
        for (leg, motion) in self.legs.iter().zip(&mut motion.legs) {
            leg.place(&self.rest, &body, motion, &mut placed);
        }
        motion.started = true;
        let rest = self.shorten(anatomy, female, &mut placed);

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
        bones
    }

    /// The bodies of the simulation have the shape of an adult male at every size. The young have a
    /// shorter neck and tail and a larger head, and females longer ones, so their bones move along the
    /// same bends. Gives where their bones start while the model is at rest.
    fn shorten(&self, anatomy: &Anatomy, female: bool, placed: &mut [Placed]) -> Vec<Vec3A> {
        let much = anatomy.young();
        let grown = if female { 1.0 - much } else { 0.0 };
        let off: Vec<Vec3A> = self.female.iter().zip(&self.young).map(|(&female, &young)| female * grown + young * much).collect();
        let mut moved = vec![Vec3A::ZERO; placed.len()];
        for (bone, parent) in self.parents.iter().enumerate() {
            let Some(parent) = *parent else { continue };
            let closer = (off[bone] - off[parent]) * anatomy.size;
            moved[bone] = moved[parent] + placed[parent].turn * closer;
            placed[bone].at += moved[bone];
        }
        self.rest.iter().zip(&off).map(|(&rest, &off)| rest + off).collect()
    }
}

fn airborne(pose: &Pose) -> bool {
    pose.mode == Mode::Air
}

#[cfg(test)]
mod tests;
