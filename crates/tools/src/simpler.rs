//! Simpler shapes of a model with bones, for greater distances.
//!
//! Edges shrink to one of their ends, the ones that change the shape least first. All corners that stay are
//! corners of the full model, so every shape uses the same ones and only has fewer triangles.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use glam::{DMat3, DVec3, Vec3};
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
#[derive(Clone, Copy, Default)]
struct Planes {
    a: DMat3,
    b: DVec3,
    c: f64,
}

impl Planes {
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

/// Places are positions, and one has several corners where the texture has a seam.
struct Mesh {
    /// The place of each corner.
    place: Vec<u32>,
    /// How many shapes there are: a male, a female, a young one, and whatever else counts.
    shapes: usize,
    /// Where each place is on each of them, one shape after the other for each place.
    at: Vec<DVec3>,
    planes: Vec<Planes>,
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
            planes: vec![Default::default(); at.len()],
            around: vec![Vec::new(); bones.len()],
            changes: vec![0; bones.len()],
            at,
            bones,
            bends,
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
        mesh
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
        both.map(|((a, b), at)| a.far(*at) + b.far(*at)).sum::<f64>().max(0.0) + self.bent(from, to)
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
        while left > triangles {
            let Some(Reverse((_, from, to, changes))) = plans.pop() else { break };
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

/// The cost, an edge from its end that goes to the one that stays, and how often each had changed.
type Plan = Reverse<(u64, u32, u32, [u32; 2])>;

#[cfg(test)]
mod tests {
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
