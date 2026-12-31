//! Makes the models of cliffs and boulders. Each one is a function that says how far a point is from
//! the rock, and the mesh follows from it. The same code always gives the same files.
//!
//! Cliffs stand in front of steep land, which a height map can't draw well. Their front looks along
//! +z, and what lies behind 0 is mostly inside the ground. They are closed all around, because the
//! back shows on slim towers.

use std::io;
use std::path::Path;

use glam::{DVec3, Quat, Vec2, Vec3};
use rayon::prelude::*;
use world::model::{Kind, Level, Material, Mesh, Model, Part, Piece, Variant, Vertex, pack_normal};
use world::nets::{nets, slope};
use world::noise::{hash, solid, unit};

/// Numbers from 0 to 1, one after the other.
pub struct Luck {
    seed: u32,
    count: i32,
}

impl Luck {
    pub fn new(seed: u32) -> Self {
        Self { seed, count: 0 }
    }

    pub fn next(&mut self) -> f32 {
        self.count += 1;
        unit(hash(self.count, 7, self.seed))
    }

    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.next()
    }

    fn sphere(&mut self) -> Vec3 {
        let (y, a) = (self.between(-1.0, 1.0), self.between(0.0, std::f32::consts::TAU));
        let r = (1.0 - y * y).sqrt();
        Vec3::new(r * a.cos(), y, r * a.sin())
    }
}

fn wave(p: Vec3, size: f32, seed: u32) -> f32 {
    solid((p / size).as_dvec3(), seed)
}

/// Octaves of noise.
fn rough(p: Vec3, size: f32, octaves: u32, seed: u32) -> f32 {
    (0..octaves).map(|i| wave(p, size / (1u32 << i) as f32, seed + i) * 0.5f32.powi(i as i32)).sum::<f32>()
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    dragon_core::smoothstep(a, b, x)
}

/// Metres to the surface of a solid, less than 0 inside.
trait Rock: Sync {
    fn at(&self, p: Vec3) -> f32;
    fn bounds(&self) -> [Vec3; 2];
    /// Faces that nobody sees, because they are always in the ground.
    fn buried(&self, _p: Vec3) -> bool {
        false
    }
    /// Whether loose crumbs next to it are only an accident.
    fn is_one_piece(&self) -> bool {
        false
    }
}

/// Keeps the largest group of faces that touch.
fn without_crumbs(corners: usize, faces: Vec<[u32; 4]>) -> Vec<[u32; 4]> {
    let mut parent: Vec<u32> = (0..corners as u32).collect();
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    for face in &faces {
        let a = root(&mut parent, face[0]);
        for &other in &face[1..] {
            let b = root(&mut parent, other);
            parent[b as usize] = a;
        }
    }
    let mut counts = vec![0u32; corners];
    faces.iter().for_each(|face| counts[root(&mut parent, face[0]) as usize] += 1);
    let most = (0..corners).max_by_key(|&i| counts[i]).unwrap_or(0) as u32;
    faces.into_iter().filter(|face| root(&mut parent, face[0]) == most).collect()
}

struct Block {
    left: f32,
    right: f32,
    out: f32,
    /// How its front leans to the side and up.
    tilt: Vec2,
}

struct Bed {
    low: f32,
    high: f32,
    blocks: Vec<Block>,
}

/// Layers of rock, cut by upright cracks into blocks that stand out by different amounts.
struct Cliff {
    wide: f32,
    high: f32,
    deep: f32,
    beds: Vec<Bed>,
    seed: u32,
    /// How far the sides and the top fall back.
    ends: f32,
    slant: f32,
}

struct Style {
    wide: f32,
    high: f32,
    /// Thickness of layers, thinnest and thickest.
    beds: [f32; 2],
    /// Width of blocks.
    blocks: [f32; 2],
    /// How much layers and blocks differ in how far they stand out.
    uneven: [f32; 2],
    ends: f32,
    slant: f32,
    /// How ragged the top is, in metres.
    crest: f32,
}

impl Cliff {
    fn new(style: &Style, seed: u32) -> Self {
        let mut luck = Luck::new(seed);
        let mut beds = Vec::new();
        let half = style.wide / 2.0;
        // Cracks run through several layers.
        let mut cracks = vec![-half];
        while *cracks.last().unwrap() < half {
            cracks.push(cracks.last().unwrap() + luck.between(style.blocks[0], style.blocks[1]));
        }
        let tops: Vec<f32> = cracks.iter().map(|_| style.high - luck.next().powi(2) * style.crest).collect();
        let mut low = -2.0;
        while low < style.high {
            // Many thin layers next to a few thick ones.
            let thick = style.beds[0] + (style.beds[1] - style.beds[0]) * luck.next().powf(1.6);
            let back = luck.between(-1.0, 1.0) * style.uneven[0] * if thick < 0.9 { 1.3 } else { 0.8 };
            let mut blocks = Vec::new();
            let mut i = 0;
            while i + 1 < cracks.len() {
                let more = if luck.next() < 0.35 { 2 } else { 1 };
                let next = (i + more).min(cracks.len() - 1);
                // A thin layer breaks off before it stands out far.
                let most = 0.22 + 0.55 * thick;
                if low < tops[i] - 0.3 {
                    blocks.push(Block {
                        left: cracks[i] + luck.between(-0.25, 0.25),
                        right: cracks[next] + luck.between(-0.25, 0.25),
                        out: (back + luck.between(-1.0, 1.0) * style.uneven[1]).min(most),
                        tilt: Vec2::new(luck.between(-0.22, 0.22), luck.between(-0.26, 0.10)),
                    });
                }
                i = next;
            }
            beds.push(Bed { low, high: low + thick, blocks });
            low += thick;
        }
        Self { wide: style.wide, high: style.high, deep: 6.0, beds, seed, ends: style.ends, slant: style.slant }
    }
}

impl Rock for Cliff {
    fn bounds(&self) -> [Vec3; 2] {
        [Vec3::new(-self.wide / 2.0 - 1.0, -2.5, -self.deep), Vec3::new(self.wide / 2.0 + 1.0, self.high + 2.0, 5.0)]
    }

    fn buried(&self, p: Vec3) -> bool {
        p.y < -1.8
    }

    fn is_one_piece(&self) -> bool {
        true
    }

    fn at(&self, p: Vec3) -> f32 {
        let bent = Vec3::new(wave(p, 3.7, self.seed + 1), wave(p, 4.3, self.seed + 2), wave(p, 3.1, self.seed + 3));
        let fine = Vec3::new(wave(p, 0.9, self.seed + 4), wave(p, 0.8, self.seed + 5), wave(p, 1.0, self.seed + 6));
        let mut q = p + bent * 0.42 + fine * 0.10;
        q.x += self.slant * q.y;
        // The sides and the top go back into the ground.
        let side = (q.x / (self.wide / 2.0)).abs();
        // The ends are round like a nose, until front and back meet. Cut off flat they would look like
        // broken pipes where a wall ends on a tower.
        let end = ((side - 0.45) / 0.58).clamp(0.0, 1.0);
        let nose = 1.0 - (1.0 - end * end).sqrt();
        let base =
            -self.ends * 0.45 * smoothstep(0.45, 1.0, side) - self.deep * nose - self.ends * 0.7 * smoothstep(0.72, 1.05, p.y / self.high)
                + 0.9 * wave(Vec3::new(p.x, p.y * 0.55, 0.0), 6.5, self.seed + 7);
        let mut nearest = f32::MAX;
        let mut core = f32::MAX;
        for bed in &self.beds {
            if q.y < bed.low - 1.5 || q.y > bed.high + 1.5 {
                continue;
            }
            let (cy, hy) = ((bed.low + bed.high) / 2.0, (bed.high - bed.low) / 2.0);
            for block in &bed.blocks {
                if q.x < block.left - 1.5 || q.x > block.right + 1.5 {
                    continue;
                }
                let (cx, hx) = ((block.left + block.right) / 2.0, (block.right - block.left) / 2.0);
                let front = base + block.out + block.tilt.x * (q.x - cx) + block.tilt.y * (q.y - cy);
                let round = 0.07 + 0.05 * hy.min(1.0);
                let gap = 0.035;
                let d = Vec3::new((q.x - cx).abs() - hx + gap, (q.y - cy).abs() - hy + gap, q.z - front) + round;
                let far = d.max(Vec3::ZERO).length() + d.max_element().min(0.0) - round;
                // Neighbours touch, so their cracks stay narrow and shallow.
                let h = (0.10 - (nearest - far).abs()).max(0.0) / 0.10;
                nearest = nearest.min(far) - h * h * 0.025;
                let d = Vec3::new((q.x - cx).abs() - hx - 0.1, (q.y - cy).abs() - hy - 0.1, q.z - front + 0.55);
                core = core.min(d.max_element());
            }
        }
        let chips = 0.055 * wave(p, 0.42, self.seed + 8) + 0.03 * wave(p, 0.19, self.seed + 9);
        let pits = (rough(p, 1.6, 3, self.seed + 10) - 0.35).max(0.0) * 0.45;
        // The back is mostly in the ground, but on slim towers and at edges it shows. Its layers are the
        // same, only rounder.
        let layer = self.beds.iter().find(|bed| q.y < bed.high).and_then(|bed| bed.blocks.first()).map_or(0.0, |block| block.out);
        let back = -p.z - self.deep + 1.0 + layer * 0.7 + 0.6 * wave(p, 3.3, self.seed + 13) + smoothstep(0.35, 1.05, side);
        let front = nearest.min(core);
        // Where front and back nearly meet, only splinters would be left.
        let thin = (1.6 + front + back).clamp(0.0, 1.6);
        (front.max(back) + thin * thin * 0.5 + chips + pits).max(-2.2 - p.y)
    }
}

/// A stone between flat faces, as frost breaks them.
struct Stone {
    middle: Vec3,
    turn: Quat,
    size: Vec3,
    faces: Vec<(Vec3, f32)>,
}

impl Stone {
    fn new(luck: &mut Luck, middle: Vec3, size: Vec3, count: usize) -> Self {
        let faces = (0..count).map(|_| (luck.sphere(), luck.between(0.72, 1.0))).collect();
        let turn = Quat::from_axis_angle(luck.sphere(), luck.between(0.0, 6.3));
        Self { middle, turn, size, faces }
    }

    fn far(&self, p: Vec3) -> f32 {
        let q = self.turn.inverse() * (p - self.middle) / self.size;
        if q.length_squared() > 9.0 {
            return (q.length() - 1.2) * self.size.min_element();
        }
        let mut far = q.length() - 1.12;
        for &(n, r) in &self.faces {
            let d = n.dot(q) - r;
            let soft = 0.05;
            let h = (soft - (far - d).abs()).max(0.0) / soft;
            far = far.max(d) + h * h * soft * 0.25;
        }
        far * self.size.min_element()
    }
}

struct Stones {
    all: Vec<Stone>,
    seed: u32,
    /// Size of the bumps on them.
    grain: f32,
    /// Metres of layers in the rock, or 0.
    layers: f32,
}

impl Rock for Stones {
    fn bounds(&self) -> [Vec3; 2] {
        let reach = |stone: &Stone| Vec3::splat(stone.size.max_element() * 1.25);
        let low = self.all.iter().map(|s| s.middle - reach(s)).fold(Vec3::MAX, Vec3::min);
        let high = self.all.iter().map(|s| s.middle + reach(s)).fold(Vec3::MIN, Vec3::max);
        [low, high]
    }

    fn buried(&self, p: Vec3) -> bool {
        self.all.len() > 1 && p.y < -0.6 * self.grain
    }

    fn at(&self, p: Vec3) -> f32 {
        let g = self.grain;
        let bent = Vec3::new(wave(p, 2.3 * g, self.seed), wave(p, 2.1 * g, self.seed + 1), wave(p, 2.5 * g, self.seed + 2));
        let q = p + bent * 0.17 * g;
        let far = self.all.iter().map(|stone| stone.far(q)).fold(f32::MAX, f32::min);
        if far > g {
            return far;
        }
        let mut dents = rough(p, 0.8 * g, 3, self.seed + 3) * 0.085 * g;
        if self.layers > 0.0 {
            let t = (q.y + 0.22 * q.x) / self.layers + 0.6 * wave(p, 2.0 * g, self.seed + 6);
            let f = (t - t.floor() - 0.5).abs() * 2.0;
            dents += 0.09 * g * smoothstep(0.72, 1.0, f);
        }
        far + dents
    }
}

/// How open a place is, from 0 to 1, near and wide.
fn openness(rock: &impl Rock, p: Vec3, n: Vec3, size: f32) -> f32 {
    let mut hidden = 0.0;
    for i in 1..=7 {
        let far = 0.05 * size * (i * i) as f32;
        let free = rock.at(p + n * far);
        hidden += ((far - free) / far).clamp(0.0, 1.0) * 0.55 / i as f32;
    }
    (1.0 - hidden).clamp(0.05, 1.0)
}

/// Turns a rock into meshes. The first has `step` metres between its points, and each next one twice
/// as many.
fn model(rock: &impl Rock, step: f32, levels: usize) -> (Vec<Mesh>, Vec<Level>) {
    let [low, high] = rock.bounds();
    let size = (high - low).max_element() / 10.0;
    let inside = |p: DVec3| rock.at(p.as_vec3());
    let made: Vec<Mesh> = (0..levels)
        .into_par_iter()
        .map(|level| {
            let step = f64::from(step) * f64::from(1u32 << level);
            let from = low.as_dvec3() - step;
            let (corners, faces) = nets(from, high.as_dvec3() + step, step, inside);
            let faces: Vec<[u32; 4]> =
                (faces.into_iter()).filter(|face| !face.iter().all(|&i| rock.buried(from.as_vec3() + corners[i as usize]))).collect();
            let faces = if rock.is_one_piece() { without_crumbs(corners.len(), faces) } else { faces };
            let mut new = vec![u32::MAX; corners.len()];
            let mut used = Vec::new();
            for &i in faces.iter().flatten() {
                if new[i as usize] == u32::MAX {
                    new[i as usize] = used.len() as u32;
                    used.push(i);
                }
            }
            let vertices = used.par_iter().map(|&i| {
                let p = from + corners[i as usize].as_dvec3();
                let n = slope(p, step * 0.45, &inside);
                // Worn edges are lighter, and the bottom of cracks is not.
                let edge = rock.at(p.as_vec3() - n * 0.35 * size) + 0.35 * size;
                Vertex {
                    position: p.as_vec3().to_array(),
                    normal: pack_normal(n),
                    uv: [openness(rock, p.as_vec3(), n, size), (edge / (0.35 * size)).clamp(0.0, 1.0)],
                }
            });
            let at = |i: u32| corners[i as usize];
            let mut triangles = Vec::with_capacity(faces.len() * 2);
            for &[a, b, c, d] in &faces {
                // The shorter diagonal keeps edges crisp.
                let pair = if at(a).distance(at(c)) <= at(b).distance(at(d)) { [[a, b, c], [a, c, d]] } else { [[a, b, d], [b, c, d]] };
                triangles.extend(pair.map(|t| t.map(|i| new[i as usize])));
            }
            Mesh { parts: vec![Part { material: 0, vertices: vertices.collect(), triangles }] }
        })
        .collect();
    let levels = (0..levels as u32)
        .map(|mesh| Level { pieces: vec![Piece { mesh, position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: 1.0 }] })
        .collect();
    (made, levels)
}

fn save(name: &str, rocks: Vec<(Vec<Mesh>, Vec<Level>)>) -> io::Result<()> {
    let mut model = Model {
        materials: vec![Material {
            kind: Kind::Rock,
            tint: Vec3::ONE,
            color: None,
            normal: None,
            surface: None,
            mask: None,
            roughness: 0.85,
            transmission: 0.0,
        }],
        ..Default::default()
    };
    for (meshes, mut levels) in rocks {
        let base = model.meshes.len() as u32;
        for piece in levels.iter_mut().flat_map(|level| &mut level.pieces) {
            piece.mesh += base;
        }
        model.meshes.extend(meshes);
        model.variants.push(Variant { weight: 1.0, group: 0, levels });
    }
    let triangles: Vec<usize> = model.variants[0].levels.iter().map(|level| model.triangles(level)).collect();
    println!("{name:<22} {} variants, triangles {triangles:?}", model.variants.len());
    model.save(Path::new("assets/models").join(format!("{name}.model")))
}

pub fn make() -> io::Result<()> {
    let wall =
        Style { wide: 15.0, high: 17.0, beds: [0.35, 3.6], blocks: [1.2, 4.6], uneven: [0.42, 0.55], ends: 3.4, slant: 0.05, crest: 4.0 };
    let walls = (0..4u32).map(|i| model(&Cliff::new(&Style { slant: 0.06 * (i as f32 - 1.5), ..wall }, 500 + i * 31), 0.17, 5));
    save("rocks/cliff_wall", walls.collect())?;
    let pillar =
        Style { wide: 8.0, high: 22.0, beds: [0.9, 6.5], blocks: [1.0, 3.2], uneven: [0.30, 0.75], ends: 3.0, slant: 0.03, crest: 8.0 };
    save("rocks/cliff_pillar", (0..3u32).map(|i| model(&Cliff::new(&pillar, 700 + i * 31), 0.17, 5)).collect())?;
    // Low and wide, with thin layers: ledges, and the rim at the top of a wall.
    let ledge =
        Style { wide: 17.0, high: 6.5, beds: [0.25, 1.9], blocks: [1.6, 6.0], uneven: [0.75, 0.40], ends: 2.6, slant: 0.10, crest: 1.4 };
    save("rocks/cliff_ledge", (0..3u32).map(|i| model(&Cliff::new(&ledge, 900 + i * 31), 0.13, 5)).collect())?;

    // Boulders, one to a file. Their sizes are those that the ontology states.
    let boulders: Vec<io::Result<()>> = (0..8u32)
        .into_par_iter()
        .map(|i| {
            let mut luck = Luck::new(1100 + i);
            let size = Vec3::new(luck.between(0.95, 1.35), luck.between(0.75, 1.15), luck.between(0.85, 1.2));
            let layers = if i % 3 == 0 { 0.34 } else { 0.0 };
            let stone = Stone::new(&mut luck, Vec3::new(0.0, 0.55, 0.0), size, 13);
            let rock = Stones { all: vec![stone], seed: 1200 + i * 9, grain: 0.75, layers };
            save(&format!("rocks/boulder_{i}"), vec![model(&rock, 0.045, 5)])
        })
        .collect();
    boulders.into_iter().collect::<io::Result<()>>()?;

    // Slabs that break through turf on slopes.
    let outcrops = (0..4u32).map(|i| {
        let mut luck = Luck::new(1300 + i);
        let lean = Quat::from_rotation_x(luck.between(0.15, 0.4));
        let all = (0..6)
            .map(|k| {
                let far = k as f32;
                let at = Vec3::new(luck.between(-3.6, 3.6), luck.between(-0.3, 0.5), luck.between(-1.2, 1.2) + far * 0.1);
                let size = Vec3::new(luck.between(1.4, 2.9), luck.between(0.7, 1.35), luck.between(1.1, 2.0));
                let mut stone = Stone::new(&mut luck, at, size, 11);
                stone.turn = lean * Quat::from_rotation_y(luck.between(-0.5, 0.5));
                stone
            })
            .collect();
        model(&Stones { all, seed: 1400 + i * 9, grain: 1.0, layers: 0.55 }, 0.11, 5)
    });
    save("rocks/outcrop", outcrops.collect())?;

    // Rubble at the foot of walls.
    let rubble = (0..4u32).map(|i| {
        let mut luck = Luck::new(1500 + i);
        let all = (0..46)
            .map(|_| {
                let (a, r) = (luck.between(0.0, 6.3), 3.4 * luck.next().sqrt());
                let size = 0.13 + 0.62 * luck.next().powi(3);
                let at = Vec3::new(a.cos() * r, size * luck.between(0.0, 0.5) - 0.05, a.sin() * r);
                let shape = Vec3::new(luck.between(0.8, 1.4), luck.between(0.6, 1.0), luck.between(0.8, 1.2));
                Stone::new(&mut luck, at, shape * size, 10)
            })
            .collect();
        model(&Stones { all, seed: 1600 + i * 9, grain: 0.35, layers: 0.0 }, 0.06, 5)
    });
    save("rocks/rubble", rubble.collect())
}
