//! Free-standing blocks of rock with grass on top. Their walls are too steep for a height map, so
//! they are solids like the cave, with a mesh made from the function that the simulation asks.

use glam::{DVec3, IVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::noise::{hash, solid, unit};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Crag {
    /// The outline of its top as x and z, in the order of a clock seen from above.
    pub outline: Vec<Vec2>,
    /// Height at the first corner, and the metres it rises per metre east and south.
    pub top: f32,
    pub tilt: Vec2,
    /// Metres that its middle stands above its edge.
    pub dome: f32,
    /// Metres that its walls stand out for each metre down. Less than 0 hangs over.
    pub lean: f32,
    /// Where the rock ends in the ground.
    pub foot: f32,
    pub seed: u32,
}

impl Crag {
    /// Its lowest and highest corner, with some room.
    pub fn bounds(&self) -> [DVec3; 2] {
        let (mut low, mut high) = (Vec2::MAX, Vec2::MIN);
        for &corner in &self.outline {
            low = low.min(corner);
            high = high.max(corner);
        }
        let room = 1.5 + (self.top - self.foot) * self.lean.max(0.0);
        let rise = self.tilt.abs().dot(high - low) + self.dome + 1.0;
        [
            Vec3::new(low.x - room, self.foot - 1.0, low.y - room).as_dvec3(),
            Vec3::new(high.x + room, self.top + rise, high.y + room).as_dvec3(),
        ]
    }

    /// Metres to the outline, less than 0 inside.
    fn outline(&self, p: Vec2) -> f32 {
        let mut nearest = f32::MAX;
        let mut inside = false;
        let mut a = self.outline[self.outline.len() - 1];
        for &b in &self.outline {
            let (along, to) = (b - a, p - a);
            let t = (to.dot(along) / along.length_squared()).clamp(0.0, 1.0);
            nearest = nearest.min((to - along * t).length_squared());
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                inside = !inside;
            }
            a = b;
        }
        nearest.sqrt() * if inside { -1.0 } else { 1.0 }
    }

    /// Roughly the metres to its surface. Less than 0 in the rock.
    pub fn rock(&self, p: DVec3) -> f32 {
        let flat = Vec2::new(p.x as f32, p.z as f32);
        let y = p.y as f32;
        // The outline wanders a little, as no edge in nature is straight.
        let wander = |seed: u32| {
            solid(DVec3::new(p.x / 2.6, p.y / 9.0, p.z / 2.6), self.seed + seed) * 0.34 + solid(p / 0.9, self.seed + seed + 1) * 0.10
        };
        let edge = self.outline(flat + Vec2::new(wander(10), wander(12)));
        // Highest 5 m from the edge and further in.
        let inwards = (-edge / 5.0).clamp(0.0, 1.0);
        let dome = self.dome * inwards * (2.0 - inwards);
        let top = self.top + self.tilt.dot(flat - self.outline[0]) + dome;
        let deep = (top - y).max(0.0);
        let mut wall = edge - deep * self.lean;
        // Farther from the wall its faces make no difference.
        if wall.abs() < 2.5 {
            let rough = (deep / 0.45).min(1.0);
            let broad = solid(p / DVec3::new(3.9, 2.9, 3.9), self.seed) * 0.40;
            let faces =
                broken(p, Vec3::new(2.5, 2.1, 2.5), self.seed + 1) * 1.7 + broken(p, Vec3::new(0.85, 0.62, 0.85), self.seed + 2) * 0.42;
            let chips = solid(p / 0.40, self.seed + 3) * 0.05;
            wall -= (broad + faces + 0.28 + chips) * rough;
        }
        let cap = y - top + solid(p / 2.3, self.seed + 4) * 0.12;
        // A narrow shoulder, over which the turf hangs.
        let soft = 0.42;
        let h = (soft - (wall - cap).abs()).max(0.0) / soft;
        wall.max(cap) + h * h * soft * 0.25
    }

    /// About the height of its top below a point, or above it for a point in the rock. Much faster than
    /// [`Self::floor`], and with some room around its faces.
    pub fn nearly(&self, p: DVec3) -> Option<f64> {
        let flat = Vec2::new(p.x as f32, p.z as f32);
        let edge = self.outline(flat) - 0.5;
        let inwards = (-edge / 5.0).clamp(0.0, 1.0);
        let top = self.top + self.tilt.dot(flat - self.outline[0]) + self.dome * inwards * (2.0 - inwards);
        let deep = (top - p.y as f32).max(0.0);
        if edge <= deep * self.lean {
            return Some(f64::from(top));
        }
        // Beside it, only a wall that leans back is below.
        let y = if edge <= 0.0 { top } else { top - edge / self.lean.max(1e-3) };
        (y > self.foot && y < p.y as f32).then_some(f64::from(y))
    }

    /// The height of its top below a point, if there is any.
    pub fn floor(&self, p: DVec3) -> Option<f64> {
        let [low, high] = self.bounds();
        if p.x < low.x || p.z < low.z || p.x > high.x || p.z > high.z || p.y < low.y {
            return None;
        }
        let mut at = DVec3::new(p.x, p.y.min(high.y), p.z);
        while at.y > low.y {
            let far = self.rock(at);
            if far <= 0.02 {
                return Some(at.y);
            }
            at.y -= f64::from(far * 0.5).max(0.02);
        }
        None
    }
}

/// How far rock stands out that broke along flat faces, as a share of `size`. Where two faces meet
/// there is a sharp ridge.
fn broken(p: DVec3, size: Vec3, seed: u32) -> f32 {
    let q = p / size.as_dvec3();
    let floor = q.floor();
    let near = (q - floor).as_vec3();
    let cell = floor.as_ivec3();
    let mut out = f32::MAX;
    for i in 0..27 {
        let step = IVec3::new(i % 3, i / 3 % 3, i / 9) - 1;
        let at = cell + step;
        let mut luck = hash(at.x, at.y.wrapping_mul(7919) ^ at.z, seed);
        let mut next = || {
            luck = luck.wrapping_mul(0x9e37_79b1) ^ (luck >> 15);
            unit(luck)
        };
        let middle = step.as_vec3() + Vec3::new(next(), next(), next());
        let tilt = Vec3::new(next(), next(), next()) - 0.5;
        let away = near - middle;
        out = out.min((next() - 0.5) * 0.30 + tilt.dot(away) * 1.15 + away.length_squared() * 0.40);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_stands_on_its_top_and_not_beside_it() {
        let outline = vec![Vec2::new(0.0, 0.0), Vec2::new(12.0, 0.0), Vec2::new(12.0, 10.0), Vec2::new(0.0, 10.0)];
        for lean in [-0.1, 0.0, 0.3] {
            let crag = Crag { outline: outline.clone(), top: 6.0, tilt: Vec2::ZERO, dome: 0.5, lean, foot: 0.0, seed: 9 };
            let floor = crag.floor(DVec3::new(6.0, 20.0, 5.0)).unwrap();
            assert!((floor - 6.5).abs() < 0.2, "{floor}");
            assert!(crag.floor(DVec3::new(-6.0, 20.0, 5.0)).is_none());
            // The fast way gives about the same height, and nothing away from it.
            for i in 0..121 {
                let p = DVec3::new(0.6 + f64::from(i % 11) * 1.08, 20.0, 0.5 + f64::from(i / 11) * 0.9);
                let (nearly, floor) = (crag.nearly(p).unwrap(), crag.floor(p).unwrap());
                assert!(nearly > floor - 0.6 && (lean != 0.0 || nearly < floor + 1.0), "{lean} {p}: {nearly}, not {floor}");
            }
            assert!(crag.nearly(DVec3::new(-6.0, 20.0, 5.0)).is_none());
            // The surface stays inside the bounds, or the mesh would have holes.
            let [low, high] = crag.bounds();
            for i in 0..400 {
                let t = f64::from(i) / 400.0;
                let y = low.y + (high.y - low.y) * f64::from(i % 20) / 20.0;
                for p in [DVec3::new(low.x, y, low.z + (high.z - low.z) * t), DVec3::new(high.x, y, low.z + (high.z - low.z) * t)] {
                    assert!(crag.rock(p) > 0.0, "{lean} {p}");
                }
            }
        }
    }
}
