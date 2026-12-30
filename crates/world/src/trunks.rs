//! The trunks of trees, for whoever flies into one.

use glam::{DVec3, Vec2, Vec3};

use crate::island::{HALF, Island, SIZE};
use crate::nature::{Nature, Sort};

/// Metres from side to side of the squares that trunks are sorted into.
const CELL: usize = 16;
const CELLS: usize = SIZE / CELL;
/// How far from a trunk one still feels it. No dragon has a thicker chest.
const NEAR: f32 = 4.0;
/// The thickest that any trunk may be.
const THICK: f32 = 2.5;

#[derive(Clone, Copy)]
struct Trunk {
    at: Vec3,
    /// Metres that it leans to the east and south for each metre up.
    lean: Vec2,
    radius: f32,
    height: f32,
}

pub struct Trunks {
    /// Where the trunks of each square begin, and at the end how many there are.
    first: Vec<u32>,
    all: Vec<Trunk>,
}

fn cell(x: f32) -> usize {
    ((x + HALF).max(0.0) as usize / CELL).min(CELLS - 1)
}

impl Trunks {
    /// Young trees just bend, and rocks are a part of the land.
    pub fn new(island: &Island, nature: &Nature) -> Self {
        let mut all: Vec<(usize, Trunk)> = (island.objects.iter())
            .filter_map(|object| {
                let kind = nature.objects.get(usize::from(object.kind))?;
                if !matches!(kind.sort, Sort::Grand | Sort::Pine | Sort::Broadleaf | Sort::Dead) {
                    return None;
                }
                let lean = Vec2::from(object.lean);
                let trunk = Trunk {
                    at: object.position.into(),
                    lean: lean / (1.0 - lean.length_squared()).max(0.1).sqrt(),
                    radius: (kind.radius * object.scale).min(THICK),
                    height: kind.height * object.scale,
                };
                Some((cell(trunk.at.z) * CELLS + cell(trunk.at.x), trunk))
            })
            .collect();
        all.sort_by_key(|(cell, _)| *cell);
        let mut first = vec![0; CELLS * CELLS + 1];
        for (cell, _) in &all {
            first[cell + 1] += 1;
        }
        for i in 0..CELLS * CELLS {
            first[i + 1] += first[i];
        }
        Self { first, all: all.into_iter().map(|(_, trunk)| trunk).collect() }
    }

    fn around(&self, p: Vec3, reach: f32) -> impl Iterator<Item = &Trunk> {
        (cell(p.z - reach)..=cell(p.z + reach)).flat_map(move |z| {
            let row = z * CELLS;
            let from = self.first[row + cell(p.x - reach)] as usize;
            let to = self.first[row + cell(p.x + reach) + 1] as usize;
            &self.all[from..to]
        })
    }

    /// How surrounded a point is by trees, from zero in open country to one in a thick wood.
    pub fn canopy(&self, p: DVec3) -> f32 {
        let p = p.as_vec3();
        let mut cover = 0.0;
        for tree in self.around(p, 36.0) {
            let high = (p.y - tree.at.y).clamp(0.0, tree.height);
            let distance = p.distance_squared(tree.at + Vec3::Y * high);
            let close = (1.0 - distance / (36.0 * 36.0)).max(0.0);
            cover += close * close * tree.height / 280.0;
        }
        cover.min(1.0)
    }

    /// The top of the highest tree within some metres of a point, seen from above.
    pub fn top(&self, p: DVec3, reach: f32) -> Option<f64> {
        let p = p.as_vec3();
        let near = |tree: &&Trunk| Vec2::new(tree.at.x - p.x, tree.at.z - p.z).length_squared() < reach * reach;
        self.around(p, reach).filter(near).map(|tree| tree.at.y + tree.height).max_by(f32::total_cmp).map(f64::from)
    }

    /// Metres to the bark of the nearest trunk, less than 0 inside it, and the way out.
    pub fn near(&self, p: DVec3) -> Option<(f32, Vec3)> {
        let p = p.as_vec3();
        let mut nearest: Option<(f32, Vec3)> = None;
        for trunk in self.around(p, NEAR + THICK) {
            let up = p.y - trunk.at.y;
            if up < -1.0 || up > trunk.height * 0.9 {
                continue;
            }
            let off = Vec2::new(p.x - trunk.at.x, p.z - trunk.at.z) - trunk.lean * up;
            let middle = off.length();
            let far = middle - trunk.radius * (1.0 - up.max(0.0) / trunk.height);
            if far < nearest.map_or(NEAR, |(far, _)| far) {
                let out = if middle > 1e-3 { off / middle } else { Vec2::X };
                nearest = Some((far, Vec3::new(out.x, 0.0, out.y)));
            }
        }
        nearest
    }
}
