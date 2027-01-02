//! What a dragon feels of the island around it.

use dragon_core::glam::{DVec3, Vec3};
use flight::{Around, Floor};
use world::here::Here;
use world::island::{Island, upright};
use world::trunks::{Nearby, Trunks};

pub struct Place<'a> {
    pub island: &'a Island,
    pub trunks: &'a Trunks,
    /// Where the dragon is, and whether that is in the cave.
    pub at: DVec3,
    pub caved: bool,
    here: Here<'a>,
}

impl<'a> Place<'a> {
    pub fn new(island: &'a Island, trunks: &'a Trunks, at: DVec3) -> Self {
        Self { island, trunks, at, caved: island.in_cave(at), here: Here::new(island) }
    }
}

/// What is below a point.
#[derive(Clone, Copy, Debug)]
pub struct Below {
    /// The height of the floor, and the level of the water.
    pub floor: f64,
    pub water: Option<f64>,
    /// How the floor rises, if it is the bare ground.
    rise: Option<[f32; 2]>,
}

impl Place<'_> {
    pub fn below(&self, p: DVec3) -> Below {
        if self.caved || self.island.in_cave(p) {
            return Below { floor: self.here.floor(p), water: self.water(p), rise: None };
        }
        let (floor, height, rise) = self.ground(p);
        Below { floor, water: self.here.water_above(p.x, p.z, height).map(f64::from), rise }
    }

    /// The way up from the floor below a point.
    pub fn up(&self, p: DVec3, below: &Below) -> Vec3 {
        below.rise.map_or_else(|| self.floor(p).up, upright)
    }

    /// The floor outside of the cave, the ground without rocks, and how that rises if no rock is in the way.
    // fixed: a centimetre that rounding never makes
    fn ground(&self, p: DVec3) -> (f64, f32, Option<[f32; 2]>) {
        let (height, rise) = self.here.height_and_rise(p.x, p.z);
        let floor = self.island.floor_above(p, height);
        (floor, height, (floor <= f64::from(height) + 0.01).then_some(rise))
    }

    /// Somewhere in the air of the cave, if a point lies in the rock around it.
    // fixed: tries on the way back, and half a metre that the ground may be off
    fn inside(&self, p: DVec3) -> DVec3 {
        let rock = |p: DVec3| !self.island.in_cave(p) && f64::from(self.here.height(p.x, p.z)) > p.y + 0.5;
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
        let height = if self.island.in_cave(q) {
            self.here.floor(q)
        } else {
            let (floor, _, rise) = self.ground(q);
            if let Some(rise) = rise {
                return Floor { height: floor, up: upright(rise) };
            }
            floor
        };
        // The slope around it, where a cave or a rock is in the way.
        let step = 0.35;
        let at = |x: f64, z: f64| self.here.floor(self.inside(DVec3::new(q.x + x, height + 0.6, q.z + z)));
        let (east, south) = ((at(step, 0.0) - height) / step, (at(0.0, step) - height) / step);
        let up = Vec3::new(-east.clamp(-0.8, 0.8) as f32, 1.0, -south.clamp(-0.8, 0.8) as f32).normalize();
        Floor { height, up }
    }

    fn water(&self, p: DVec3) -> Option<f64> {
        if self.caved { None } else { self.here.water(p.x, p.z).map(f64::from) }
    }

    fn surface(&self, p: DVec3) -> f64 {
        if self.caved || self.island.in_cave(p) {
            return self.here.floor(self.inside(p));
        }
        let (height, water) = self.here.height_and_water(p.x, p.z);
        let land = f64::from(water.map_or(height, |level| level.max(height)));
        self.island.crags_at(p.x, p.z).filter_map(|(crag, _)| crag.nearly(p)).fold(land, f64::max)
    }

    fn tree(&self, p: DVec3, reach: f32) -> Option<f64> {
        if self.island.in_cave(p) { None } else { self.trunks.top(p, reach) }
    }

    fn wall(&self, p: DVec3) -> Option<(f32, Vec3)> {
        self.wall_within(p, f32::MAX)
    }
}

impl Place<'_> {
    /// What could be within some metres of the points in a box. Nothing if that is a matter of crags or the cave.
    pub fn nearby(&self, around: [DVec3; 2], close: f32) -> Option<Nearby> {
        (!self.caved && !self.island.has_crags(around)).then(|| self.trunks.nearby(&self.here, around, close))
    }

    // fixed: metres from which on nothing asks about a wall
    /// The same for whoever doesn't need to know of a trunk that is farther away than `most`, which is quicker.
    pub fn wall_within(&self, p: DVec3, most: f32) -> Option<(f32, Vec3)> {
        if self.caved {
            let cave = &self.island.info.cave;
            let far = -cave.air(p);
            if far > 6.0 {
                return None;
            }
            let out = away(far, |step| -cave.air(p + step));
            // The air ends at the mouth too, but there is no rock behind it.
            let behind = p - (out * (far + 0.4)).as_dvec3();
            let open = f64::from(self.here.height(behind.x, behind.z)) < behind.y;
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
        self.trunks.near_here(&self.here, p, most)
    }
}
