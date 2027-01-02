//! What clients get to see of a fish.

use dragon_core::glam::{DVec3, Quat, Vec3};
use dragon_core::{EntityId, lerp};
use serde::{Deserialize, Serialize};

use crate::animal::turn;

/// From the middle of its body to its nose, and how high and how low its fins reach from there, all as shares of
/// its length.
pub const NOSE: f32 = 0.465;
pub const FIN: f32 = 0.18;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Doing {
    /// Swims about, with others if some are near.
    Cruise,
    /// Stays at a place, with its head against the current if there is one.
    Hold,
    /// Takes something from the surface.
    Rise,
    /// Jumps out of the water, from its run-up to its fall.
    Leap,
    Flee,
    /// Lies still near the ground after a fright.
    Hide,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fish {
    pub id: EntityId,
    /// The number of its sort.
    pub fish: u32,
    /// Metres from its nose to the end of its tail.
    pub length: f32,
    /// The middle of its body.
    pub position: DVec3,
    /// In radians. 0 looks north, and more turns to the right.
    pub yaw: f32,
    /// In radians. More looks up.
    pub pitch: f32,
    /// Metres per second through the water, which may flow the other way.
    pub pace: f32,
    pub doing: Doing,
    /// Metres of water above its middle. Less than 0 is in the air.
    pub deep: f32,
}

impl Fish {
    /// How it is turned from looking north.
    pub fn turned(&self) -> Quat {
        Quat::from_rotation_y(-self.yaw) * Quat::from_rotation_x(self.pitch)
    }

    /// Where it breaks the surface, if it does, and how much of it does so, from 0 to 1.
    pub fn breaks(&self) -> Option<(DVec3, f32)> {
        let way = self.turned() * Vec3::NEG_Z;
        let half = NOSE * self.length;
        // From its nose to the end of its tail, how far along it the surface is.
        let along = if way.y.abs() < 0.05 { half } else { (self.deep / way.y).clamp(-half, half) };
        let off = (self.deep - along * way.y).abs();
        let much = 1.0 - off / (0.10 * self.length);
        let at = self.position + (way * along).as_dvec3();
        (much > 0.0).then(|| (DVec3::new(at.x, self.position.y + f64::from(self.deep), at.z), much))
    }

    pub fn blend(&self, now: &Self, t: f64) -> Self {
        // Not even one that darts away gets this far in a tick.
        if self.position.distance_squared(now.position) > 1.0 {
            return now.clone();
        }
        let part = t as f32;
        Self {
            position: self.position.lerp(now.position, t),
            yaw: self.yaw + turn(self.yaw, now.yaw) * part,
            pitch: lerp(self.pitch, now.pitch, part),
            pace: lerp(self.pace, now.pace, part),
            deep: lerp(self.deep, now.deep, part),
            ..now.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_breaks_the_surface_where_that_is_on_its_body() {
        let fish = |deep: f32, pitch: f32| Fish {
            id: EntityId(1),
            fish: 0,
            length: 0.5,
            position: DVec3::new(3.0, 5.0, 4.0),
            yaw: 0.0,
            pitch,
            pace: 1.0,
            doing: Doing::Leap,
            deep,
        };
        assert_eq!(fish(1.0, 0.0).breaks(), None);
        assert_eq!(fish(1.0, 1.0).breaks(), None);
        assert_eq!(fish(-0.6, 1.0).breaks(), None);
        // Its nose is out, and its middle still under water.
        let (at, much) = fish(0.1, 1.0).breaks().unwrap();
        assert!((at.y - 5.1).abs() < 1e-6 && at.z < 4.0 && much > 0.99, "{at} {much}");
        // It falls head first, and its tail is still in the air.
        let (at, _) = fish(0.1, -1.0).breaks().unwrap();
        assert!(at.z > 4.0, "{at}");
    }
}
