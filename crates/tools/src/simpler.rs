//! Simpler shapes of a model with bones, for greater distances.
//!
//! Edges shrink to one of their ends, the ones that change the shape least first. Something small that hangs on nothing,
//! such as a horn or a scale, can also go as a whole. All corners that stay are corners of the full model, so every shape
//! uses the same ones and only has fewer triangles.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use glam::{DMat3, DVec3, Vec3};
use world::model::unpack_normal;
use world::skin::{Part, Skin};

/// Adds parts with about so many triangles for each level. The more `bends` is, the longer edges stay whose ends
/// follow different bones: they may be flat at rest and not in a pose.
///
/// `forms` are more shapes of the same corners that must not suffer, such as one with all horns that there are.
pub fn add(skin: &mut Skin, levels: &[usize], bends: f64, forms: &[Vec<Vec3>]) {
    if levels.is_empty() {
        return;
    }
    // A place where two materials meet has a corner for each, as one on a seam has, so nothing tears there.
    let materials: Vec<u32> = skin.parts.iter().flat_map(|part| std::iter::repeat_n(part.material, part.count as usize / 3)).collect();
    let mut mesh = Mesh::new(skin, bends, forms);
    assert_eq!(materials.len(), mesh.triangles.len(), "parts follow each other");
    for &triangles in levels {
        mesh.shrink(triangles);
        for material in 0..skin.materials.len().max(1) as u32 {
            let own = mesh.triangles.iter().zip(&materials).filter(|(_, own)| **own == material);
            let first = skin.indices.len() as u32;
            skin.indices.extend(own.filter_map(|(triangle, _)| *triangle).flatten());
            skin.parts.push(Part { material, first, count: skin.indices.len() as u32 - first });
        }
    }
}

/// How far a point is from many planes, squared and weighted by their triangles.
#[derive(Clone, Copy)]
struct Planes {
    a: DMat3,
    b: DVec3,
    c: f64,
}

impl Planes {
    /// The default of a matrix is not this. With that, edges cost more the farther they were from the middle of the
    /// model, and dragons had neither wings nor heads far away.
    const NONE: Self = Self { a: DMat3::ZERO, b: DVec3::ZERO, c: 0.0 };

    fn new(normal: DVec3, on: DVec3, weight: f64) -> Self {
        let d = -normal.dot(on);
        let a = DMat3::from_cols(normal * normal.x, normal * normal.y, normal * normal.z);
        Self { a: a * weight, b: normal * (d * weight), c: d * d * weight }
    }

    fn add(&mut self, other: &Self) {
        (self.a, self.b, self.c) = (self.a + other.a, self.b + other.b, self.c + other.c);
    }

    fn far(&self, p: DVec3) -> f64 {
        p.dot(self.a * p) + 2.0 * self.b.dot(p) + self.c
    }
}

/// How far the normals of a surface turn, squared and weighted by the triangles, for one direction of them. Between the
/// corners of a triangle they change evenly, and a simpler shape should leave that as it is.
#[derive(Clone, Copy)]
struct Turn {
    a: DMat3,
    b: DVec3,
    c: f64,
    /// Sums of how it changes along the surface, where it begins, and how much counts.
    run: DVec3,
    start: f64,
    weight: f64,
}

impl Turn {
    const NONE: Self = Self { a: DMat3::ZERO, b: DVec3::ZERO, c: 0.0, run: DVec3::ZERO, start: 0.0, weight: 0.0 };

    /// `own` are the numbers of the three corners in this direction.
    fn new([p, q, r]: [DVec3; 3], own: [f64; 3], weight: f64) -> Self {
        let (u, v) = (q - p, r - p);
        let across = u.cross(v);
        let run = ((own[1] - own[0]) * v.cross(across) + (own[2] - own[0]) * across.cross(u)) / across.length_squared();
        let start = own[0] - run.dot(p);
        let a = DMat3::from_cols(run * run.x, run * run.y, run * run.z);
        Self { a: a * weight, b: run * (start * weight), c: start * start * weight, run: run * weight, start: start * weight, weight }
    }

    fn add(&mut self, other: &Self) {
        (self.a, self.b, self.c) = (self.a + other.a, self.b + other.b, self.c + other.c);
        (self.run, self.start, self.weight) = (self.run + other.run, self.start + other.start, self.weight + other.weight);
    }

    /// What it costs to have a corner with this number there.
    fn far(&self, p: DVec3, own: f64) -> f64 {
        p.dot(self.a * p) + 2.0 * self.b.dot(p) + self.c - 2.0 * own * (self.run.dot(p) + self.start) + own * own * self.weight
    }
}

/// So many metres that a surface moves are as bad as a normal that turns by 60 degrees.
const TURNS: f64 = 0.1;

/// Places are positions, and one has several corners where the texture has a seam.
struct Mesh {
    /// The place of each corner.
    place: Vec<u32>,
    /// How many shapes there are: a male, a female, a young one, and whatever else counts.
    shapes: usize,
    /// Where each place is on each of them, one shape after the other for each place.
    at: Vec<DVec3>,
    planes: Vec<Planes>,
    /// The normal of each corner, and what it costs to change that.
    normals: Vec<DVec3>,
    turns: Vec<[Turn; 3]>,
    /// Corners. `None` for those that are gone.
    triangles: Vec<Option<[u32; 3]>>,
    /// The triangles around each place, also some that are gone.
    around: Vec<Vec<u32>>,
    /// Counts the changes of each place, so that old plans are known.
    changes: Vec<u32>,
    /// The bones that each place follows, and how much.
    bones: Vec<[(u8, f32); 4]>,
    /// See [`add`].
    bends: f64,
    /// The triangles of everything that hangs on nothing else, and what it costs to leave it out.
    pieces: Vec<(Vec<u32>, f64)>,
}

impl Mesh {
    fn new(skin: &Skin, bends: f64, forms: &[Vec<Vec3>]) -> Self {
        let all = 3 + forms.len();
        // Horns that no known animal has are a point there, so their corners only have places in the other forms.
        let grown: HashSet<u32> = skin.varied.iter().flat_map(|varied| varied.grain.iter().map(|grain| grain.corner)).collect();
        let mut places = HashMap::new();
        let mut at = Vec::new();
        let mut bones = Vec::new();
        let mut place = Vec::new();
        for (i, ((male, female), young)) in skin.corners.iter().zip(&skin.female).zip(&skin.young).enumerate() {
            let known = [male.position, female.position, young.position].into_iter().map(Vec3::from);
            let shapes: Vec<Vec3> = known.chain(forms.iter().map(|form| form[i])).collect();
            // Without a sum, 0 and -0 would be two places.
            let own = if grown.contains(&(i as u32)) { all } else { 3 };
            let key: Vec<[u32; 3]> = shapes[..own].iter().map(|p| p.to_array().map(|x| (x + 0.0).to_bits())).collect();
            place.push(*places.entry(key).or_insert_with(|| {
                at.extend(shapes.iter().map(|p| p.as_dvec3()));
                bones.push([0, 1, 2, 3].map(|i| (male.bones[i], f32::from(male.weights[i]) / 255.0)));
                bones.len() as u32 - 1
            }));
        }
        let mut mesh = Self {
            place,
            shapes: all,
            planes: vec![Planes::NONE; at.len()],
            normals: skin.corners.iter().map(|corner| unpack_normal(corner.normal).as_dvec3()).collect(),
            turns: vec![[Turn::NONE; 3]; skin.corners.len()],
            around: vec![Vec::new(); bones.len()],
            changes: vec![0; bones.len()],
            at,
            bones,
            bends,
            pieces: Vec::new(),
            triangles: skin.indices.as_chunks::<3>().0.iter().map(|&t| Some(t)).collect(),
        };
        let mut edges: HashMap<[u32; 2], (u32, u32)> = HashMap::new();
        for i in 0..mesh.triangles.len() {
            let places = mesh.places(i as u32).expect("nothing is gone yet");
            for k in 0..3 {
                mesh.around[places[k] as usize].push(i as u32);
                let (a, b) = (places[k], places[(k + 1) % 3]);
                edges.entry([a.min(b), a.max(b)]).or_insert((i as u32, 0)).1 += 1;
            }
            for shape in 0..all {
                let area = mesh.area(places, shape);
                let planes = Planes::new(area.normalize_or_zero(), mesh.at(places[0], shape), area.length());
                places.iter().for_each(|&place| mesh.planes[place as usize * all + shape].add(&planes));
            }
            let (corners, area) = (mesh.triangles[i].expect("nothing is gone yet"), mesh.area(places, 0).length());
            // Horns that it doesn't have are only a point.
            if area > 1e-10 {
                for way in 0..3 {
                    let own = corners.map(|corner| mesh.normals[corner as usize][way]);
                    let turn = Turn::new(places.map(|place| mesh.at(place, 0)), own, area * TURNS * TURNS);
                    corners.iter().for_each(|&corner| mesh.turns[corner as usize][way].add(&turn));
                }
            }
        }
        // A plane that stands on each open edge keeps the edge in its place.
        for ([a, b], (triangle, count)) in edges {
            if count == 1 {
                let places = mesh.places(triangle).expect("nothing is gone yet");
                for shape in 0..all {
                    let [p, q] = [a, b].map(|place| mesh.at(place, shape));
                    let normal = mesh.area(places, shape).cross(q - p).normalize_or_zero();
                    let planes = Planes::new(normal, p, (q - p).length_squared() * 10.0);
                    [a, b].iter().for_each(|&place| mesh.planes[place as usize * all + shape].add(&planes));
                }
            }
        }
        mesh.pieces = mesh.apart();
        mesh
    }

    /// Finds the pieces. Edges alone would leave four triangles of each horn and scale. Dragons have so many of them,
    /// most of them hidden, that wings and heads had to go instead.
    fn apart(&self) -> Vec<(Vec<u32>, f64)> {
        let mut seen = vec![false; self.triangles.len()];
        let mut pieces = Vec::new();
        for first in 0..self.triangles.len() {
            if std::mem::replace(&mut seen[first], true) {
                continue;
            }
            let mut piece = vec![first as u32];
            let mut next = 0;
            while let Some(&triangle) = piece.get(next) {
                next += 1;
                for place in self.places(triangle).into_iter().flatten() {
                    for &other in &self.around[place as usize] {
                        if !std::mem::replace(&mut seen[other as usize], true) {
                            piece.push(other);
                        }
                    }
                }
            }
            let cost = (0..self.shapes).map(|shape| self.spread(&piece, shape)).sum();
            pieces.push((piece, cost));
        }
        pieces
    }

    /// What it would cost to shrink a piece to the point in its middle.
    fn spread(&self, piece: &[u32], shape: usize) -> f64 {
        let all: Vec<(DVec3, f64)> = (piece.iter().filter_map(|&triangle| self.places(triangle)))
            .map(|places| (places.map(|place| self.at(place, shape)).iter().sum::<DVec3>() / 3.0, self.area(places, shape).length()))
            .collect();
        let whole: f64 = all.iter().map(|(_, area)| area).sum();
        let middle = all.iter().map(|(at, area)| *at * *area).sum::<DVec3>() / whole.max(1e-12);
        all.iter().map(|(at, area)| at.distance_squared(middle) * area).sum()
    }

    fn at(&self, place: u32, shape: usize) -> DVec3 {
        self.at[place as usize * self.shapes + shape]
    }

    /// Those of a place, one for each shape.
    fn of<'a, T>(&self, all: &'a [T], place: u32) -> &'a [T] {
        &all[place as usize * self.shapes..][..self.shapes]
    }

    fn places(&self, triangle: u32) -> Option<[u32; 3]> {
        self.triangles[triangle as usize].map(|corners| corners.map(|corner| self.place[corner as usize]))
    }

    /// The normal of a triangle, as long as twice its area.
    fn area(&self, places: [u32; 3], shape: usize) -> DVec3 {
        let [a, b, c] = places.map(|place| self.at(place, shape));
        (b - a).cross(c - a)
    }

    fn cost(&self, from: u32, to: u32) -> f64 {
        let both = self.of(&self.planes, from).iter().zip(self.of(&self.planes, to)).zip(self.of(&self.at, to));
        both.map(|((a, b), at)| a.far(*at) + b.far(*at)).sum::<f64>().max(0.0) + self.bent(from, to) + self.turned(from, to)
    }

    /// What it costs that the light on the surface changes. Without this, large parts of a wing ended in its rim, where
    /// normals look sideways, and were as dark or bright as the rim.
    fn turned(&self, from: u32, to: u32) -> f64 {
        let mut pairs = Vec::new();
        for &triangle in &self.around[from as usize] {
            let (Some(corners), Some(places)) = (self.triangles[triangle as usize], self.places(triangle)) else { continue };
            let corner = |of: u32| places.iter().position(|&place| place == of).map(|k| corners[k]);
            if let (Some(own), Some(other)) = (corner(from), corner(to))
                && !pairs.contains(&(own, other))
            {
                pairs.push((own, other));
            }
        }
        let far = |&(own, other): &(u32, u32)| -> f64 {
            let (at, normal) = (self.at(to, 0), self.normals[other as usize].to_array());
            let both = self.turns[own as usize].iter().zip(&self.turns[other as usize]).zip(normal);
            both.map(|((a, b), normal)| a.far(at, normal) + b.far(at, normal)).sum()
        };
        pairs.iter().map(far).sum::<f64>().max(0.0)
    }

    /// What it costs that both ends of an edge follow different bones.
    fn bent(&self, from: u32, to: u32) -> f64 {
        if self.bends == 0.0 {
            return 0.0;
        }
        let [a, b] = [from, to].map(|place| &self.bones[place as usize]);
        let share = |of: &[(u8, f32); 4], bone: u8| of.iter().filter(|(own, _)| *own == bone).map(|(_, much)| much).sum::<f32>();
        // From 0 to 1, if none of the bones is the same.
        let apart = 1.0 - a.iter().map(|&(bone, much)| much.min(share(b, bone))).sum::<f32>();
        let far = self.at(from, 0).distance(self.at(to, 0)) * f64::from(apart.max(0.0)) * self.bends;
        far * far * self.weight(from)
    }

    /// The triangles that count for a place.
    fn weight(&self, place: u32) -> f64 {
        self.of(&self.planes, place).iter().map(|planes| planes.a.x_axis.x + planes.a.y_axis.y + planes.a.z_axis.z).sum()
    }

    /// The corners that `from` has now and those of `to` that take their place, if the edge between them can shrink
    /// without a fold or a tear.
    fn plan(&self, from: u32, to: u32) -> Option<Vec<(u32, u32)>> {
        let mut swaps: Vec<(u32, u32)> = Vec::new();
        let mut stay = Vec::new();
        let mut shared = 0;
        let mut neighbours = [Vec::new(), Vec::new()];
        for (own, list) in [from, to].into_iter().zip(&mut neighbours) {
            for &triangle in &self.around[own as usize] {
                list.extend(self.places(triangle).into_iter().flatten().filter(|&place| place != from && place != to));
            }
            list.sort_unstable();
            list.dedup();
        }
        for &triangle in &self.around[from as usize] {
            let (Some(corners), Some(places)) = (self.triangles[triangle as usize], self.places(triangle)) else { continue };
            let own = corners[places.iter().position(|&place| place == from)?];
            if let Some(k) = places.iter().position(|&place| place == to) {
                shared += 1;
                if !swaps.contains(&(own, corners[k])) {
                    swaps.push((own, corners[k]));
                }
            } else {
                stay.push((own, places));
            }
        }
        // More common neighbours than common triangles would fold two sheets together.
        let common = neighbours[0].iter().filter(|place| neighbours[1].binary_search(place).is_ok()).count();
        let mut own: Vec<u32> = swaps.iter().map(|swap| swap.0).collect();
        own.sort_unstable();
        own.dedup();
        if common != shared || own.len() != swaps.len() {
            return None;
        }
        for (corner, places) in stay {
            // This side of the seam has no corner there.
            swaps.iter().find(|swap| swap.0 == corner)?;
            for shape in 0..self.shapes {
                let before = self.area(places, shape);
                // Horns that this shape doesn't have are only a point there.
                if before.length_squared() < 1e-16 {
                    continue;
                }
                let after = self.area(places.map(|place| if place == from { to } else { place }), shape);
                if before.dot(after) < 0.25 * before.length() * after.length() || after.length_squared() < 1e-16 {
                    return None;
                }
            }
        }
        Some(swaps)
    }

    fn shrink(&mut self, triangles: usize) {
        let mut left = self.triangles.iter().flatten().count();
        let mut plans = BinaryHeap::new();
        for from in 0..self.around.len() as u32 {
            self.weigh(from, &mut plans);
        }
        for (i, (_, cost)) in self.pieces.iter().enumerate() {
            plans.push(Reverse((cost.to_bits(), i as u32, WHOLE, [0; 2])));
        }
        while left > triangles {
            let Some(Reverse((_, from, to, changes))) = plans.pop() else { break };
            if to == WHOLE {
                let (piece, _) = &self.pieces[from as usize];
                left -= piece.iter().filter(|&&triangle| self.triangles[triangle as usize].take().is_some()).count();
                continue;
            }
            if changes != [self.changes[from as usize], self.changes[to as usize]] {
                continue;
            }
            let Some(swaps) = self.plan(from, to) else { continue };
            for triangle in std::mem::take(&mut self.around[from as usize]) {
                let (Some(corners), Some(places)) = (self.triangles[triangle as usize], self.places(triangle)) else { continue };
                if places.contains(&to) {
                    self.triangles[triangle as usize] = None;
                    left -= 1;
                    continue;
                }
                let swapped = |corner| swaps.iter().find(|swap| swap.0 == corner).map_or(corner, |swap| swap.1);
                self.triangles[triangle as usize] = Some(corners.map(swapped));
                self.around[to as usize].push(triangle);
            }
            let planes = self.of(&self.planes, from).to_vec();
            self.planes[to as usize * self.shapes..].iter_mut().zip(&planes).for_each(|(own, new)| own.add(new));
            for (own, other) in swaps {
                let turns = self.turns[own as usize];
                self.turns[other as usize].iter_mut().zip(&turns).for_each(|(own, new)| own.add(new));
            }
            self.changes[from as usize] += 1;
            self.changes[to as usize] += 1;
            let mut near: Vec<u32> = self.around[to as usize].iter().filter_map(|&triangle| self.places(triangle)).flatten().collect();
            near.sort_unstable();
            near.dedup();
            for place in near {
                self.weigh(place, &mut plans);
            }
        }
    }

    /// Plans to shrink each edge that begins at a place.
    fn weigh(&self, from: u32, plans: &mut BinaryHeap<Plan>) {
        let around = &self.around[from as usize];
        let mut near: Vec<u32> = around.iter().filter_map(|&triangle| self.places(triangle)).flatten().collect();
        near.sort_unstable();
        near.dedup();
        for to in near.into_iter().filter(|&to| to != from) {
            // Costs are not negative, and then the order of their bits is that of the numbers.
            let cost = self.cost(from, to).to_bits();
            plans.push(Reverse((cost, from, to, [self.changes[from as usize], self.changes[to as usize]])));
        }
    }
}

/// The cost, an edge from its end that goes to the one that stays, and how often each had changed. Or a piece and [`WHOLE`].
type Plan = Reverse<(u64, u32, u32, [u32; 2])>;
/// In place of an end: the whole piece goes.
const WHOLE: u32 = u32::MAX;

/// How far most of the surface of a full model is from a simpler shape, in metres, as the renderer wants to know it.
pub fn off(skin: &Skin, full: &[Part], simple: &[Part]) -> f32 {
    let at = |i: u32| Vec3::from(skin.corners[i as usize].position);
    let of = |parts: &[Part]| -> Vec<[Vec3; 3]> {
        let indices = parts.iter().flat_map(|part| &skin.indices[part.first as usize..][..part.count as usize]);
        let corners: Vec<Vec3> = indices.map(|&i| at(i)).collect();
        // Horns that this one doesn't have are only a point.
        corners.as_chunks::<3>().0.iter().filter(|[a, b, c]| (b - a).cross(c - a).length_squared() > 1e-16).copied().collect()
    };
    let (full, simple) = (of(full), of(simple));
    let areas: Vec<f32> = full.iter().map(|[a, b, c]| (b - a).cross(c - a).length()).collect();
    const POINTS: usize = 2000;
    let (step, mut sum) = (areas.iter().sum::<f32>() / POINTS as f32, 0.0);
    let mut far = Vec::with_capacity(POINTS);
    for ([a, b, c], area) in full.iter().zip(&areas) {
        sum += area;
        while sum > step {
            sum -= step;
            let middle = (a + b + c) / 3.0;
            far.push(simple.iter().map(|triangle| to_triangle(middle, *triangle)).fold(f32::MAX, f32::min));
        }
    }
    far.sort_by(f32::total_cmp);
    far[far.len() * 9 / 10]
}

/// Metres from a point to a triangle.
fn to_triangle(p: Vec3, [a, b, c]: [Vec3; 3]) -> f32 {
    let normal = (b - a).cross(c - a);
    let inside = [(a, b), (b, c), (c, a)].iter().all(|(from, to)| (to - from).cross(p - from).dot(normal) >= 0.0);
    if inside {
        return (p - a).dot(normal.normalize_or_zero()).abs();
    }
    let edge = |from: Vec3, to: Vec3| {
        let along = to - from;
        p.distance(from + along * ((p - from).dot(along) / along.length_squared().max(1e-12)).clamp(0.0, 1.0))
    };
    edge(a, b).min(edge(b, c)).min(edge(c, a))
}

#[cfg(test)]
mod tests {
    use world::model::pack_normal;
    use world::skin::{Corner, Shape};

    use super::*;

    /// A ball with a seam, where the corners of the first and the last column lie in the same places.
    fn ball(across: u32, down: u32) -> Skin {
        let mut skin = Skin::default();
        for y in 0..=down {
            for x in 0..=across {
                let (u, v) = (x as f32 / across as f32, y as f32 / down as f32);
                let (long, high) = (u * std::f32::consts::TAU, v * std::f32::consts::PI);
                let long = if x == across { 0.0 } else { long };
                let ring = if y == 0 || y == down { 0.0 } else { high.sin() };
                let p = [ring * long.cos(), high.cos(), ring * long.sin()];
                skin.corners.push(Corner { position: p, uv: [u, v], ..Default::default() });
                let shape = |size: f32| Shape { position: p.map(|x| x * size), normal: [0; 2] };
                skin.female.push(shape(0.9));
                skin.young.push(shape(1.1));
            }
        }
        for y in 0..down {
            for x in 0..across {
                let i = y * (across + 1) + x;
                let (east, south) = (i + 1, i + across + 1);
                if y > 0 {
                    skin.indices.extend([i, east, south + 1]);
                }
                if y < down - 1 {
                    skin.indices.extend([i, south + 1, south]);
                }
            }
        }
        skin.parts.push(Part { material: 0, first: 0, count: skin.indices.len() as u32 });
        skin
    }

    /// Puts another model beside one, so many times as large.
    fn beside(all: &mut Skin, other: &Skin, size: f32, at: Vec3) {
        let first = all.corners.len() as u32;
        let place = |p: [f32; 3]| (Vec3::from(p) * size + at).to_array();
        all.corners.extend(other.corners.iter().map(|own| Corner { position: place(own.position), ..*own }));
        all.female.extend(other.female.iter().map(|own| Shape { position: place(own.position), ..*own }));
        all.young.extend(other.young.iter().map(|own| Shape { position: place(own.position), ..*own }));
        all.indices.extend(other.indices.iter().map(|i| i + first));
        all.parts = vec![Part { material: 0, first: 0, count: all.indices.len() as u32 }];
    }

    /// How many triangles of a part lie within 2 m of a place.
    fn near(skin: &Skin, part: &Part, place: Vec3) -> usize {
        let all = skin.indices[part.first as usize..][..part.count as usize].as_chunks::<3>().0;
        all.iter().filter(|t| Vec3::from(skin.corners[t[0] as usize].position).distance(place) < 2.0).count()
    }

    /// Wings and heads are far from the middle of a dragon, and were gone first.
    #[test]
    fn it_does_not_matter_where_something_is() {
        let (ball, far) = (ball(32, 16), Vec3::new(40.0, 0.0, 0.0));
        let mut skin = Skin::default();
        beside(&mut skin, &ball, 1.0, Vec3::ZERO);
        beside(&mut skin, &ball, 1.0, far);
        add(&mut skin, &[400], 0.0, &[]);
        let [here, there] = [Vec3::ZERO, far].map(|place| near(&skin, &skin.parts[1], place));
        assert!(here.abs_diff(there) < 40, "{here} and {there}");
    }

    /// Horns that nobody can see far away must not take the triangles of what everybody sees.
    #[test]
    fn small_things_go_as_a_whole() {
        let mut skin = Skin::default();
        beside(&mut skin, &ball(32, 16), 1.0, Vec3::ZERO);
        let tiny = ball(4, 3);
        for i in 0..100 {
            beside(&mut skin, &tiny, 0.01, Vec3::new(10.0 + i as f32, 0.0, 0.0));
        }
        add(&mut skin, &[200], 0.0, &[]);
        let all = skin.parts[1].count as usize / 3;
        let large = near(&skin, &skin.parts[1], Vec3::ZERO);
        assert!(large > 150 && all <= 200, "{large} of {all}");
    }

    /// The thin rim of a plate looks sideways. Its large sides must not end in it, or they are lit as if they did too.
    #[test]
    fn a_plate_is_not_lit_like_its_rim() {
        const AROUND: u32 = 48;
        // Over the plate to its edge, around the rim, and back below.
        let over = (1..=10).map(|i| (i as f32 * 0.1, 0.005, Vec3::Y));
        let line: Vec<(f32, f32, Vec3)> =
            over.clone().chain([(1.005, 0.0, Vec3::X)]).chain(over.rev().map(|(far, high, _)| (far, -high, Vec3::NEG_Y))).collect();
        let mut skin = Skin::default();
        for i in 0..AROUND {
            let turn = glam::Quat::from_rotation_y(i as f32 / AROUND as f32 * std::f32::consts::TAU);
            for &(far, high, normal) in &line {
                let (position, normal) = ((turn * Vec3::new(far, high, 0.0)).to_array(), pack_normal(turn * normal));
                skin.corners.push(Corner { position, normal, ..Default::default() });
                skin.female.push(Shape { position, normal });
                skin.young.push(Shape { position, normal });
            }
        }
        let wide = line.len() as u32;
        for i in 0..AROUND {
            let (here, next) = (i * wide, (i + 1) % AROUND * wide);
            for x in 0..wide - 1 {
                skin.indices.extend([here + x, here + x + 1, next + x, here + x + 1, next + x + 1, next + x]);
            }
        }
        skin.parts.push(Part { material: 0, first: 0, count: skin.indices.len() as u32 });
        add(&mut skin, &[36], 0.0, &[]);
        let (mut whole, mut fits) = (0.0, 0.0);
        for t in skin.indices[skin.parts[1].first as usize..].as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| Vec3::from(skin.corners[i as usize].position));
            let face = (b - a).cross(c - a);
            let normals: Vec3 = t.iter().map(|&i| unpack_normal(skin.corners[i as usize].normal)).sum();
            whole += face.length();
            fits += face.dot(normals / 3.0).abs();
        }
        // Without `turned` it is 0.63.
        assert!(fits / whole > 0.7, "{}", fits / whole);
    }

    /// These are the files that the game loads, so this also finds old ones.
    #[test]
    fn dragons_and_sheep_keep_their_parts_far_away() {
        for name in ["dragon", "sheep"] {
            let skin = Skin::load(format!("../../assets/models/{name}.skin")).unwrap();
            let size = |part: &Part| -> f32 {
                let all = skin.indices[part.first as usize..][..part.count as usize].as_chunks::<3>().0;
                let of = |t: &[u32; 3]| {
                    let [a, b, c] = t.map(|i| Vec3::from(skin.corners[i as usize].position));
                    (b - a).cross(c - a).length()
                };
                all.iter().map(of).sum()
            };
            let mut levels = skin.parts.chunks(skin.materials.len());
            let full = levels.next().unwrap();
            for (i, level) in levels.enumerate() {
                for (whole, part) in full.iter().zip(level) {
                    let share = size(part) / size(whole);
                    // Horns and eyes are small, and partly hidden, so many of them may go.
                    let file = &skin.materials[whole.material as usize].male.color;
                    let least = if file.contains("hard") || file.contains("eye") { 0.3 } else { 0.7 };
                    assert!(share > least, "{name}, shape {}: {share:.2} of material {} is left", i + 1, whole.material);
                }
            }
        }
    }

    #[test]
    fn a_ball_stays_a_closed_ball() {
        let mut skin = ball(48, 24);
        let full = skin.indices.len();
        add(&mut skin, &[800, 200], 0.0, &[]);
        assert_eq!(skin.parts.len(), 3);
        for part in &skin.parts[1..] {
            let indices = &skin.indices[part.first as usize..][..part.count as usize];
            assert!(indices.len() < full / 2);
            let at = |i: u32| Vec3::from(skin.corners[i as usize].position);
            let mut edges: HashMap<[[u32; 3]; 2], i32> = HashMap::new();
            let mut volume = 0.0;
            for t in indices.as_chunks::<3>().0 {
                volume += at(t[0]).dot(at(t[1]).cross(at(t[2]))) / 6.0;
                for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                    let [a, b] = [t[a], t[b]].map(|i| (at(i) + 0.0).to_array().map(f32::to_bits));
                    if a < b { *edges.entry([a, b]).or_default() += 1 } else { *edges.entry([b, a]).or_default() -= 1 }
                }
                // No triangle reaches over the seam from one side of the picture to the other.
                let us = [t[0], t[1], t[2]].map(|i| skin.corners[i as usize].uv[0]);
                let wide = us.iter().fold(0.0f32, |w, a| us.iter().fold(w, |w, b| w.max((a - b).abs())));
                assert!(wide < 0.9, "{us:?}");
            }
            assert!(edges.values().all(|&count| count == 0), "it has a hole");
            let whole = 4.0 / 3.0 * std::f32::consts::PI;
            assert!((volume.abs() / whole - 1.0).abs() < 0.12, "{volume} of {whole}");
        }
    }
}
