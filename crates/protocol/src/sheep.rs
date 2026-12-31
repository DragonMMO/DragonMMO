//! What clients get to see of a sheep.

use std::f32::consts::{PI, TAU};

use dragon_core::EntityId;
use dragon_core::glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Ram,
    Ewe,
    Lamb,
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheep {
    pub id: EntityId,
    pub kind: Kind,
    /// Between its feet, on the ground.
    pub position: DVec3,
    /// In radians. 0 looks north, and more turns to the right.
    pub yaw: f32,
    /// Metres per second, always ahead.
    pub pace: f32,
    pub doing: Doing,
    /// The direction of what it looks at, or zero if it is nothing special.
    pub gaze: Vec3,
}

/// The nearest way from one angle to another one.
pub fn turn(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

impl Sheep {
    pub fn blend(&self, now: &Self, t: f64) -> Self {
        // None of them runs this far in a tick.
        if self.position.distance_squared(now.position) > 4.0 {
            return now.clone();
        }
        let part = t as f32;
        Self {
            position: self.position.lerp(now.position, t),
            yaw: self.yaw + turn(self.yaw, now.yaw) * part,
            pace: self.pace + (now.pace - self.pace) * part,
            ..now.clone()
        }
    }
}
