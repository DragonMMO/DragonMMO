//! What others see of a dragon: how it is placed and bent, and nothing of what it feels or wants.

use dragon_core::glam::{DVec3, Quat, Vec3};
use dragon_core::lerp;
use serde::{Deserialize, Serialize};

use crate::anatomy::{Anatomy, BODIES, LEGS};
use crate::dragon::{Dragon, Mode};
use crate::tree::Places;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// The middle of the paw on the ground, from the position of the dragon.
    pub at: Vec3,
    /// Out of the ground below it.
    pub up: Vec3,
    /// 1 for a foot that carries weight, and 0 in the air.
    pub down: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    /// The root of the tail.
    pub position: DVec3,
    pub turn: Quat,
    pub mode: Mode,
    pub angles: [f32; BODIES],
    /// How far the axis of the wingbeat leans back.
    pub plane: f32,
    /// How far the fingers of each wing are open, and its elbow.
    pub open: [f32; 2],
    pub elbow: [f32; 2],
    /// Radians that the tip of each wing turns against its root.
    pub twist: [f32; 2],
    /// Push of the air on the wings compared with the weight. It bends the fingers and fills the skins.
    pub load: f32,
    /// How hard it works, from 0 to 1. It breathes accordingly.
    pub effort: f32,
    pub feet: [Step; LEGS],
    /// How far the toes of the front paws are closed around something: -1 is spread and 1 a fist.
    pub grip: [f32; 2],
    /// How much each front paw belongs to a blow with its claws, from 0 to 1. Then `up` of its step is the back of the paw.
    pub swings: [f32; 2],
    /// How far the mouth is open for a bite, from 0 to 1.
    pub gape: f32,
    /// How far the last meal is down its throat, from 0 to 1. At both ends there is nothing.
    pub gulp: f32,
    /// Gulps of water that it has taken, and how strong they are, from 0 to 1.
    pub gulps: [f32; 2],
}

impl Dragon {
    pub fn pose(&self) -> Pose {
        Pose {
            position: self.position,
            turn: self.turn,
            mode: self.mode,
            angles: self.angles,
            plane: self.plane(),
            open: self.open,
            elbow: self.elbow,
            twist: self.twist(),
            load: self.load * self.spread,
            effort: self.power.clamp(0.0, 1.0).max(0.35 * self.legs.gait),
            feet: self.legs.feet.map(|foot| Step { at: (foot.at - self.position).as_vec3(), up: foot.up, down: f32::from(foot.planted) }),
            grip: self.grasp.grip,
            swings: self.fight.rake.shown,
            gape: self.grasp.gape.max(self.fight.gape),
            gulp: self.grasp.gulp,
            gulps: [0.0; 2],
        }
    }
}

impl Pose {
    pub fn places(&self, anatomy: &Anatomy) -> Places {
        Places::new(anatomy, (self.turn, Vec3::ZERO, Vec3::ZERO), &self.angles, &[0.0; BODIES], self.plane, anatomy.wrists(self.open))
    }

    /// The pose between this one and a later one. `t` runs from 0 to 1.
    pub fn blend(&self, later: &Self, t: f64) -> Self {
        let s = t as f32;
        let mix = |a: &[f32; 2], b: &[f32; 2]| [lerp(a[0], b[0], s), lerp(a[1], b[1], s)];
        Self {
            position: self.position.lerp(later.position, t),
            turn: self.turn.slerp(later.turn, s),
            mode: later.mode,
            angles: std::array::from_fn(|i| lerp(self.angles[i], later.angles[i], s)),
            plane: lerp(self.plane, later.plane, s),
            open: mix(&self.open, &later.open),
            elbow: mix(&self.elbow, &later.elbow),
            twist: mix(&self.twist, &later.twist),
            load: lerp(self.load, later.load, s),
            effort: lerp(self.effort, later.effort, s),
            feet: std::array::from_fn(|leg| {
                let (a, b) = (&self.feet[leg], &later.feet[leg]);
                Step { at: a.at.lerp(b.at, s), up: a.up.lerp(b.up, s).normalize_or(Vec3::Y), down: lerp(a.down, b.down, s) }
            }),
            grip: mix(&self.grip, &later.grip),
            swings: mix(&self.swings, &later.swings),
            gape: lerp(self.gape, later.gape, s),
            gulp: if later.gulp < self.gulp { later.gulp } else { lerp(self.gulp, later.gulp, s) },
            gulps: if later.gulps[0] < self.gulps[0] { later.gulps } else { mix(&self.gulps, &later.gulps) },
        }
    }

    /// Straight ahead, as the hips see it.
    pub fn ahead(&self) -> Vec3 {
        self.turn * Vec3::NEG_Z
    }
}
