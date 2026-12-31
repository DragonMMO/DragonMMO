//! What a dragon feels of the island around it.

use dragon_core::glam::{DVec3, Vec3};
use flight::{Around, Floor};
use world::island::Island;
use world::trunks::Trunks;

pub struct Place<'a> {
    pub island: &'a Island,
    pub trunks: &'a Trunks,
    /// Where the dragon is, and whether that is in the cave.
    pub at: DVec3,
    pub caved: bool,
}

impl Place<'_> {
    /// The height of the floor and the level of the water at a point.
    pub fn floor_and_water(&self, p: DVec3) -> (f64, Option<f64>) {
        if self.caved || self.island.in_cave(p) {
            return (self.island.floor(p), self.water(p));
        }
        let (height, water) = self.island.height_and_water(p.x, p.z);
        (self.island.floor_above(p, height), water.map(f64::from))
    }

    /// Somewhere in the air of the cave, if a point lies in the rock around it.
    // fixed: tries on the way back, and half a metre that the ground may be off
    fn inside(&self, p: DVec3) -> DVec3 {
        let rock = |p: DVec3| !self.island.in_cave(p) && f64::from(self.island.height(p.x, p.z)) > p.y + 0.5;
        if !self.caved || !rock(p) {
            return p;
        }
        let near = [0.25, 0.5, 0.75].into_iter().map(|t| p.lerp(self.at.with_y(p.y), t)).find(|&p| !rock(p));
        near.unwrap_or(self.at)
    }
}

/// The way in which a distance grows fastest, from three points around the first.
fn away(far: f32, at: impl Fn(DVec3) -> f32) -> Vec3 {
    const STEP: f32 = 0.12; // fixed: metres, small enough for any rock and large enough for its numbers
    let step = f64::from(STEP);
    Vec3::new(at(DVec3::X * step) - far, at(DVec3::Y * step) - far, at(DVec3::Z * step) - far).normalize_or(Vec3::Y)
}

impl Around for Place<'_> {
    // fixed: how finely it looks at the ground
    fn floor(&self, p: DVec3) -> Floor {
        let q = self.inside(p);
        let height = self.island.floor(q);
        // The slope of the ground, or level where a cave or a rock is in the way.
        let bare = height <= f64::from(self.island.height(q.x, q.z)) + 0.01 && !self.island.in_cave(q);
        let up = if bare {
            self.island.normal(q.x, q.z)
        } else {
            let step = 0.35;
            let at = |x: f64, z: f64| self.island.floor(self.inside(DVec3::new(q.x + x, height + 0.6, q.z + z)));
            let (east, south) = ((at(step, 0.0) - height) / step, (at(0.0, step) - height) / step);
            Vec3::new(-east.clamp(-0.8, 0.8) as f32, 1.0, -south.clamp(-0.8, 0.8) as f32).normalize()
        };
        Floor { height, up }
    }

    fn water(&self, p: DVec3) -> Option<f64> {
        if self.caved { None } else { self.island.water(p.x, p.z).map(f64::from) }
    }

    fn surface(&self, p: DVec3) -> f64 {
        if self.caved || self.island.in_cave(p) {
            return self.island.floor(self.inside(p));
        }
        let (height, water) = self.island.height_and_water(p.x, p.z);
        let land = f64::from(water.map_or(height, |level| level.max(height)));
        self.island.crags_at(p.x, p.z).filter_map(|(crag, _)| crag.nearly(p)).fold(land, f64::max)
    }

    fn tree(&self, p: DVec3, reach: f32) -> Option<f64> {
        if self.island.in_cave(p) { None } else { self.trunks.top(p, reach) }
    }

    // fixed: metres from which on nothing asks about a wall
    fn wall(&self, p: DVec3) -> Option<(f32, Vec3)> {
        if self.caved {
            let cave = &self.island.info.cave;
            let far = -cave.air(p);
            if far > 6.0 {
                return None;
            }
            let out = away(far, |step| -cave.air(p + step));
            // The air ends at the mouth too, but there is no rock behind it.
            let behind = p - (out * (far + 0.4)).as_dvec3();
            let open = f64::from(self.island.height(behind.x, behind.z)) < behind.y;
            return (!open).then_some((far, out));
        }
        for (crag, [low, high]) in self.island.crags_at(p.x, p.z) {
            if p.y < low.y || p.y > high.y {
                continue;
            }
            let far = crag.rock(p);
            if far < 4.0 {
                return Some((far, away(far, |step| crag.rock(p + step))));
            }
        }
        self.trunks.near(p)
    }
}
