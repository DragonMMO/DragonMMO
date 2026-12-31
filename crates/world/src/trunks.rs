//! The trunks of trees, for whoever flies into one, and their crowns, for fire.

use glam::{DVec3, Vec2, Vec3};

use crate::island::{HALF, Island, SIZE};
use crate::nature::{Nature, Sort};

/// Metres from side to side of the squares that trunks are sorted into.
const CELL: usize = 16;
const CELLS: usize = SIZE / CELL;
/// How far from a trunk one still feels it. No dragon has a thicker chest.
const NEAR: f32 = 4.0;
/// The farthest that a crown reaches from the foot of its tree.
const WIDE: f32 = 12.0;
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

/// The leaves of a tree, as an egg around its trunk.
#[derive(Clone, Copy, Debug)]
pub struct Crown {
    /// The place of the tree in the list of [`Island::objects`].
    pub tree: u32,
    /// The foot of the trunk.
    pub foot: Vec3,
    /// Metres that it leans to the east and south for each metre up.
    lean: Vec2,
    /// Of the whole tree.
    pub height: f32,
    pub radius: f32,
}

impl Crown {
    /// How far out a point is, as a share of the way from the middle to the edge.
    pub fn out(&self, p: Vec3) -> f32 {
        let (off, high) = self.off(p);
        (off.length() / self.radius).hypot(high)
    }

    /// Whether a point is inside, which is quick to say if it is not.
    pub fn holds(&self, p: Vec3) -> bool {
        let (off, high) = self.off(p);
        high.abs() < 1.0 && off.length_squared() < self.radius * self.radius * 1.001 && self.out(p) < 1.0
    }

    /// How far a point is from the trunk, and how high above the middle as a share of the way to the top.
    fn off(&self, p: Vec3) -> (Vec2, f32) {
        let up = p.y - self.foot.y;
        (Vec2::new(p.x - self.foot.x, p.z - self.foot.z) - self.lean * up, (up / self.height - 0.60) / 0.42)
    }
}

/// Things sorted into squares of the map.
struct Sorted<T> {
    /// Where those of each square begin, and at the end how many there are.
    first: Vec<u32>,
    all: Vec<T>,
}

impl<T> Sorted<T> {
    fn new(all: impl Iterator<Item = T>, at: impl Fn(&T) -> Vec3) -> Self {
        let place = |one: &T| cell(at(one).z) * CELLS + cell(at(one).x);
        let mut all: Vec<(usize, T)> = all.map(|one| (place(&one), one)).collect();
        all.sort_by_key(|(cell, _)| *cell);
        let mut first = vec![0; CELLS * CELLS + 1];
        for (cell, _) in &all {
            first[cell + 1] += 1;
        }
        for i in 0..CELLS * CELLS {
            first[i + 1] += first[i];
        }
        Self { first, all: all.into_iter().map(|(_, one)| one).collect() }
    }

    fn around(&self, p: Vec3, reach: f32) -> impl Iterator<Item = &T> {
        (cell(p.z - reach)..=cell(p.z + reach)).flat_map(move |z| {
            let row = z * CELLS;
            let from = self.first[row + cell(p.x - reach)] as usize;
            let to = self.first[row + cell(p.x + reach) + 1] as usize;
            &self.all[from..to]
        })
    }
}

pub struct Trunks {
    trunks: Sorted<Trunk>,
    crowns: Sorted<Crown>,
}

fn cell(x: f32) -> usize {
    ((x + HALF).max(0.0) as usize / CELL).min(CELLS - 1)
}

impl Trunks {
    /// Young trees just bend, and rocks are a part of the land.
    pub fn new(island: &Island, nature: &Nature) -> Self {
        let upright = |lean: [f32; 2]| Vec2::from(lean) / (1.0 - Vec2::from(lean).length_squared()).max(0.1).sqrt();
        let trunks = island.objects.iter().filter_map(|object| {
            let kind = nature.objects.get(usize::from(object.kind))?;
            matches!(kind.sort, Sort::Grand | Sort::Pine | Sort::Broadleaf | Sort::Dead).then(|| Trunk {
                at: object.position.into(),
                lean: upright(object.lean),
                radius: (kind.radius * object.scale).min(THICK),
                height: kind.height * object.scale,
            })
        });
        let crowns = island.objects.iter().zip(0..).filter_map(|(object, tree)| {
            let kind = nature.objects.get(usize::from(object.kind))?;
            let height = kind.height * object.scale;
            let radius = kind.sort.crown()? * height;
            Some(Crown { tree, foot: object.position.into(), lean: upright(object.lean), height, radius })
        });
        Self { trunks: Sorted::new(trunks, |trunk| trunk.at), crowns: Sorted::new(crowns, |crown| crown.foot) }
    }

    /// All crowns around a point. Ask [`Crown::holds`] whether it is inside.
    pub fn crowns(&self, p: DVec3) -> impl Iterator<Item = &Crown> {
        self.crowns.around(p.as_vec3(), WIDE)
    }

    fn around(&self, p: Vec3, reach: f32) -> impl Iterator<Item = &Trunk> {
        self.trunks.around(p, reach)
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

    /// Trunks within some metres of a line, the nearest first: both ends, and the radius there.
    pub fn along(&self, from: DVec3, to: DVec3, reach: f32) -> Vec<([DVec3; 2], [f32; 2])> {
        let (from, to) = (from.as_vec3(), to.as_vec3());
        let flat = |p: Vec3| Vec2::new(p.x, p.z);
        let (start, way) = (flat(from), flat(to - from));
        let far = |trunk: &Trunk| {
            let off = flat(trunk.at) - start;
            let t = (off.dot(way) / way.length_squared().max(1e-6)).clamp(0.0, 1.0);
            off.distance(way * t)
        };
        let around = self.around(from.midpoint(to), way.abs().max_element() / 2.0 + reach);
        let mut near: Vec<(f32, &Trunk)> = around.map(|trunk| (far(trunk), trunk)).filter(|(far, _)| *far < reach).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ends = |(_, trunk): (f32, &Trunk)| {
            let up = trunk.height * 0.9;
            let top = trunk.at + Vec3::new(trunk.lean.x, 1.0, trunk.lean.y) * up;
            ([trunk.at.as_dvec3(), top.as_dvec3()], [trunk.radius, trunk.radius * 0.1])
        };
        near.into_iter().map(ends).collect()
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
            // Most are out of reach.
            if off.length_squared() > (NEAR + THICK) * (NEAR + THICK) {
                continue;
            }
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn trunks_along_a_line_are_the_ones_that_it_meets() {
        let assets = Path::new("../../assets");
        let island = Island::load(&assets.join("island")).unwrap();
        let trunks = Trunks::new(&island, &crate::read_text(assets.join("data/nature.ron")).unwrap());
        let trunk = trunks.around(island.place("beach").unwrap().as_vec3(), 60.0).next().unwrap();
        let middle = trunk.at.as_dvec3() + DVec3::Y * 1.5;
        let found = trunks.along(middle - DVec3::X * 20.0, middle + DVec3::X * 20.0, 3.0);
        assert!(found.iter().any(|(ends, _)| ends[0] == trunk.at.as_dvec3()));
        for ([foot, top], [thick, thin]) in found {
            assert!((foot.z - middle.z).abs() < 3.0 && (foot.x - middle.x).abs() < 23.0);
            assert!(top.y > foot.y && thick > thin);
        }
    }
}
