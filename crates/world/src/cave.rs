//! The nest cave. A height map can't have overhangs, so the cave is a solid of its own: the ground
//! has a hole where the cave is open, and its walls are a mesh made from the same function that the
//! simulation asks.

use glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};

use crate::noise::solid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cave {
    /// The middle of its threshold, in metres.
    pub mouth: DVec3,
    /// The level direction from inside to outside.
    pub out: Vec3,
    pub seed: u32,
    pub rooms: Vec<Room>,
}

/// An egg-shaped hollow. Rooms melt into each other.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Room {
    /// Metres into the cliff, up, and to the right of somebody walking in.
    pub middle: Vec3,
    pub size: Vec3,
}

impl Cave {
    /// Nothing of the cave is farther than this from its mouth.
    pub fn reach(&self) -> f64 {
        let far = |room: &Room| room.middle.length() + room.size.max_element();
        f64::from(self.rooms.iter().map(far).fold(0.0, f32::max)) + 3.0
    }

    /// From the world to metres into the cliff, up, and to the right.
    pub fn inside(&self, p: DVec3) -> Vec3 {
        let d = (p - self.mouth).as_vec3();
        let into = -self.out;
        Vec3::new(d.dot(into), d.y, d.dot(Vec3::new(-into.z, 0.0, into.x)))
    }

    /// Roughly the metres to the nearest wall. Less than 0 in the cave's air.
    pub fn air(&self, p: DVec3) -> f32 {
        let at = self.inside(p);
        let mut rooms = f32::MAX;
        for room in &self.rooms {
            let q = (at - room.middle) / room.size;
            let distance = (q.length() - 1.0) * room.size.min_element();
            rooms = melt(rooms, distance, 3.0);
        }
        if rooms > 8.0 {
            return rooms;
        }
        let rough = solid(p / 4.3, self.seed) * 0.75 + solid(p / 1.7, self.seed + 1) * 0.30 + solid(p / 0.7, self.seed + 2) * 0.08;
        // The floor climbs a little towards the back, so rain stays out.
        let floor = at.x.clamp(-4.0, 40.0) * 0.05 + solid(p / 2.6, self.seed + 3) * 0.22;
        (rooms + rough).max(floor - at.y)
    }

    /// The floor under a point in the cave's air.
    pub fn floor(&self, p: DVec3) -> f64 {
        let mut low = p;
        for _ in 0..200 {
            let next = low - DVec3::Y * 0.25;
            if self.air(next) > 0.0 {
                break;
            }
            low = next;
        }
        let (mut above, mut below) = (low.y, low.y - 0.25);
        for _ in 0..8 {
            let middle = (above + below) / 2.0;
            if self.air(DVec3::new(p.x, middle, p.z)) > 0.0 {
                below = middle;
            } else {
                above = middle;
            }
        }
        above
    }
}

fn melt(a: f32, b: f32, soft: f32) -> f32 {
    let h = (soft - (a - b).abs()).max(0.0) / soft;
    a.min(b) - h * h * soft * 0.25
}
