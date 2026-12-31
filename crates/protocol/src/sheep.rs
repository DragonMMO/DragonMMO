//! What clients get to see of a sheep.

use std::f32::consts::{PI, TAU};

use dragon_core::EntityId;
use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::Limb;
use serde::{Deserialize, Serialize};

/// The kinds of sheep. What is special about each is in the ontology.
pub use defs::SheepKindName as Kind;

/// How long a lamb is, compared with an adult.
pub const LAMB: f32 = 0.56;
/// Metres from the hooves of an adult to the middle of its trunk, and from there to its skin.
pub const MIDDLE: f32 = 0.57;
pub const THICK: f32 = 0.25;

/// How large it is, compared with an adult. That follows from the models.
pub fn size(kind: Kind) -> f32 {
    if kind == Kind::Lamb { LAMB } else { 1.0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Doing {
    /// Eats, with its head in the grass.
    Graze,
    Walk,
    /// Stands still with its head up.
    Watch,
    Flee,
}

/// What happens to a sheep that doesn't stand on its own feet: a dragon has it, or it falls or lies somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loose {
    /// How it is turned. This counts instead of its yaw.
    pub turn: Quat,
    pub velocity: Vec3,
    /// The dragon that holds it, and with what.
    pub held: Option<(EntityId, Limb)>,
    pub alive: bool,
    /// How much of it has slid into a throat, from 0 to 1. Its head goes first.
    pub gone: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheep {
    pub id: EntityId,
    pub kind: Kind,
    /// Between its feet, on the ground. If it lies or hangs, this point turns with it.
    pub position: DVec3,
    /// In radians. 0 looks north, and more turns to the right.
    pub yaw: f32,
    /// Metres per second, always ahead.
    pub pace: f32,
    pub doing: Doing,
    /// The direction of what it looks at, or zero if it is nothing special.
    pub gaze: Vec3,
    pub loose: Option<Loose>,
    /// 0 is raw, 1 well done and 2 burnt.
    pub toasted: f32,
}

/// The nearest way from one angle to another one.
pub fn turn(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

impl Sheep {
    /// The limb with which this dragon holds it, and whether it is being swallowed.
    pub fn held_by(&self, dragon: EntityId) -> Option<(Limb, bool)> {
        let loose = self.loose?;
        loose.held.filter(|held| held.0 == dragon).map(|(_, limb)| (limb, loose.gone > 0.0))
    }

    /// How it is turned from looking north.
    pub fn turned(&self) -> Quat {
        self.loose.map_or_else(|| Quat::from_rotation_y(-self.yaw), |loose| loose.turn)
    }

    /// The middle of its trunk.
    pub fn middle(&self) -> DVec3 {
        self.position + (self.turned() * Vec3::Y * (MIDDLE * size(self.kind))).as_dvec3()
    }

    pub fn blend(&self, now: &Self, t: f64) -> Self {
        // Not even one that a diving dragon carries gets this far in a tick.
        if self.position.distance_squared(now.position) > 9.0 {
            return now.clone();
        }
        let part = t as f32;
        let loose = now.loose.map(|loose| {
            let before = self.loose.map_or(loose.gone, |before| before.gone);
            Loose { turn: self.turned().slerp(loose.turn, part), gone: before + (loose.gone - before) * part, ..loose }
        });
        Self {
            position: self.position.lerp(now.position, t),
            loose,
            yaw: self.yaw + turn(self.yaw, now.yaw) * part,
            pace: self.pace + (now.pace - self.pace) * part,
            ..now.clone()
        }
    }
}
