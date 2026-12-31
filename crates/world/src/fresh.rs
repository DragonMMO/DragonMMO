//! Lakes and rivers for whoever drinks there or lives in them: how high one sees the water, where it is calm, and
//! where it flows.
//!
//! The map gives rivers the level of their line. Where the ground falls away below that, the picture draws
//! them lower, and a mouth has to get down to what one sees.

use glam::Vec2;

use crate::island::Island;
use crate::tile::TILE;

/// A river never looks higher than this above its bed, in metres.
pub const DEEPEST: f32 = 0.55;
/// Points across a river at which its bed counts, from one bank to the other.
pub const ACROSS: usize = 5;
/// How much of its width a river has beyond each of its banks, in metres.
pub const BEYOND: f32 = 0.9;
/// Where a river falls more metres than this for each metre of its way, nobody can drink from it.
const CALM: f32 = 0.10;
/// The sea is at 0, and salty.
const SALTY: f32 = 0.05;

/// How high a river looks above the points across it, where it neither falls nor meets the sea. `bare` is the
/// ground there.
pub fn surface(level: f32, bare: [f32; ACROSS]) -> ([f32; ACROSS], f32) {
    let beds = bare.map(|bare| level.min(bare + DEEPEST));
    let middle = beds[ACROSS / 2];
    (beds, middle.max(beds[1].max(beds[3]).min(middle + 0.6)))
}

/// Calm fresh water at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fresh {
    /// How high one sees it.
    pub level: f32,
    /// Metres per second to the east and to the south at its surface. A lake has none.
    pub flow: Vec2,
}

impl Island {
    /// The level of calm fresh water at a position, as one sees it.
    pub fn fresh(&self, x: f64, z: f64) -> Option<f32> {
        self.fresh_flow(x, z).map(|fresh| fresh.level)
    }

    /// The same, and where it flows.
    pub fn fresh_flow(&self, x: f64, z: f64) -> Option<Fresh> {
        let level = self.water(x, z).filter(|level| *level > SALTY)?;
        let lake = &self.info.lake;
        let off = (Vec2::new(x as f32, z as f32) - Vec2::from(lake.middle)).abs();
        if (level - lake.level).abs() < 0.02 && off.cmple(Vec2::from(lake.size) + 20.0).all() {
            return Some(Fresh { level, flow: Vec2::ZERO });
        }
        let p = Vec2::new(x as f32, z as f32);
        let point = |p: [f32; 4]| Vec2::new(p[0], p[2]);
        // The part of a river that is closest, and where on it that is.
        let tile = [p.x, p.y].map(|x| (x / TILE as f32).floor() as i32);
        let parts = self.river_parts.get(&(tile[0], tile[1]))?.iter();
        let near = parts.map(|(river, i)| {
            let part = &self.info.rivers[*river as usize].line[*i as usize..][..2];
            let (a, b) = (point(part[0]), point(part[1]));
            let along = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-6)).clamp(0.0, 1.0);
            (p.distance_squared(a.lerp(b, along)), part, along)
        });
        let (away, part, along) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let (a, b) = (part[0], part[1]);
        let long = point(a).distance(point(b)).max(0.5);
        let half = (a[3] + (b[3] - a[3]) * along) / 2.0 + BEYOND;
        let fall = (a[1] - b[1]) / long;
        if fall > CALM || away > half * half {
            return None;
        }
        let middle = point(a).lerp(point(b), along);
        let way = (point(b) - point(a)).normalize_or(Vec2::X);
        let side = Vec2::new(-way.y, way.x);
        let bare = std::array::from_fn(|k| {
            let p = middle + side * (half * (k as f32 * 2.0 / (ACROSS - 1) as f32 - 1.0));
            self.bare_height(p.x.into(), p.y.into())
        });
        if bare[ACROSS / 2] < 0.0 {
            // The sea comes in here.
            return None;
        }
        let (beds, top) = surface(a[1] + (b[1] - a[1]) * along, bare);
        let across = ((p - middle).dot(side) / half + 1.0) / 2.0 * (ACROSS - 1) as f32;
        let k = (across.max(0.0) as usize).min(ACROSS - 2);
        let [low, high] = [beds[k].min(top), beds[k + 1].min(top)];
        let seen = low + (high - low) * (across - k as f32).clamp(0.0, 1.0) + 0.02;
        // As fast as the ripples in the picture.
        let flow = way * (0.5 + 5.0 * fall.max(0.0).sqrt());
        (seen > self.height(x, z)).then_some(Fresh { level: seen, flow })
    }
}
