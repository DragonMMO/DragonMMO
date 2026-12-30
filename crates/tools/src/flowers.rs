//! Makes the models of flowers and tall grass, petal by petal, and their textures. The same code always
//! gives the same files.
//!
//! A young dragon walks among them, so they have to look right from a hand's breadth away. Each plant
//! has a second, simple form for farther away, where a whole flower is a small cone of its colour.

use std::f32::consts::{PI, TAU};
use std::fs;
use std::io;
use std::path::Path;

use dragon_core::smoothstep;
use glam::{Mat3, Quat, Vec2, Vec3};
use world::model::{Kind, Level, Material, Mesh, Model, Part, Piece, Variant, Vertex, pack_normal};
use world::noise::{hash, unit};
use world::texture::Format;

use crate::blocks::Picture;
use crate::rocks::Luck;

/// What petals, leaves and stems are made of. The order is that of [`MATERIALS`].
#[derive(Clone, Copy)]
enum Of {
    LupinBlue,
    LupinPink,
    LupinViolet,
    White,
    Disc,
    Buttercup,
    Bell,
    Poppy,
    Knapweed,
    Dark,
    Leaf,
    Stem,
    Straw,
    Seed,
}

/// The texture, its roughness, and how much light shines through.
const MATERIALS: [(&str, f32, f32); 14] = [
    ("lupin_blue", 0.60, 0.60),
    ("lupin_pink", 0.60, 0.60),
    ("lupin_violet", 0.60, 0.60),
    ("white", 0.62, 0.60),
    ("disc", 0.80, 0.30),
    ("buttercup", 0.24, 0.60),
    ("bell", 0.58, 0.70),
    ("poppy", 0.50, 0.75),
    ("knapweed", 0.62, 0.60),
    ("dark", 0.75, 0.20),
    ("leaf", 0.55, 0.50),
    ("stem", 0.60, 0.30),
    ("straw", 0.60, 0.45),
    ("seed", 0.70, 0.45),
];

/// Where a petal is fixed, and how it is turned: x goes across it, y along it, and z up from its face.
#[derive(Clone, Copy)]
struct Place {
    at: Vec3,
    turn: Mat3,
}

impl Place {
    /// Along `out`, with its face to `up` as far as that is possible.
    fn new(at: Vec3, out: Vec3, up: Vec3) -> Self {
        let y = out.normalize();
        let x = y.cross(up).try_normalize().unwrap_or(y.any_orthonormal_vector());
        Self { at, turn: Mat3::from_cols(x, y, x.cross(y)) }
    }

    /// Turned around its own up, then tipped up by `rise`, both as angles.
    fn around(&self, angle: f32, rise: f32) -> Self {
        Self { at: self.at, turn: self.turn * Mat3::from_rotation_z(angle) * Mat3::from_rotation_x(rise) }
    }

    fn moved(&self, by: Vec3) -> Self {
        Self { at: self.at + self.turn * by, turn: self.turn }
    }

    fn up(&self) -> Vec3 {
        self.turn.z_axis
    }
}

/// A plant while it grows.
struct Plant {
    parts: Vec<Part>,
    /// Whether this is the simple form.
    simple: bool,
    seed: u32,
    luck: Luck,
}

impl Plant {
    fn new(seed: u32, simple: bool) -> Self {
        let part = |i| Part { material: i as u32, ..Default::default() };
        Self { parts: (0..MATERIALS.len()).map(part).collect(), simple, seed, luck: Luck::new(seed) }
    }

    /// Takes new numbers for a part of the plant. Both forms get the same ones, so their stems stand at
    /// the same places, even though the simple form needs fewer numbers.
    fn begin(&mut self, part: u32) {
        self.luck = Luck::new(self.seed * 1000 + part);
    }

    /// Numbers for one leaf alone.
    fn own(&mut self) -> Luck {
        Luck::new((self.luck.next() * 1e6) as u32)
    }

    /// A bent sheet of `across` by `along` squares. `shape` gets -1 to 1 across and 0 to 1 along it.
    fn sheet(&mut self, of: Of, place: &Place, [across, along]: [u32; 2], shape: impl Fn(f32, f32) -> Vec3) {
        let part = &mut self.parts[of as usize];
        let base = part.vertices.len() as u32;
        for j in 0..=along {
            for i in 0..=across {
                let (u, v) = (i as f32 / across as f32 * 2.0 - 1.0, j as f32 / along as f32);
                // At the ends a petal can be a single point, so the slope is taken beside it.
                let (a, b) = (u.clamp(-0.95, 0.95), v.clamp(0.06, 0.94));
                let du = shape(a + 0.05, b) - shape(a - 0.05, b);
                let dv = shape(a, b + 0.05) - shape(a, b - 0.05);
                part.vertices.push(Vertex {
                    position: (place.at + place.turn * shape(u, v)).to_array(),
                    normal: pack_normal((place.turn * du.cross(dv)).normalize_or(Vec3::Y)),
                    uv: [0.5 + 0.47 * u, 0.03 + 0.94 * v],
                });
            }
        }
        let row = across + 1;
        for j in 0..along {
            for i in 0..across {
                let a = base + j * row + i;
                part.triangles.extend([[a, a + 1, a + row + 1], [a, a + row + 1, a + row]]);
            }
        }
    }

    /// A stem along some points, each with its radius.
    fn stem(&mut self, of: Of, points: &[(Vec3, f32)], sides: u32) {
        let count = points.len() - 1;
        if self.simple {
            let steps = count.min(3);
            let points = (0..=steps).map(|i| points[i * count / steps]).collect::<Vec<_>>();
            let across =
                |i: usize| (points[(i + 1).min(steps)].0 - points[i.max(1) - 1].0).cross(Vec3::new(0.6, 0.0, 0.8)).normalize_or(Vec3::X);
            let place = Place { at: Vec3::ZERO, turn: Mat3::IDENTITY };
            // A band is enough, and a bit wider than the stem to look as thick.
            return self.sheet(of, &place, [1, steps as u32], |u, v| {
                let t = v.clamp(0.0, 1.0) * steps as f32;
                let i = (t as usize).min(steps - 1);
                let (a, b) = (points[i], points[i + 1]);
                a.0.lerp(b.0, t - i as f32) + across(i) * (u * 1.3 * a.1)
            });
        }
        let place = Place { at: Vec3::ZERO, turn: Mat3::IDENTITY };
        let along = |t: f32| {
            let t = t.clamp(0.0, 1.0) * count as f32;
            let i = (t as usize).min(count - 1);
            let ((a, r), (b, s)) = (points[i], points[i + 1]);
            (a.lerp(b, t - i as f32), r + (s - r) * (t - i as f32), (b - a).normalize_or(Vec3::Y))
        };
        self.sheet(of, &place, [sides, count as u32], |u, v| {
            let (p, r, way) = along(v);
            // The same start for every ring, or the stem would be twisted.
            let x = way.cross(Vec3::new(0.31, 0.1, 0.95)).normalize_or(Vec3::X);
            let (sin, cos) = (u * PI).sin_cos();
            p + (x * cos - way.cross(x) * sin) * -r
        });
    }

    /// Something round, from pairs of how far out and how high.
    fn round(&mut self, of: Of, place: &Place, sides: u32, profile: &[Vec2]) {
        let count = profile.len() - 1;
        self.sheet(of, place, [sides, count as u32], |u, v| {
            let t = v.clamp(0.0, 1.0) * count as f32;
            let i = (t as usize).min(count - 1);
            let p = profile[i].lerp(profile[i + 1], t - i as f32);
            let (sin, cos) = (u * PI).sin_cos();
            Vec3::new(p.x * cos, p.x * sin, p.y)
        });
    }

    /// A stem that grows up from the ground and leans to one side. Returns its points.
    fn stalk(&mut self, of: Of, from: Vec3, lean: Vec2, high: f32, thick: [f32; 2], steps: usize) -> Vec<(Vec3, f32)> {
        let sway = Vec2::new(self.luck.between(-1.0, 1.0), self.luck.between(-1.0, 1.0)) * 0.03 * high;
        let points: Vec<_> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let out = lean * (t * t * high) + sway * (t * PI * 1.6).sin();
                (from + Vec3::new(out.x, t * high * (1.0 - 0.25 * lean.length_squared()), out.y), thick[0] + (thick[1] - thick[0]) * t)
            })
            .collect();
        self.stem(of, &points, if thick[0] < 0.0012 { 3 } else { 6 });
        points
    }

    /// Where stems come out of the ground: somewhere in a circle, leaning away from its middle.
    fn root(&mut self, wide: f32) -> (Vec3, Vec2) {
        let way = Vec2::from_angle(self.luck.between(0.0, TAU));
        let far = self.luck.next().sqrt();
        let own = Vec2::from_angle(self.luck.between(0.0, TAU)) * 0.12;
        let at = way * far * wide;
        // A bit under the ground, because that isn't flat.
        (Vec3::new(at.x, -0.03, at.y), way * far * 0.38 + own)
    }

    /// One long leaf, folded along its middle and hanging down to its tip.
    fn leaf(&mut self, of: Of, place: &Place, long: f32, wide: f32, hang: f32) {
        if self.simple {
            return self.sheet(of, place, [1, 2], |u, v| {
                Vec3::new(u * wide * 1.15 * (1.0 - (v * 2.0 - 1.0).abs()), v * long * (1.0 - 0.3 * hang), -hang * long * v * v * 0.6)
            });
        }
        self.sheet(of, place, [2, 5], |u, v| {
            let out = wide * lens(v, 0.45);
            Vec3::new(u * out, v * long * (1.0 - 0.3 * hang * v), u.abs() * out * 0.42 - hang * long * v * v * 0.6)
        });
    }

    /// Leaflets like the fingers of a hand, on a stalk.
    fn hand(&mut self, place: &Place, stalk: f32, count: u32, long: f32, wide: f32) {
        let mut luck = self.own();
        let tip = place.at + place.turn * Vec3::new(0.0, stalk * 0.72, stalk * 0.62);
        let bend = place.at + place.turn * Vec3::new(0.0, stalk * 0.25, stalk * 0.42);
        self.stem(Of::Stem, &[(place.at, 0.0016), (bend, 0.0014), (tip, 0.0011)], 4);
        let level = Place { at: tip, turn: Mat3::from_cols(place.turn.x_axis, place.turn.y_axis, place.up()) };
        let (step, wide) = if self.simple { (2, wide * 1.8) } else { (1, wide) };
        for i in (0..count).step_by(step) {
            let angle = (i as f32 + 0.5) / count as f32 * TAU + luck.between(-0.08, 0.08);
            // Those that point back to the stalk are shorter.
            let share = 0.74 + 0.26 * angle.cos().mul_add(-0.5, 0.5).sqrt();
            let rise = luck.between(0.16, 0.34);
            self.leaf(Of::Leaf, &level.around(angle + PI, rise), long * share, wide * share, 0.55);
        }
    }

    /// Small leaflets on both sides of a stalk, as poppies, carrots and yarrow have.
    fn feather(&mut self, place: &Place, long: f32, pairs: u32, wide: f32) {
        let mut luck = self.own();
        if self.simple {
            return self.leaf(Of::Leaf, place, long, long * 0.10, 0.6);
        }
        let along = |t: f32| Vec3::new(0.0, t * long * 0.92, long * (0.42 * t - 0.62 * t * t));
        let points: Vec<_> = (0..=4).map(|i| (place.at + place.turn * along(i as f32 / 4.0), 0.0011 - 0.0002 * i as f32)).collect();
        self.stem(Of::Stem, &points, 3);
        for i in 0..pairs {
            let t = 0.28 + 0.66 * i as f32 / (pairs - 1) as f32;
            let size = wide * (1.25 - t) * (0.55 + 1.4 * (t - 0.25));
            for side in [-1.0, 1.0] {
                let one = place.moved(along(t)).around(side * luck.between(0.85, 1.15), 0.15);
                self.leaf(Of::Leaf, &one, size, size * 0.17, 0.5);
            }
        }
        self.leaf(Of::Leaf, &place.moved(along(0.94)), wide * 0.45, wide * 0.09, 0.3);
    }

    /// Leaves around the foot of a plant.
    fn rosette(&mut self, count: u32, mut each: impl FnMut(&mut Self, &Place)) {
        for i in 0..count {
            let angle = (i as f32 + self.luck.between(-0.3, 0.3)) / count as f32 * TAU;
            let out = Vec3::new(angle.cos(), self.luck.between(0.25, 0.7), angle.sin());
            let from = Vec3::new(angle.cos(), -0.6, angle.sin()) * self.luck.between(0.01, 0.07);
            each(self, &Place::new(from, out, Vec3::Y));
        }
    }

    /// The simple form of a flower: a cone that opens to its edge, or a dome if `high` is below 0.
    fn cone(&mut self, of: Of, place: &Place, wide: f32, high: f32) {
        self.round(of, place, 6, &[Vec2::new(wide * 0.08, (-high).max(0.0)), Vec2::new(wide, high.max(0.0))]);
    }

    /// The place at the end of a stem, with the flower's up along the stem, tipped to the light.
    fn head(&mut self, points: &[(Vec3, f32)], tip: f32) -> Place {
        let [(a, _), (b, _)] = points[points.len() - 2..] else { unreachable!("two points") };
        let side = Vec3::new(self.luck.between(-1.0, 1.0), 0.25, self.luck.between(-1.0, 1.0)) * tip;
        let up = ((b - a).normalize() + side).normalize();
        let out = Quat::from_axis_angle(up, self.luck.between(0.0, TAU)) * up.any_orthonormal_vector();
        Place::new(b, out, up)
    }
}

/// How wide a leaf is at a place along it, from 0 at both ends to 1 where it is widest.
fn lens(v: f32, widest: f32) -> f32 {
    let t = if v < widest { v / widest } else { (1.0 - v) / (1.0 - widest) };
    (t * PI / 2.0).sin().max(0.0).powf(0.85)
}

/// Spikes with whorls of flowers like those of peas, over leaves like hands.
fn lupin(seed: u32, colors: [Of; 2], simple: bool) -> Plant {
    let mut plant = Plant::new(seed, simple);
    for i in 0..plant.luck.between(3.0, 5.99) as u32 {
        plant.begin(i * 10 + 1);
        let (from, lean) = plant.root(0.16);
        let high = plant.luck.between(0.52, 0.92);
        let points = plant.stalk(Of::Stem, from, lean * 0.55, high, [0.0042, 0.0007], 12);
        let long = high * plant.luck.between(0.40, 0.50);
        let whorls = (long / 0.0125) as u32;
        let along = |t: f32| {
            let t = t * 12.0;
            let k = (t as usize).min(11);
            points[k].0.lerp(points[k + 1].0, t - k as f32)
        };
        let of = colors[i as usize % 2];
        for whorl in 0..whorls {
            // From 0 at the lowest flowers to 1 at the buds on top.
            let age = whorl as f32 / whorls as f32;
            let t = 1.0 - long / high * (1.0 - age);
            let size = (0.0185 - 0.0125 * age.powf(1.6)) * plant.luck.between(0.92, 1.08);
            let count = if age > 0.8 { 5 } else { 6 };
            for k in 0..count {
                let angle = (k as f32 + 0.5 * (whorl % 2) as f32 + plant.luck.between(-0.16, 0.16)) / count as f32 * TAU;
                let out = Vec3::new(angle.cos(), -0.12 + 1.25 * age * age + plant.luck.between(-0.1, 0.1), angle.sin());
                let at = along((t + plant.luck.between(-0.004, 0.004)).min(1.0)) + Vec3::new(out.x, 0.0, out.z) * 0.0015;
                let place = Place::new(at, out, Vec3::Y);
                if simple {
                    continue;
                }
                if age > 0.78 {
                    plant.sheet(of, &place, [4, 2], pouch(size, size * 0.27, size * 0.33, 0.1));
                    continue;
                }
                plant.sheet(of, &place, [5, 3], pouch(size, size * 0.24, size * 0.34, 0.30));
                // The upper petal stands up behind, and its sides fold back.
                plant.sheet(of, &place, [4, 3], move |u, v| {
                    let wide = size * 0.60 * (PI * (0.10 + 0.82 * v)).sin().max(0.0).powf(0.6);
                    let back = u * u * size * 0.34 * v + size * 0.22 * v * v;
                    Vec3::new(-u * wide, size * (0.20 + 0.34 * (v * PI * 0.55).sin()) - back, size * 0.86 * v)
                });
            }
        }
        if simple {
            // Whorls in groups, each a small bowl that closes again above.
            let groups = 8;
            for k in 0..groups {
                let age = k as f32 / groups as f32;
                let at = |age: f32| along((1.0 - long / high * (1.0 - age)).min(1.0));
                let (low, next) = (at(age), at(age + 1.0 / groups as f32));
                let wide = 0.0205 - 0.0145 * age.powf(1.6);
                let tall = low.distance(next);
                let place = Place::new(low, Vec3::X, next - low);
                plant.round(
                    of,
                    &place,
                    5,
                    &[Vec2::new(wide * 0.80, 0.0), Vec2::new(wide, tall * 0.45), Vec2::new(wide * 0.75, tall * 1.1)],
                );
            }
        }
        plant.begin(i * 10 + 9);
        for k in 0..3 {
            let t = 0.16 + 0.15 * k as f32;
            let angle = plant.luck.between(0.0, TAU);
            let place = Place::new(along(t), Vec3::new(angle.cos(), 0.35, angle.sin()), Vec3::Y);
            let long = plant.luck.between(0.045, 0.062);
            plant.hand(&place, 0.09, 9, long, long * 0.13);
        }
    }
    plant.begin(500);
    plant.rosette(8, |plant, place| {
        let (stalk, long) = (plant.luck.between(0.12, 0.22), plant.luck.between(0.055, 0.078));
        plant.hand(place, stalk, 9, long, long * 0.13);
    });
    plant
}

/// A closed petal like a small boat, that rises to its end.
fn pouch(long: f32, wide: f32, high: f32, rise: f32) -> impl Fn(f32, f32) -> Vec3 {
    move |u, v| {
        let (sin, cos) = (u * PI).sin_cos();
        let thick = (PI * (0.06 + 0.92 * v)).sin().max(0.0).powf(0.7);
        Vec3::new(sin * wide * thick, v * long, cos * high * thick + rise * long * v * v)
    }
}

/// White rays around a yellow middle.
fn daisy(seed: u32, simple: bool) -> Plant {
    let mut plant = Plant::new(seed, simple);
    for i in 0..plant.luck.between(6.0, 9.99) as u32 {
        plant.begin(i * 10 + 1);
        let (from, lean) = plant.root(0.15);
        let high = plant.luck.between(0.26, 0.52);
        let points = plant.stalk(Of::Stem, from, lean, high, [0.0019, 0.0013], 8);
        let place = plant.head(&points, 0.28);
        let size = plant.luck.between(0.85, 1.15);
        let open = plant.luck.between(-0.12, 0.22);
        let count = plant.luck.between(19.0, 25.99) as u32;
        for i in 0..count {
            let angle = (i as f32 + plant.luck.between(-0.2, 0.2)) / count as f32 * TAU;
            let rise = open + plant.luck.between(-0.07, 0.07) + 0.07 * (i % 2) as f32;
            let long = 0.0185 * size * plant.luck.between(0.9, 1.06);
            let ray = place.around(angle, rise).moved(Vec3::new(0.0, 0.0055 * size, 0.0));
            if simple {
                continue;
            }
            plant.sheet(Of::White, &ray, [2, 4], move |u, v| {
                let wide = long * 0.155 * smoothstep(-0.25, 0.4, v) * (1.0 - 0.45 * smoothstep(0.82, 1.0, v));
                // The tip has a small notch.
                let end = long * v * (1.0 - 0.05 * v * v * (1.0 - u.abs()));
                Vec3::new(u * wide, end, u.abs() * wide * 0.4 - long * 0.20 * v * v)
            });
        }
        let r = 0.0078 * size;
        if simple {
            plant.cone(Of::White, &place, 0.0215 * size, 0.018 * size * open);
            plant.cone(Of::Disc, &place, r, -0.7 * r);
            continue;
        }
        let dome = [(1.0, 0.0), (0.98, 0.24), (0.72, 0.46), (0.36, 0.55), (0.0, 0.50)];
        plant.round(Of::Disc, &place, 12, &dome.map(|(x, y)| Vec2::new(x, y) * r));
        let cup = [(0.12, -0.75), (0.75, -0.55), (1.12, 0.05)];
        plant.round(Of::Stem, &place, 9, &cup.map(|(x, y)| Vec2::new(x, y) * r));
        for k in 1..4 {
            let angle = plant.luck.between(0.0, TAU);
            let leaf = Place::new(points[k * 2 - 1].0, Vec3::new(angle.cos(), 0.9, angle.sin()), Vec3::Y);
            plant.leaf(Of::Leaf, &leaf, 0.035, 0.0045, 0.4);
        }
    }
    plant.begin(500);
    plant.rosette(14, |plant, place| {
        let long = plant.luck.between(0.05, 0.10);
        plant.leaf(Of::Leaf, place, long, long * 0.15, 0.6);
    });
    plant
}

/// Shining cups of five petals, on branched stems.
fn buttercup(seed: u32, simple: bool) -> Plant {
    let mut plant = Plant::new(seed, simple);
    for i in 0..4 {
        plant.begin(i * 10 + 1);
        let (from, lean) = plant.root(0.12);
        let high = plant.luck.between(0.24, 0.42);
        let main = plant.stalk(Of::Stem, from, lean, high, [0.0018, 0.0011], 7);
        for branch in 0..3 {
            plant.begin(i * 10 + 2 + branch as u32);
            let points = if branch == 0 {
                main.clone()
            } else {
                let away = Vec2::from_angle(plant.luck.between(0.0, TAU)) * plant.luck.between(0.3, 0.6);
                let high = high * plant.luck.between(0.32, 0.5);
                plant.stalk(Of::Stem, main[3 + branch].0, away, high, [0.0011, 0.0009], 5)
            };
            let place = plant.head(&points, 0.35);
            let long = 0.0145 * plant.luck.between(0.85, 1.15);
            let open = plant.luck.between(0.30, 0.65);
            if simple {
                plant.cone(Of::Buttercup, &place, long * 0.86, long * (0.2 + open));
                continue;
            }
            for i in 0..5 {
                let petal = place.around(i as f32 / 5.0 * TAU, open + 0.05 * (i % 2) as f32).moved(Vec3::Y * 0.0012);
                plant.sheet(Of::Buttercup, &petal, [4, 4], move |u, v| {
                    let wide = long * 0.60 * (0.12 + 0.88 * smoothstep(0.0, 0.62, v)) * (1.0 - (v * 1.03 - 0.5).max(0.0).powi(2) * 2.6);
                    Vec3::new(u * wide, long * v * (1.0 - 0.10 * u * u), long * (0.34 * v * v + 0.16 * u * u * v))
                });
            }
            plant.round(Of::Leaf, &place, 7, &[(1.0, 0.0), (0.8, 0.9), (0.0, 1.3)].map(|(x, y)| Vec2::new(x, y) * 0.0021));
            for i in 0..18 {
                let hair = place.around(i as f32 * 2.4, 0.75 + 0.35 * (i % 3) as f32 / 2.0);
                plant.sheet(Of::Disc, &hair, [1, 2], |u, v| Vec3::new(u * 0.00055 * (0.5 + v), 0.0062 * v, 0.0));
            }
        }
        plant.begin(i * 10 + 9);
        for k in [1, 3] {
            let angle = plant.luck.between(0.0, TAU);
            let place = Place::new(main[k].0, Vec3::new(angle.cos(), 0.5, angle.sin()), Vec3::Y);
            plant.hand(&place, 0.03, 5, 0.034, 0.0052);
        }
    }
    plant.begin(500);
    plant.rosette(9, |plant, place| {
        let stalk = plant.luck.between(0.07, 0.13);
        plant.hand(place, stalk, 7, 0.036, 0.0066);
    });
    plant
}

/// Blue bells that hang from stems as thin as hair.
fn bells(seed: u32, simple: bool) -> Plant {
    let mut plant = Plant::new(seed, simple);
    for i in 0..7 {
        plant.begin(i * 10 + 1);
        let (from, lean) = plant.root(0.13);
        let high = plant.luck.between(0.28, 0.48);
        let main = plant.stalk(Of::Stem, from, lean, high, [0.0012, 0.0008], 9);
        for branch in 0..plant.luck.between(2.0, 4.99) as usize {
            plant.begin(i * 10 + 2 + branch as u32);
            let angle = plant.luck.between(0.0, TAU);
            let out = Vec3::new(angle.cos(), 0.0, angle.sin());
            let start = main[9 - branch].0;
            let long = plant.luck.between(0.022, 0.045);
            // Up, over, and down.
            let hook = |t: f32| start + out * long * 0.62 * t + Vec3::Y * long * (1.35 * t - 1.25 * t * t);
            let points: Vec<_> = (0..=5).map(|i| (hook(i as f32 / 5.0), 0.0007)).collect();
            plant.stem(Of::Stem, &points, 3);
            let place = Place::new(hook(1.0), out, out * 0.35 - Vec3::Y);
            let size = 0.0215 * plant.luck.between(0.85, 1.12);
            if simple {
                plant.cone(Of::Bell, &place, size * 0.56, size);
                continue;
            }
            plant.sheet(Of::Bell, &place, [20, 5], move |u, v| {
                let (sin, cos) = (u * PI).sin_cos();
                // Five tips that bend outward.
                let tip = (2.5 * u * PI).cos().abs();
                let bell = 0.44 * smoothstep(-0.10, 0.34, v) + 0.10 * smoothstep(0.55, 1.0, v) + 0.10 * tip * smoothstep(0.80, 1.0, v);
                let r = size * bell * (1.0 - 0.05 * (1.0 - tip));
                Vec3::new(r * cos, r * sin, size * (v * 0.86 + 0.30 * (tip - 0.4) * smoothstep(0.6, 1.0, v)))
            });
            for i in 0..5 {
                let spike = place.around((i as f32 + 0.5) / 5.0 * TAU, 0.55);
                plant.leaf(Of::Leaf, &spike, 0.0085, 0.0007, 0.0);
            }
            let end = place.moved(Vec3::Z * size * 0.80).at;
            plant.stem(Of::White, &[(place.at, 0.0007), (end, 0.0010)], 3);
        }
        plant.begin(i * 10 + 9);
        for knot in &main[1..7] {
            let angle = plant.luck.between(0.0, TAU);
            let place = Place::new(knot.0, Vec3::new(angle.cos(), 1.1, angle.sin()), Vec3::Y);
            plant.leaf(Of::Leaf, &place, 0.040, 0.0014, 0.5);
        }
    }
    plant.begin(500);
    plant.rosette(10, |plant, place| {
        let long = plant.luck.between(0.035, 0.06);
        plant.leaf(Of::Leaf, place, long, long * 0.24, 0.5);
    });
    plant
}

/// Four large thin petals with creases, and dark spots inside.
fn poppy(seed: u32, simple: bool) -> Plant {
    let mut plant = Plant::new(seed, simple);
    for i in 0..5 {
        plant.begin(i * 10 + 1);
        let (from, lean) = plant.root(0.14);
        let high = plant.luck.between(0.34, 0.58);
        let points = plant.stalk(Of::Stem, from, lean, high, [0.0021, 0.0014], 9);
        if i == 4 {
            // A bud, which hangs its head.
            let (at, _) = points[9];
            let out = Vec3::new(lean.x, 0.0, lean.y).normalize_or(Vec3::X);
            let hook = |t: f32| at + out * 0.030 * t + Vec3::Y * (0.040 * t - 0.055 * t * t);
            plant.stem(Of::Stem, &[0.0, 0.33, 0.66, 1.0].map(|t| (hook(t), 0.0013)), 5);
            let place = Place::new(hook(1.0), out, out * 0.3 - Vec3::Y);
            let shape = [(0.0, 0.0), (0.55, 0.12), (0.75, 0.45), (0.60, 0.85), (0.0, 1.15)];
            plant.round(Of::Leaf, &place, 9, &shape.map(|(x, y)| Vec2::new(x * 0.011, y * 0.019)));
            continue;
        }
        let place = plant.head(&points, 0.30);
        let long = 0.037 * plant.luck.between(0.85, 1.12);
        let open = plant.luck.between(0.25, 0.75);
        if simple {
            plant.cone(Of::Poppy, &place, long * 0.90, long * (0.25 + 0.7 * open));
            continue;
        }
        for k in 0..4 {
            let inner = (k % 2) as f32;
            let phase = plant.luck.between(0.0, TAU);
            let petal = place.around(k as f32 / 4.0 * TAU, open + 0.16 * inner).moved(Vec3::Y * 0.0015);
            plant.sheet(Of::Poppy, &petal, [8, 6], move |u, v| {
                let wide = long * 0.88 * (v.max(0.0).powf(0.62) * (1.0 - 0.34 * v.powi(4)));
                let fold = (u * 8.0 + phase).sin() * 0.045 + (u * 17.0 + phase * 2.0 + v * 5.0).sin() * 0.022;
                let edge = 1.0 - 0.16 * u * u + 0.035 * (u * 11.0 + phase).sin();
                Vec3::new(u * wide, long * v * edge, long * (0.36 * v * v + 0.20 * u * u * v + fold * v * v))
            });
        }
        let seeds = [(0.0, 0.0), (0.85, 0.15), (1.0, 0.75), (0.95, 1.25), (1.1, 1.35), (0.0, 1.5)];
        plant.round(Of::Leaf, &place, 9, &seeds.map(|(x, y)| Vec2::new(x, y) * 0.0042));
        for k in 0..34 {
            let hair = place.around(k as f32 * 2.4, 0.55 + 0.45 * (k % 4) as f32 / 3.0).moved(Vec3::Y * 0.002);
            plant.sheet(Of::Dark, &hair, [1, 2], |u, v| Vec3::new(u * (0.0003 + 0.0008 * smoothstep(0.7, 0.9, v)), 0.0105 * v, 0.0));
        }
    }
    plant.begin(500);
    plant.rosette(11, |plant, place| {
        let long = plant.luck.between(0.10, 0.19);
        plant.feather(place, long, 6, long * 0.30);
    });
    plant
}

/// Purple tufts over a dark ball of scales.
fn knapweed(seed: u32, simple: bool) -> Plant {
    let mut plant = Plant::new(seed, simple);
    for i in 0..4 {
        plant.begin(i * 10 + 1);
        let (from, lean) = plant.root(0.13);
        let high = plant.luck.between(0.36, 0.62);
        let main = plant.stalk(Of::Stem, from, lean, high, [0.0024, 0.0016], 9);
        for branch in 0..3 {
            plant.begin(i * 10 + 2 + branch as u32);
            let points = if branch == 0 {
                main.clone()
            } else {
                let away = Vec2::from_angle(plant.luck.between(0.0, TAU)) * plant.luck.between(0.35, 0.6);
                let high = high * plant.luck.between(0.25, 0.42);
                plant.stalk(Of::Stem, main[4 + branch].0, away, high, [0.0015, 0.0013], 5)
            };
            let place = plant.head(&points, 0.2);
            if simple {
                plant.cone(Of::Knapweed, &place.moved(Vec3::Z * 0.0098), 0.0195, 0.008);
                plant.cone(Of::Dark, &place, 0.0066, 0.0098);
                continue;
            }
            let ball = [(0.15, -0.2), (0.85, 0.15), (1.0, 0.75), (0.72, 1.35), (0.45, 1.55)];
            plant.round(Of::Dark, &place, 10, &ball.map(|(x, y)| Vec2::new(x, y) * 0.0068));
            let top = place.moved(Vec3::Z * 0.0098);
            for i in 0..46 {
                // Long ones spread around, and short ones stand in the middle.
                let inner = i as f32 / 46.0;
                let long = (0.0215 - 0.0085 * inner) * plant.luck.between(0.88, 1.1);
                let rise = 0.18 + 1.15 * inner + plant.luck.between(-0.1, 0.1);
                let thread = top.around(i as f32 * 2.4, rise);
                plant.sheet(Of::Knapweed, &thread, [2, 3], move |u, v| {
                    // Each ends in narrow tips.
                    let wide = long * (0.030 + 0.085 * smoothstep(0.45, 0.8, v) * (1.0 - 0.55 * v));
                    let split = long * 0.20 * smoothstep(0.7, 1.0, v) * u.abs();
                    Vec3::new(u * wide * (1.0 + v), long * v + split - long * 0.10 * v, long * 0.22 * v * v + u.abs() * wide * 0.5)
                });
            }
        }
        plant.begin(i * 10 + 9);
        for (k, knot) in main.iter().enumerate().take(6).skip(1) {
            let angle = plant.luck.between(0.0, TAU);
            let place = Place::new(knot.0, Vec3::new(angle.cos(), 0.8, angle.sin()), Vec3::Y);
            plant.leaf(Of::Leaf, &place, 0.070 - 0.006 * k as f32, 0.0062, 0.55);
        }
    }
    plant.begin(500);
    plant.rosette(10, |plant, place| {
        let long = plant.luck.between(0.09, 0.16);
        plant.leaf(Of::Leaf, place, long, long * 0.12, 0.6);
    });
    plant
}

/// White umbrellas of many tiny flowers, like wild carrots.
fn carrot(seed: u32, simple: bool) -> Plant {
    let mut plant = Plant::new(seed, simple);
    for i in 0..3 {
        plant.begin(i * 10 + 1);
        let (from, lean) = plant.root(0.12);
        let high = plant.luck.between(0.48, 0.80);
        let points = plant.stalk(Of::Stem, from, lean * 0.8, high, [0.0030, 0.0018], 9);
        let place = plant.head(&points, 0.18);
        let wide = plant.luck.between(0.034, 0.050);
        if simple {
            plant.cone(Of::White, &place, wide * 0.95, wide * 0.7);
        }
        for i in 0..if simple { 0 } else { 19 } {
            // Seeds of sunflowers lie the same way, evenly over a circle.
            let far = ((i as f32 + 0.5) / 19.0).sqrt();
            let way = Vec2::from_angle(i as f32 * 2.4) * far * wide;
            let end = Vec3::new(way.x, way.y, wide * (0.92 - 0.22 * far * far));
            let half = Vec3::new(way.x * 0.62, way.y * 0.62, wide * 0.42);
            let points = [Vec3::ZERO, half, end].map(|p| (place.at + place.turn * p, 0.0006));
            plant.stem(Of::Stem, &points, 3);
            for k in 0..9 {
                let own = Vec2::from_angle(k as f32 * 2.4 + i as f32) * (k as f32 / 9.0).sqrt() * wide * 0.19;
                let at = place.moved(end + Vec3::new(own.x, own.y, 0.0014 - own.length_squared() * 12.0));
                for petal in 0..5 {
                    let one = at.around((petal as f32 + 0.1 * k as f32) / 5.0 * TAU, 0.15);
                    let size = 0.0034 * (0.85 + 0.35 * far);
                    plant.sheet(Of::White, &one, [1, 2], move |u, v| {
                        Vec3::new(u * size * 0.40 * lens(v * 0.9, 0.62), size * v, size * 0.08 * v)
                    });
                }
            }
        }
        for k in 0..if simple { 0 } else { 8 } {
            plant.leaf(Of::Leaf, &place.around(k as f32 * 0.8, -0.25), 0.022, 0.0009, 0.3);
        }
        plant.begin(i * 10 + 9);
        for k in [2, 5] {
            let angle = plant.luck.between(0.0, TAU);
            let place = Place::new(points[k].0, Vec3::new(angle.cos(), 0.7, angle.sin()), Vec3::Y);
            plant.feather(&place, 0.13, 6, 0.046);
        }
    }
    plant.begin(500);
    plant.rosette(8, |plant, place| {
        let long = plant.luck.between(0.14, 0.24);
        plant.feather(place, long, 7, long * 0.34);
    });
    plant
}

/// Dry stalks with seeds, of three sorts: loose, dense, and like feathers.
fn tall_grass(seed: u32, sort: u32, simple: bool) -> Plant {
    let mut plant = Plant::new(seed, simple);
    for i in 0..10 {
        plant.begin(i * 10 + 1);
        let (from, lean) = plant.root(0.17);
        let high = plant.luck.between(0.42, 0.80);
        let points = plant.stalk(Of::Straw, from, lean * 1.25, high, [0.0011, 0.0006], 12);
        let end = points[12].0 - points[11].0;
        if simple {
            // The seeds as one long tuft.
            let from = if sort == 1 { 11 } else { 8 };
            let wide = [0.016, 0.0045, 0.0060][sort as usize];
            let place = Place::new(points[from].0, points[12].0 - points[from].0, Vec3::new(end.z, 0.1, -end.x));
            plant.leaf(Of::Seed, &place, points[12].0.distance(points[from].0) * 1.15, wide, 0.0);
        }
        match sort {
            _ if simple => {}
            0 => {
                for i in 0..16 {
                    let t = i as f32 / 16.0;
                    let at = points[7].0 + (points[12].0 - points[7].0) * t;
                    let angle = i as f32 * 2.4 + plant.luck.between(-0.4, 0.4);
                    let long = 0.062 * (1.1 - t) * plant.luck.between(0.8, 1.2);
                    let out = Vec3::new(angle.cos(), 0.0, angle.sin());
                    // Thin branches that hang under the weight of their seed.
                    let hang = |s: f32| at + out * long * s + Vec3::Y * long * (0.85 * s - 1.05 * s * s);
                    plant.stem(Of::Straw, &[0.0, 0.35, 0.7, 1.0].map(|s| (hang(s), 0.00035)), 3);
                    for side in [-0.4, 0.4] {
                        let seed = Place::new(hang(1.0), out * 0.5 - Vec3::Y, out).around(side, 0.0);
                        plant.leaf(Of::Seed, &seed, 0.0135, 0.0021, 0.0);
                    }
                }
            }
            1 => {
                let place = plant.head(&points, 0.0);
                let long = plant.luck.between(0.055, 0.09);
                let shape = [(0.3, -0.02), (0.85, 0.08), (1.0, 0.35), (0.95, 0.7), (0.6, 0.93), (0.0, 1.0)];
                plant.round(Of::Seed, &place, 8, &shape.map(|(x, y)| Vec2::new(x * 0.0042, y * long)));
                for i in 0..60 {
                    let up = i as f32 / 60.0;
                    let hair = place.moved(Vec3::Z * long * (0.04 + 0.92 * up)).around(i as f32 * 2.4, 0.95);
                    plant.sheet(Of::Seed, &hair, [1, 1], |u, v| Vec3::new(u * 0.0007 * (1.0 - v), 0.0030 + 0.0052 * v, 0.0));
                }
            }
            _ => {
                for i in 0..30 {
                    let t = i as f32 / 30.0;
                    let at = points[8].0 + (points[12].0 - points[8].0) * t;
                    let angle = i as f32 * 2.4;
                    let out = Vec3::new(angle.cos(), 0.0, angle.sin()) * 0.42 + end.normalize();
                    let long = 0.034 * (1.15 - t) * plant.luck.between(0.8, 1.2);
                    plant.leaf(Of::Seed, &Place::new(at, out, Vec3::Y), long, 0.0016, 0.35);
                }
            }
        }
        plant.begin(i * 10 + 9);
        for _ in 0..3 {
            let k = plant.luck.between(1.0, 6.0) as usize;
            let angle = plant.luck.between(0.0, TAU);
            let place =
                Place::new(points[k].0, Vec3::new(angle.cos() * 0.5, 1.0, angle.sin() * 0.5), Vec3::new(angle.cos(), 0.3, angle.sin()));
            let long = plant.luck.between(0.12, 0.24);
            blade(&mut plant, Of::Straw, &place, long, 0.0022);
        }
    }
    for i in 0..16 {
        plant.begin(i * 10 + 1);
        let (from, lean) = plant.root(0.16);
        let place = Place::new(from, Vec3::new(lean.x * 1.4, 1.0, lean.y * 1.4), Vec3::new(-lean.x, 0.2, -lean.y));
        let long = plant.luck.between(0.18, 0.42);
        blade(&mut plant, Of::Straw, &place, long, 0.0026);
    }
    plant
}

/// A blade that rises and bends over.
fn blade(plant: &mut Plant, of: Of, place: &Place, long: f32, wide: f32) {
    let bend = plant.luck.between(0.25, 0.75);
    let steps = if plant.simple { [1, 3] } else { [2, 9] };
    plant.sheet(of, place, steps, |u, v| {
        let wide = wide * (1.0 - v.powi(3)) * (0.6 + 0.4 * smoothstep(0.0, 0.3, v));
        Vec3::new(u * wide, long * (v - 0.35 * bend * v * v), u.abs() * wide * 0.5 - long * bend * 0.8 * v * v)
    });
}

/// The colour at a place on a petal: from -1 to 1 across, and from 0 at its stalk to 1 at its tip.
fn color(of: usize, u: f32, v: f32, pixel: [i32; 2]) -> Vec3 {
    let grain = |x: f32, y: f32, seed: u32| unit(hash((x * 64.0) as i32, (y * 64.0) as i32, seed)) - 0.5;
    // Fine veins that spread to the tip, a little uneven.
    let veins = |count: f32| {
        let x = u / (0.35 + 0.65 * v) * count + 0.25 * (v * 9.0 + u * 5.0).sin();
        ((x - x.round()).abs() * 2.0).powf(0.6)
    };
    let noise = unit(hash(pixel[0], pixel[1], 17)) - 0.5;
    let soft = (u * 5.0 + v * 7.0).sin() * (v * 11.0 - u * 3.0).cos();
    let petal = |base: Vec3, main: Vec3, edge: Vec3, dark: f32, count: f32| {
        let color = base.lerp(main, smoothstep(0.02, 0.42, v)).lerp(edge, smoothstep(0.55, 1.0, v.max(u.abs())));
        color * (1.0 - dark * (1.0 - veins(count))) * (1.0 + 0.08 * soft + 0.08 * noise)
    };
    match of {
        0 => petal(Vec3::new(0.62, 0.62, 0.72), Vec3::new(0.105, 0.085, 0.60), Vec3::new(0.17, 0.10, 0.68), 0.30, 5.0),
        1 => petal(Vec3::new(0.84, 0.72, 0.78), Vec3::new(0.70, 0.17, 0.44), Vec3::new(0.80, 0.30, 0.54), 0.24, 5.0),
        2 => petal(Vec3::new(0.70, 0.58, 0.74), Vec3::new(0.29, 0.055, 0.50), Vec3::new(0.42, 0.10, 0.60), 0.28, 5.0),
        3 => petal(Vec3::new(0.66, 0.70, 0.44), Vec3::splat(0.80), Vec3::splat(0.84), 0.12, 3.0),
        4 => {
            // Many tiny tubes, in the same spirals as seeds of sunflowers.
            let bump = ((u * 26.0 + v * 9.0).sin() * (u * 26.0 - v * 15.0).sin()).abs();
            Vec3::new(0.78, 0.40, 0.022).lerp(Vec3::new(0.48, 0.20, 0.012), 1.0 - bump) * (0.75 + 0.35 * v + 0.2 * noise)
        }
        5 => petal(Vec3::new(0.62, 0.34, 0.012), Vec3::new(0.88, 0.50, 0.012), Vec3::new(0.92, 0.58, 0.022), 0.12, 7.0),
        6 => {
            let rib = (1.0 - (u * 5.0 - (u * 5.0).round()).abs() * 2.0).max(0.0).powi(8);
            Vec3::new(0.20, 0.19, 0.66).lerp(Vec3::new(0.30, 0.25, 0.80), v) * (1.0 - 0.32 * rib) * (1.0 + 0.08 * soft + 0.06 * noise)
        }
        7 => {
            let spot = 1.0 - smoothstep(0.17, 0.27, v + 0.05 * (u * 9.0).sin());
            let red = petal(Vec3::new(0.46, 0.008, 0.006), Vec3::new(0.62, 0.011, 0.008), Vec3::new(0.70, 0.024, 0.014), 0.28, 13.0);
            red.lerp(Vec3::new(0.018, 0.010, 0.020), spot)
        }
        8 => petal(Vec3::new(0.62, 0.34, 0.58), Vec3::new(0.52, 0.085, 0.44), Vec3::new(0.58, 0.12, 0.50), 0.20, 2.0),
        9 => {
            // Scales with a light edge.
            let row = v * 7.0;
            let x = u * 5.0 + 0.5 * (row.floor() % 2.0);
            let edge = smoothstep(0.55, 0.95, (0.7 * row.fract() + (x - x.round()).abs() * 1.5).min(1.0));
            Vec3::new(0.030, 0.018, 0.012).lerp(Vec3::new(0.14, 0.085, 0.04), edge) * (1.0 + 0.3 * noise)
        }
        10 => {
            let middle = 1.0 - smoothstep(0.02, 0.09, u.abs());
            let x = (v * 11.0 - u.abs() * 4.5).fract();
            let side = 1.0 - smoothstep(0.0, 0.16, (x - 0.5).abs());
            let green = Vec3::new(0.070, 0.165, 0.030).lerp(Vec3::new(0.105, 0.215, 0.038), v);
            green * (1.0 + 0.65 * middle + 0.22 * side) * (1.0 + 0.10 * soft + 0.12 * noise)
        }
        11 => {
            let rib = ((u * PI * 4.0).cos() * 0.5 + 0.5).powi(2);
            Vec3::new(0.105, 0.185, 0.045) * (0.78 + 0.34 * rib) * (1.0 + 0.14 * noise)
        }
        12 => {
            let rib = ((u * 7.0).sin() * 0.5 + 0.5).powi(2);
            Vec3::new(0.34, 0.29, 0.105).lerp(Vec3::new(0.46, 0.36, 0.17), v) * (0.80 + 0.28 * rib) * (1.0 + 0.12 * noise)
        }
        _ => {
            let ridge = (1.0 - u.abs()).powf(0.5);
            let spots = grain(u, v, 5) * 0.25;
            Vec3::new(0.40, 0.27, 0.13).lerp(Vec3::new(0.52, 0.40, 0.22), v) * (0.72 + 0.32 * ridge + spots)
        }
    }
}

fn texture(of: usize) -> Picture {
    let (width, height) = (128, 256);
    let pixels = (0..width * height).map(|i| {
        let (x, y) = (i % width, i / width);
        let u = ((x as f32 + 0.5) / width as f32 * 2.0 - 1.0) / 0.94;
        let v = ((y as f32 + 0.5) / height as f32 - 0.03) / 0.94;
        let c = color(of, u.clamp(-1.0, 1.0), v.clamp(0.0, 1.0), [x as i32, y as i32]).clamp(Vec3::ZERO, Vec3::ONE) * 255.0;
        [c.x, c.y, c.z, 255.0]
    });
    Picture { width, height, pixels: pixels.collect() }
}

fn save(name: &str, plants: Vec<(f32, [Plant; 2])>) -> io::Result<()> {
    let materials = MATERIALS.map(|(texture, roughness, transmission)| Material {
        kind: Kind::Leaf,
        tint: Vec3::ONE,
        color: Some(format!("flower_{texture}.tex")),
        normal: None,
        surface: None,
        mask: None,
        roughness,
        transmission,
    });
    let mut model = Model { materials: materials.to_vec(), ..Default::default() };
    for (weight, forms) in plants {
        let levels = forms.map(|plant| {
            let mesh = model.meshes.len() as u32;
            model.meshes.push(Mesh { parts: plant.parts.into_iter().filter(|part| !part.triangles.is_empty()).collect() });
            Level { pieces: vec![Piece { mesh, position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: 1.0 }] }
        });
        println!("{name} {}: triangles {:?}", model.variants.len(), levels.each_ref().map(|level| model.triangles(level)));
        model.variants.push(Variant { weight, group: 0, levels: levels.to_vec() });
    }
    model.save(Path::new("assets/models").join(format!("{name}.model")))
}

pub fn make() -> io::Result<()> {
    for (i, (name, ..)) in MATERIALS.iter().enumerate() {
        fs::write(format!("assets/textures/flower_{name}.tex"), texture(i).pack(Format::Color).to_bytes())?;
    }
    use Of::{LupinBlue, LupinPink, LupinViolet};
    let both = |make: fn(bool) -> Plant| [make(false), make(true)];
    let flowers = vec![
        (0.6, both(|simple| lupin(1, [LupinBlue, LupinViolet], simple))),
        (0.5, both(|simple| lupin(2, [LupinPink, LupinPink], simple))),
        (0.6, both(|simple| lupin(3, [LupinViolet, LupinBlue], simple))),
        (0.4, both(|simple| lupin(4, [LupinPink, LupinViolet], simple))),
        (1.0, both(|simple| daisy(11, simple))),
        (1.0, both(|simple| daisy(12, simple))),
        (1.0, both(|simple| daisy(13, simple))),
        (0.9, both(|simple| buttercup(21, simple))),
        (0.9, both(|simple| buttercup(22, simple))),
        (0.8, both(|simple| bells(31, simple))),
        (0.8, both(|simple| bells(32, simple))),
        (0.7, both(|simple| poppy(41, simple))),
        (0.7, both(|simple| poppy(42, simple))),
        (0.7, both(|simple| knapweed(51, simple))),
        (0.7, both(|simple| knapweed(52, simple))),
        (0.7, both(|simple| carrot(61, simple))),
    ];
    save("plants/flowers", flowers)?;
    save("plants/straw", (0..6).map(|i| (1.0, [false, true].map(|simple| tall_grass(71 + i, i % 3, simple)))).collect())
}
