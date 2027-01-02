//! The trunks of trees, for whoever flies into one, and their crowns, for fire.

use std::ops::RangeInclusive;
use std::sync::Arc;

use glam::{DVec3, Vec2, Vec3};

use crate::here::Here;
use crate::island::{Island, Sees};
use crate::nature::{Nature, Sort, crown};
use crate::tile::{At, TILE, Tile};

/// Metres from side to side of the squares that trunks are sorted into.
const CELL: usize = 16;
/// Squares in a row of a tile.
const CELLS: usize = TILE / CELL;
/// How far from a trunk one still feels it. No dragon has a thicker chest.
const NEAR: f32 = 4.0;
/// The farthest that a crown reaches from the foot of its tree.
const WIDE: f32 = 12.0;
/// The thickest that any trunk may be.
const THICK: f32 = 2.5;
/// How far from its foot a trunk may lean.
const LEANS: f32 = 2.0;

#[derive(Clone, Copy, Debug)]
struct Trunk {
    at: Vec3,
    /// Metres that it leans to the east and south for each metre up.
    lean: Vec2,
    radius: f32,
    height: f32,
}

impl Trunk {
    /// Whether a point could be within some metres of it.
    fn touches(&self, p: Vec3, close: f32) -> bool {
        let up = p.y - self.at.y;
        let off = Vec2::new(p.x - self.at.x, p.z - self.at.z) - self.lean * up;
        up > -1.0 - close && up < self.height + close && off.length_squared() < (self.radius + close).powi(2)
    }

    /// The same for any point in a box. This says yes to a few more.
    fn passes(&self, [low, high]: [Vec3; 2], close: f32) -> bool {
        let ups = [low.y - self.at.y, high.y - self.at.y];
        let middle = ups.map(|up| Vec2::new(self.at.x, self.at.z) + self.lean * up);
        let wide = self.radius + close;
        let (west, east) = (middle[0].min(middle[1]) - wide, middle[0].max(middle[1]) + wide);
        let beside = west.x > high.x || west.y > high.z || east.x < low.x || east.y < low.z;
        !beside && ups[1] > -1.0 - close && ups[0] < self.height + close
    }
}

/// The leaves of a tree, as an egg around its trunk.
#[derive(Clone, Copy, Debug)]
pub struct Crown {
    /// The number of the tree, see [`Island::object`].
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

/// Things sorted into the squares of a tile.
#[derive(Debug)]
struct Sorted<T> {
    /// Where those of each square begin, and at the end how many there are.
    first: Vec<u32>,
    all: Vec<T>,
}

impl<T> Sorted<T> {
    fn new(tile: At, all: impl Iterator<Item = T>, at: impl Fn(&T) -> Vec3) -> Self {
        let corner = [tile.column, tile.row].map(|i| i32::from(i) * CELLS as i32);
        let inside = |x: f32, first: i32| (cell(x) - first).clamp(0, CELLS as i32 - 1) as usize;
        let place = |one: &T| inside(at(one).z, corner[1]) * CELLS + inside(at(one).x, corner[0]);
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

    /// Those in a part of a row of squares.
    fn row(&self, z: usize, x: RangeInclusive<usize>) -> &[T] {
        &self.all[self.first[z * CELLS + x.start()] as usize..self.first[z * CELLS + x.end() + 1] as usize]
    }
}

/// The trees of a tile.
#[derive(Debug)]
pub(crate) struct Grove {
    trunks: Sorted<Trunk>,
    /// The highest ground, water or trunk in each square.
    tops: Vec<f32>,
    crowns: Sorted<Crown>,
}

/// What is around a point, see [`Nearby::about`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    /// Nothing but air.
    Air,
    /// The ground or water, but no trunk.
    Ground,
    /// At least one trunk.
    Trunks,
}

/// What is close to the points in a box, for whoever asks about many of them. See [`Trunks::nearby`].
#[derive(Debug)]
pub struct Nearby {
    /// How high the land, its water and its trees are at most.
    top: f32,
    trunks: Vec<Trunk>,
}

impl Nearby {
    /// What could be within some metres of a point in that box, and not more metres than the box was asked for. This is
    /// quick, and never says too little.
    pub fn about(&self, p: DVec3, close: f32) -> About {
        let p = p.as_vec3();
        if p.y - close > self.top {
            About::Air
        } else if self.trunks.iter().any(|trunk| trunk.touches(p, close)) {
            About::Trunks
        } else {
            About::Ground
        }
    }
}

/// What has to be known about a kind of tree at the usual size: whether it is one that stops whoever flies into it,
/// the radius of its trunk, its height, and the radius of its crown as a share of that.
type Kind = (bool, f32, f32, Option<f32>);

pub struct Trunks {
    island: Arc<Island>,
    kinds: Vec<Kind>,
}

fn cell(x: f32) -> i32 {
    (x / CELL as f32).floor() as i32
}

impl Grove {
    fn new(at: At, tile: &Tile, kinds: &[Kind]) -> Self {
        let objects = &tile.objects;
        let upright = |lean: [f32; 2]| Vec2::from(lean) / (1.0 - Vec2::from(lean).length_squared()).max(0.1).sqrt();
        let trunks = objects.iter().filter_map(|object| {
            let (stops, radius, height, _) = *kinds.get(usize::from(object.kind))?;
            stops.then(|| Trunk {
                at: object.position.into(),
                lean: upright(object.lean),
                radius: (radius * object.scale).min(THICK),
                height: height * object.scale,
            })
        });
        let crowns = objects.iter().enumerate().filter_map(|(i, object)| {
            let (.., height, crown) = *kinds.get(usize::from(object.kind))?;
            let height = height * object.scale;
            let radius = crown? * height;
            Some(Crown { tree: Island::number(at, i), foot: object.position.into(), lean: upright(object.lean), height, radius })
        });
        let trunks = Sorted::new(at, trunks, |trunk| trunk.at);
        let mut tops = tile.tops(CELL);
        for (cell, top) in tops.iter_mut().enumerate() {
            let own = &trunks.all[trunks.first[cell] as usize..trunks.first[cell + 1] as usize];
            *top = own.iter().map(|trunk| trunk.at.y + trunk.height).fold(*top, f32::max);
        }
        Self { tops, trunks, crowns: Sorted::new(at, crowns, |crown| crown.foot) }
    }

    /// How high anything in a part of a row of squares is.
    #[inline]
    fn top(&self, z: usize, x: RangeInclusive<usize>) -> f32 {
        self.tops[z * CELLS + x.start()..=z * CELLS + x.end()].iter().copied().fold(f32::MIN, f32::max)
    }
}

impl Trunks {
    /// Young trees just bend, and rocks are a part of the land.
    pub fn new(island: &Arc<Island>, nature: &Nature) -> Self {
        let stops = |sort| matches!(sort, Sort::Grand | Sort::Pine | Sort::Broadleaf | Sort::Dead);
        let kinds = nature.objects.iter().map(|kind| (stops(kind.sort), kind.radius, kind.height, crown(kind.sort)));
        Self { island: island.clone(), kinds: kinds.collect() }
    }

    /// Goes through all rows of squares that are within some metres of a box, always in the same order.
    #[inline]
    fn rows(&self, tiles: &impl Sees, [low, high]: [Vec3; 2], reach: f32, mut each: impl FnMut(&Grove, usize, RangeInclusive<usize>)) {
        let (west, north) = (cell(low.x - reach), cell(low.z - reach));
        let (east, south) = (cell(high.x + reach), cell(high.z + reach));
        let side = CELLS as i32;
        let (first, last) = (west.div_euclid(side), east.div_euclid(side));
        for row in north.div_euclid(side)..=south.div_euclid(side) {
            let lines = (north - row * side).max(0) as usize..=(south - row * side).min(side - 1) as usize;
            let part = |column: i32| (west - column * side).max(0) as usize..=(east - column * side).min(side - 1) as usize;
            if first == last {
                self.grove(tiles, first, row, |grove| lines.for_each(|z| each(grove, z, part(first))));
                continue;
            }
            // One line of squares after the other, through all tiles.
            for z in lines {
                for column in first..=last {
                    self.grove(tiles, column, row, |grove| each(grove, z, part(column)));
                }
            }
        }
    }

    #[inline]
    fn grove(&self, tiles: &impl Sees, column: i32, row: i32, see: impl FnOnce(&Grove)) {
        tiles.see(column, row, |tile| {
            if let Some(tile) = tile {
                see(tile.grove.get_or_init(|| Grove::new(At::new(0, column, row), tile, &self.kinds)));
            }
        });
    }

    /// All crowns around a point. Ask [`Crown::holds`] whether it is inside.
    pub fn crowns(&self, p: DVec3) -> Vec<Crown> {
        let mut all = Vec::new();
        self.rows(&*self.island, [p.as_vec3(); 2], WIDE, |grove, z, x| all.extend_from_slice(grove.crowns.row(z, x)));
        all
    }

    /// The crowns that a point is in.
    pub fn over(&self, p: DVec3) -> Vec<Crown> {
        self.over_here(&Here::new(&self.island), p)
    }

    /// The same for whoever asks about many points.
    pub fn over_here(&self, here: &Here, p: DVec3) -> Vec<Crown> {
        let mut all = Vec::new();
        let p = p.as_vec3();
        self.rows(here, [p; 2], WIDE, |grove, z, x| all.extend(grove.crowns.row(z, x).iter().filter(|crown| crown.holds(p))));
        all
    }

    fn around(&self, p: Vec3, reach: f32, mut each: impl FnMut(&Trunk)) {
        self.rows(&*self.island, [p; 2], reach, |grove, z, x| grove.trunks.row(z, x).iter().for_each(&mut each));
    }

    /// How surrounded a point is by trees, from zero in open country to one in a thick wood.
    pub fn canopy(&self, p: DVec3) -> f32 {
        let p = p.as_vec3();
        let mut cover = 0.0;
        self.around(p, 36.0, |tree| {
            let high = (p.y - tree.at.y).clamp(0.0, tree.height);
            let distance = p.distance_squared(tree.at + Vec3::Y * high);
            let close = (1.0 - distance / (36.0 * 36.0)).max(0.0);
            cover += close * close * tree.height / 280.0;
        });
        cover.min(1.0)
    }

    /// The top of the highest tree within some metres of a point, seen from above.
    pub fn top(&self, p: DVec3, reach: f32) -> Option<f64> {
        let p = p.as_vec3();
        let mut top = f32::MIN;
        self.around(p, reach, |tree| {
            if Vec2::new(tree.at.x - p.x, tree.at.z - p.z).length_squared() < reach * reach {
                top = top.max(tree.at.y + tree.height);
            }
        });
        (top > f32::MIN).then_some(f64::from(top))
    }

    /// Metres to the bark of the nearest trunk, less than 0 inside it, and the way out.
    pub fn near(&self, p: DVec3) -> Option<(f32, Vec3)> {
        self.near_here(&Here::new(&self.island), p, NEAR)
    }

    /// What could be within some metres of the points in a box, apart from crags and caves.
    pub fn nearby(&self, here: &Here, around: [DVec3; 2], close: f32) -> Nearby {
        let around = around.map(|corner| corner.as_vec3());
        // The sea is everywhere.
        let mut near = Nearby { top: 0.0, trunks: Vec::new() };
        self.rows(here, around, close + THICK + LEANS, |grove, z, x| {
            let top = grove.top(z, x.clone());
            near.top = near.top.max(top);
            if around[0].y - close < top {
                near.trunks.extend(grove.trunks.row(z, x).iter().filter(|trunk| trunk.passes(around, close)));
            }
        });
        near
    }

    /// The same as [`Self::near`] for whoever asks about many points, and only needs to know of trunks that are closer than
    /// `most` metres.
    pub fn near_here(&self, here: &Here, p: DVec3, most: f32) -> Option<(f32, Vec3)> {
        let p = p.as_vec3();
        let most = most.min(NEAR);
        let reach = most.max(0.0) + THICK;
        let squares = (reach + LEANS).min(NEAR + THICK);
        let mut nearest: Option<(f32, Vec3)> = None;
        let mut each = |trunk: &Trunk| {
            let up = p.y - trunk.at.y;
            if up < -1.0 || up > trunk.height * 0.9 {
                return;
            }
            let off = Vec2::new(p.x - trunk.at.x, p.z - trunk.at.z) - trunk.lean * up;
            // Most are out of reach.
            if off.length_squared() > reach * reach {
                return;
            }
            let middle = off.length();
            let far = middle - trunk.radius * (1.0 - up.max(0.0) / trunk.height);
            if far < nearest.map_or(most, |(far, _)| far) {
                let out = if middle > 1e-3 { off / middle } else { Vec2::X };
                nearest = Some((far, Vec3::new(out.x, 0.0, out.y)));
            }
        };
        self.rows(here, [p; 2], squares, |grove, z, x| {
            // Over the trees there is nothing.
            if p.y < grove.top(z, x.clone()) {
                grove.trunks.row(z, x).iter().for_each(&mut each);
            }
        });
        nearest
    }
}
