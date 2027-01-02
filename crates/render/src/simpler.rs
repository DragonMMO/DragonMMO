//! Simpler forms of rocks, for what is far away. Corners move into their neighbours, always where that changes the form least.

use std::collections::HashMap;

use glam::{DMat3, DVec3, IVec3, Vec3};

use crate::nature::{Loose, Shape};

/// How far a point is from many planes, squared and weighted by their triangles.
#[derive(Clone, Copy)]
pub struct Planes {
    a: DMat3,
    b: DVec3,
    c: f64,
}

impl Planes {
    /// The default of a matrix is not this. With that, edges cost more the farther they were from the middle of the
    /// model, and dragons had neither wings nor heads far away.
    pub const NONE: Self = Self { a: DMat3::ZERO, b: DVec3::ZERO, c: 0.0 };

    pub fn new(normal: DVec3, on: DVec3, weight: f64) -> Self {
        let d = -normal.dot(on);
        let a = DMat3::from_cols(normal * normal.x, normal * normal.y, normal * normal.z);
        Self { a: a * weight, b: normal * (d * weight), c: d * d * weight }
    }

    pub fn add(&mut self, other: &Self) {
        (self.a, self.b, self.c) = (self.a + other.a, self.b + other.b, self.c + other.c);
    }

    /// How much all of them weigh together.
    pub fn weight(&self) -> f64 {
        self.a.x_axis.x + self.a.y_axis.y + self.a.z_axis.z
    }

    pub fn far(&self, p: DVec3) -> f64 {
        p.dot(self.a * p) + 2.0 * self.b.dot(p) + self.c
    }
}

/// A rock whose corners are put together where they only differ in how they look.
struct Rock<'a> {
    corners: &'a [Loose],
    /// The place of each corner, and where the places are.
    place: Vec<usize>,
    at: Vec<DVec3>,
    planes: Vec<Planes>,
    triangles: Vec<[u32; 3]>,
}

/// What a move costs, from which place, and to which one.
type Move = (f64, usize, usize);

impl<'a> Rock<'a> {
    fn new(shape: &'a Shape) -> Self {
        let (mut known, mut at) = (HashMap::new(), Vec::new());
        let place = |corner: &Loose| {
            // Half a millimetre.
            let cell: IVec3 = (corner.position * 2000.0).round().as_ivec3();
            *known.entry(cell).or_insert_with(|| {
                at.push(corner.position.as_dvec3());
                at.len() - 1
            })
        };
        let place: Vec<usize> = shape.corners.iter().map(place).collect();
        let mut rock =
            Self { corners: &shape.corners, planes: vec![Planes::NONE; at.len()], place, at, triangles: shape.triangles.clone() };
        rock.triangles = shape.triangles.iter().copied().filter(|t| rock.is_whole(t)).collect();
        let mut sides: HashMap<[usize; 2], u32> = HashMap::new();
        for i in 0..rock.triangles.len() {
            let t = rock.triangles[i];
            let normal = rock.normal(&t);
            let plane = Planes::new(normal.normalize_or_zero(), rock.at[rock.place[t[0] as usize]], normal.length());
            for (a, b) in rock.sides(&t) {
                rock.planes[a].add(&plane);
                *sides.entry([a.min(b), a.max(b)]).or_default() += 1;
            }
        }
        // An open side has to stay where it is. So it counts as if a wall stood on it.
        for i in 0..rock.triangles.len() {
            let t = rock.triangles[i];
            for (a, b) in rock.sides(&t).into_iter().filter(|&(a, b)| sides[&[a.min(b), a.max(b)]] == 1) {
                let along = rock.at[b] - rock.at[a];
                let wall = Planes::new(along.cross(rock.normal(&t)).normalize_or_zero(), rock.at[a], along.length_squared());
                rock.planes[a].add(&wall);
                rock.planes[b].add(&wall);
            }
        }
        rock
    }

    fn sides(&self, t: &[u32; 3]) -> [(usize, usize); 3] {
        let [a, b, c] = t.map(|i| self.place[i as usize]);
        [(a, b), (b, c), (c, a)]
    }

    /// Whether it has three different places.
    fn is_whole(&self, t: &[u32; 3]) -> bool {
        self.sides(t).iter().all(|(a, b)| a != b)
    }

    /// As long as the triangle is large.
    fn normal(&self, t: &[u32; 3]) -> DVec3 {
        let [a, b, c] = t.map(|i| self.at[self.place[i as usize]]);
        (b - a).cross(c - a) * 0.5
    }

    /// Whether a triangle turns over if its corner at `from` goes to `to`.
    fn turns(&self, t: &[u32; 3], from: usize, to: usize) -> bool {
        let [a, b, c] = t.map(|i| self.at[if self.place[i as usize] == from { to } else { self.place[i as usize] }]);
        let (before, after) = (self.normal(t), (b - a).cross(c - a) * 0.5);
        before.dot(after) < 0.25 * before.length() * after.length()
    }

    /// The best move, if there is one. Of those that cost the same it is always the same one.
    fn best(&self) -> Option<Move> {
        let mut around: Vec<Vec<usize>> = vec![Vec::new(); self.at.len()];
        for (i, t) in self.triangles.iter().enumerate() {
            self.sides(t).iter().for_each(|&(a, _)| around[a].push(i));
        }
        let mut best: Option<Move> = None;
        let sides = self.triangles.iter().flat_map(|t| self.sides(t));
        for (from, to) in sides.flat_map(|(a, b)| [(a, b), (b, a)]) {
            let costs = self.planes[from].far(self.at[to]) + self.planes[to].far(self.at[to]);
            if best.is_some_and(|best| best.0 <= costs) {
                continue;
            }
            let stays = |t: &&[u32; 3]| t.iter().all(|&i| self.place[i as usize] != to);
            if around[from].iter().map(|&i| &self.triangles[i]).filter(stays).all(|t| !self.turns(t, from, to)) {
                best = Some((costs, from, to));
            }
        }
        best
    }

    fn take(&mut self, (_, from, to): Move) {
        let planes = self.planes[from];
        self.planes[to].add(&planes);
        // Of the corners there, the one that looks most like the old one.
        let there: Vec<u32> = (0..self.corners.len() as u32).filter(|&i| self.place[i as usize] == to).collect();
        let alike =
            |a: &Loose, b: &Loose| a.normal.dot(b.normal) - a.uv.distance(b.uv) - f32::from(u8::from(a.material != b.material)) * 10.0;
        for i in 0..self.triangles.len() {
            for j in 0..3 {
                let old = self.triangles[i][j] as usize;
                if self.place[old] == from {
                    let like = |i: &u32| alike(&self.corners[*i as usize], &self.corners[old]);
                    self.triangles[i][j] = there.iter().copied().max_by(|a, b| like(a).total_cmp(&like(b))).expect("a place has corners");
                }
            }
        }
        let triangles = std::mem::take(&mut self.triangles);
        self.triangles = triangles.into_iter().filter(|t| self.is_whole(t)).collect();
    }

    fn shape(&self) -> Shape {
        let (mut shape, mut known) = (Shape::default(), HashMap::new());
        for t in &self.triangles {
            shape.triangles.push(t.map(|i| {
                *known.entry(i).or_insert_with(|| {
                    shape.corners.push(self.corners[i as usize]);
                    shape.corners.len() as u32 - 1
                })
            }));
        }
        // A corner that stays may have looked elsewhere than the large triangles that it has now, and they would be black.
        let mut faces = vec![Vec3::ZERO; shape.corners.len()];
        for &t in &shape.triangles {
            let [a, b, c] = t.map(|i| shape.corners[i as usize].position);
            t.iter().for_each(|&i| faces[i as usize] += (b - a).cross(c - a));
        }
        for (corner, face) in shape.corners.iter_mut().zip(faces) {
            corner.normal = face.normalize_or(corner.normal);
        }
        shape
    }
}

/// A form may lose so much of its surface.
const LOSES: f32 = 0.15;

fn surface(shape: &Shape) -> f32 {
    let at = |i: u32| shape.corners[i as usize].position;
    shape.triangles.iter().map(|&[a, b, c]| (at(b) - at(a)).cross(at(c) - at(a)).length() / 2.0).sum()
}

/// Forms with half as many triangles each, down to `least` or until too little is left of it. What they lose, they get back
/// by growing, so they cover as much as before.
pub(crate) fn simpler(shape: &Shape, least: usize) -> Vec<Shape> {
    let (mut rock, mut all, whole) = (Rock::new(shape), Vec::new(), surface(shape));
    let mut target = shape.triangles.len() / 2;
    while target >= least {
        while rock.triangles.len() > target {
            let Some(best) = rock.best() else { return all };
            rock.take(best);
        }
        let mut form = rock.shape();
        let left = surface(&form) / whole;
        if left < 1.0 - LOSES {
            break;
        }
        let middle = form.corners.iter().map(|corner| corner.position).sum::<Vec3>() / form.corners.len() as f32;
        let grows = left.sqrt().recip();
        form.corners.iter_mut().for_each(|corner| corner.position = middle + (corner.position - middle) * grows);
        all.push(form);
        target /= 2;
    }
    all
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use super::*;

    /// A cube of 2 m with so many squares along each side, and its own corners for each side.
    fn cube(n: usize) -> Shape {
        let mut shape = Shape::default();
        for (normal, right) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)].into_iter().flat_map(|(n, r)| [(n, r), (-n, r)])
        {
            let (up, base) = (normal.cross(right), shape.corners.len() as u32);
            let on = |i: usize| i as f32 / n as f32 * 2.0 - 1.0;
            for (i, j) in (0..=n).flat_map(|i| (0..=n).map(move |j| (i, j))) {
                shape.corners.push(Loose { position: normal + right * on(i) + up * on(j), normal, uv: Vec2::ZERO, material: 0 });
            }
            for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
                let at = |i: usize, j: usize| base + (i * (n + 1) + j) as u32;
                shape.triangles.extend([[at(i, j), at(i + 1, j), at(i + 1, j + 1)], [at(i, j), at(i + 1, j + 1), at(i, j + 1)]]);
            }
        }
        shape
    }

    fn holds(shape: &Shape) -> f32 {
        let at = |i: u32| shape.corners[i as usize].position;
        shape.triangles.iter().map(|&[a, b, c]| at(a).dot(at(b).cross(at(c))) / 6.0).sum()
    }

    #[test]
    fn flat_sides_lose_their_triangles_and_nothing_else() {
        let fine = cube(8);
        assert_eq!(fine.triangles.len(), 768);
        let all = simpler(&fine, 12);
        assert_eq!(all.iter().map(|shape| shape.triangles.len()).collect::<Vec<_>>(), [384, 192, 96, 48, 24, 12]);
        for shape in &all {
            assert!((holds(shape) - 8.0).abs() < 1e-3, "{}", holds(shape));
            // Each corner still has the normal of the side that it is on.
            assert!(shape.corners.iter().all(|corner| corner.position.dot(corner.normal) > 0.999));
        }
    }

    #[test]
    fn a_form_ends_before_it_shrinks_away() {
        // Of a ball with few triangles, half as many can't hold all.
        let mut ball = cube(3);
        ball.corners.iter_mut().for_each(|corner| corner.position = corner.position.normalize());
        let all = simpler(&ball, 2);
        assert!((1..5).contains(&all.len()), "{}", all.len());
        assert!(all.iter().all(|shape| (surface(shape) / surface(&ball) - 1.0).abs() < 1e-3));
    }

    #[test]
    fn an_open_sheet_keeps_its_outline() {
        let mut sheet = cube(6);
        sheet.triangles.truncate(72);
        let all = simpler(&sheet, 2);
        let last = all.last().expect("a flat sheet gets simpler");
        assert!(last.triangles.len() <= 3);
        assert!((surface(last) - 4.0).abs() < 1e-4, "{}", surface(last));
    }
}
