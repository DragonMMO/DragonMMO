//! Connects loose twigs of trees. The coarser levels of the models have lost many of the thin twigs
//! that carried others, so those hung in the air. Doing it twice changes nothing more.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use world::model::{Kind, Mesh, Model, Vertex, pack_normal};
use world::nature::Nature;

/// Twigs that are nearer than this to another one count as grown together, in metres.
const TOUCH: f32 = 0.012;
/// What is farther than this from all others goes away.
const FAR: f32 = 2.0;
const CELL: f32 = 0.12;

pub fn make() -> io::Result<()> {
    let nature: Nature = world::read_text("assets/data/nature.ron")?;
    let names: Vec<&String> = nature.objects.iter().map(|kind| &kind.model).filter(|name| name.starts_with("trees/")).collect();
    let lines: Vec<String> = names
        .par_iter()
        .map(|name| {
            let path = Path::new("assets/models").join(format!("{name}.model"));
            let mut model = Model::load(&path)?;
            let mut line = format!("{name}:");
            for variant in &model.variants {
                for level in variant.levels.iter().filter(|level| level.pieces.len() == 1) {
                    let mesh = &mut model.meshes[level.pieces[0].mesh as usize];
                    let is_wood: Vec<bool> =
                        mesh.parts.iter().map(|part| model.materials[part.material as usize].kind != Kind::Leaf).collect();
                    // A twig may move after another one was connected to it, so look again.
                    let mut counts = Vec::new();
                    while counts.len() < 8 && counts.last() != Some(&0) {
                        counts.push(connect(mesh, &is_wood));
                    }
                    line += &format!(" {}", counts.iter().map(usize::to_string).collect::<Vec<_>>().join(">"));
                }
                line += ",";
            }
            model.save(&path)?;
            Ok(line)
        })
        .collect::<io::Result<_>>()?;
    println!("Loose twigs each time, for each variant from its finest to its coarsest level");
    lines.iter().for_each(|line| println!("{}", line.trim_end_matches(',')));
    Ok(())
}

fn root(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
}

/// The nearest place on a triangle.
fn nearest(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let n = (b - a).cross(c - a);
    if n.length_squared() > 1e-16 {
        let q = p - n * ((p - a).dot(n) / n.length_squared());
        let inside = |a: Vec3, b: Vec3| (b - a).cross(q - a).dot(n) >= 0.0;
        if inside(a, b) && inside(b, c) && inside(c, a) {
            return q;
        }
    }
    let on = |a: Vec3, b: Vec3| a + (b - a) * ((p - a).dot(b - a) / (b - a).length_squared().max(1e-12)).clamp(0.0, 1.0);
    [on(a, b), on(b, c), on(c, a)].into_iter().min_by(|x, y| x.distance_squared(p).total_cmp(&y.distance_squared(p))).unwrap_or(a)
}

/// A piece of wood whose triangles hang together.
struct Twig {
    triangles: Vec<usize>,
    /// Its thick end, where it points from there, how long and how thick it is.
    foot: Vec3,
    way: Vec3,
    long: f32,
    thick: f32,
    part: usize,
    /// A corner at its foot, whose bark a new piece takes.
    corner: Vertex,
}

struct Wood {
    /// Which part and which triangle of it.
    from: Vec<(usize, usize)>,
    triangles: Vec<[Vec3; 3]>,
    /// The twig of each triangle.
    twig: Vec<usize>,
    grid: HashMap<IVec3, Vec<u32>>,
}

impl Wood {
    /// The nearest place within a distance on a twig that is allowed.
    fn nearest(&self, p: Vec3, within: f32, mut allowed: impl FnMut(usize) -> bool) -> Option<(f32, Vec3, usize)> {
        let middle = (p / CELL).floor().as_ivec3();
        let mut best: Option<(f32, Vec3, usize)> = None;
        for ring in 0..=(within / CELL).ceil() as i32 {
            let limit = best.map_or(within, |(far, ..)| far);
            if (ring - 1) as f32 * CELL > limit {
                break;
            }
            for x in -ring..=ring {
                for y in -ring..=ring {
                    let edge = x.abs() == ring || y.abs() == ring;
                    for z in (-ring..=ring).step_by(if edge || ring == 0 { 1 } else { 2 * ring as usize }) {
                        for &t in self.grid.get(&(middle + IVec3::new(x, y, z))).into_iter().flatten() {
                            let twig = self.twig[t as usize];
                            let q = nearest(p, self.triangles[t as usize]);
                            let far = q.distance(p);
                            if far <= best.map_or(within, |(far, ..)| far) && allowed(twig) {
                                best = Some((far, q, twig));
                            }
                        }
                    }
                }
            }
        }
        best
    }
}

/// Returns how many twigs were loose.
fn connect(mesh: &mut Mesh, is_wood: &[bool]) -> usize {
    let mut wood = Wood { from: Vec::new(), triangles: Vec::new(), twig: Vec::new(), grid: HashMap::new() };
    for (p, part) in mesh.parts.iter().enumerate().filter(|&(p, _)| is_wood[p]) {
        for (t, triangle) in part.triangles.iter().enumerate() {
            wood.from.push((p, t));
            wood.triangles.push(triangle.map(|i| Vec3::from(part.vertices[i as usize].position)));
        }
    }
    let mut points: HashMap<IVec3, usize> = HashMap::new();
    let mut up = Vec::new();
    let corners: Vec<[usize; 3]> = (wood.triangles.iter())
        .map(|triangle| {
            triangle.map(|p| {
                *points.entry((p * 4000.0).round().as_ivec3()).or_insert_with(|| {
                    up.push(up.len());
                    up.len() - 1
                })
            })
        })
        .collect();
    for [a, b, c] in &corners {
        for other in [b, c] {
            let (x, y) = (root(&mut up, *a), root(&mut up, *other));
            up[x] = y;
        }
    }
    let mut numbers = HashMap::new();
    let mut twigs: Vec<Vec<usize>> = Vec::new();
    for (t, corners) in corners.iter().enumerate() {
        let number = *numbers.entry(root(&mut up, corners[0])).or_insert_with(|| {
            twigs.push(Vec::new());
            twigs.len() - 1
        });
        twigs[number].push(t);
        wood.twig.push(number);
        let [a, b, c] = wood.triangles[t];
        let (low, high) = ((a.min(b).min(c) / CELL).floor().as_ivec3(), (a.max(b).max(c) / CELL).floor().as_ivec3());
        for x in low.x..=high.x {
            for y in low.y..=high.y {
                for z in low.z..=high.z {
                    wood.grid.entry(IVec3::new(x, y, z)).or_default().push(t as u32);
                }
            }
        }
    }
    let twigs: Vec<Twig> = twigs.into_iter().map(|triangles| measure(triangles, &wood, mesh)).collect();

    // The trunk is the twig that begins lowest, of those that are not tiny.
    let high = wood.triangles.iter().flatten().map(|p| p.y).fold(0.0, f32::max);
    let Some(trunk) = (0..twigs.len()).max_by(|&a, &b| {
        let of = |i: usize| twigs[i].thick - twigs[i].foot.y / high.max(0.1);
        of(a).total_cmp(&of(b))
    }) else {
        return 0;
    };
    // Those that touch belong together. The thickest one of each group is the one to connect.
    let mut group: Vec<usize> = (0..twigs.len()).collect();
    for (number, twig) in twigs.iter().enumerate() {
        for p in twig.triangles.iter().flat_map(|&t| wood.triangles[t]).chain([twig.foot]) {
            while let Some((.., other)) = wood.nearest(p, TOUCH, |other| root(&mut group, other) != root(&mut group, number)) {
                let (a, b) = (root(&mut group, number), root(&mut group, other));
                group[a] = b;
            }
        }
    }
    let mut first: HashMap<usize, usize> = HashMap::new();
    for number in 0..twigs.len() {
        let best = first.entry(root(&mut group, number)).or_insert(number);
        if number == trunk || (*best != trunk && twigs[number].thick > twigs[*best].thick) {
            *best = number;
        }
    }
    let mut open: Vec<usize> = first.into_values().filter(|&number| number != trunk).collect();
    // From the thickest to the thinnest.
    open.sort_by(|&a, &b| twigs[b].thick.total_cmp(&twigs[a].thick).then(a.cmp(&b)));
    let mut gone = vec![false; twigs.len()];
    let loose = open.len();
    for number in open {
        let twig = &twigs[number];
        // Thicker ones carry it if there are any around.
        let carries = |group: &mut Vec<usize>, other: usize| root(group, other) != root(group, number);
        let thick = wood.nearest(twig.foot, FAR, |other| twigs[other].thick >= twig.thick * 0.8 && carries(&mut group, other));
        let any = wood.nearest(twig.foot, FAR, |other| carries(&mut group, other));
        let found = match (thick, any) {
            (Some(a), Some(b)) => Some(if a.0 < b.0 * 2.5 + 0.05 { a } else { b }),
            (a, b) => a.or(b),
        };
        let Some((far, at, other)) = found else {
            let own = root(&mut group, number);
            (0..twigs.len()).filter(|&i| root(&mut group, i) == own).for_each(|i| gone[i] = true);
            continue;
        };
        let (a, b) = (root(&mut group, number), root(&mut group, other));
        group[a] = b;
        // A short gap closes when the twig gets longer, which costs nothing.
        if far < (twig.long * 0.6).max(0.10) { stretch(mesh, &wood, twig, at) } else { grow(mesh, twig, at, far) }
    }
    if gone.contains(&true) {
        let mut keep: Vec<Vec<bool>> = mesh.parts.iter().map(|part| vec![true; part.triangles.len()]).collect();
        for (i, &(part, t)) in wood.from.iter().enumerate() {
            keep[part][t] = !gone[wood.twig[i]];
        }
        for (part, keep) in mesh.parts.iter_mut().zip(keep) {
            let mut keep = keep.into_iter();
            part.triangles.retain(|_| keep.next().unwrap_or(true));
        }
    }
    loose
}

fn measure(triangles: Vec<usize>, wood: &Wood, mesh: &Mesh) -> Twig {
    let points = || triangles.iter().flat_map(|&t| wood.triangles[t]);
    let middle = points().sum::<Vec3>() / (triangles.len() * 3) as f32;
    let one = points().max_by(|a, b| a.distance_squared(middle).total_cmp(&b.distance_squared(middle))).unwrap_or(middle);
    let two = points().max_by(|a, b| a.distance_squared(one).total_cmp(&b.distance_squared(one))).unwrap_or(middle);
    let long = one.distance(two);
    let way = (two - one).normalize_or(Vec3::Y);
    // The middle and the thickness at an end.
    let end = |at: Vec3, way: Vec3| {
        let near: Vec<Vec3> = points().filter(|p| (*p - at).dot(way) < (long * 0.06).max(0.004)).collect();
        let middle = near.iter().sum::<Vec3>() / near.len().max(1) as f32;
        let out = near.iter().map(|&p| (p - middle).reject_from_normalized(way).length()).sum::<f32>() / near.len().max(1) as f32;
        (middle, out)
    };
    let ((a, thick_a), (b, thick_b)) = (end(one, way), end(two, -way));
    let (foot, thick, way) = if thick_a >= thick_b { (a, thick_a, way) } else { (b, thick_b, -way) };
    let (part, corner) = (triangles.iter())
        .flat_map(|&t| {
            let (p, t) = wood.from[t];
            mesh.parts[p].triangles[t].map(|i| (p, mesh.parts[p].vertices[i as usize]))
        })
        .min_by(|a, b| Vec3::from(a.1.position).distance_squared(foot).total_cmp(&Vec3::from(b.1.position).distance_squared(foot)))
        .unwrap_or_default();
    Twig { triangles, foot, way, long, thick, part, corner }
}

/// Moves the foot of a twig to a branch.
fn stretch(mesh: &mut Mesh, wood: &Wood, twig: &Twig, to: Vec3) {
    for &number in &twig.triangles {
        let (part, t) = wood.from[number];
        let part = &mut mesh.parts[part];
        for (i, was) in part.triangles[t].into_iter().zip(wood.triangles[number]) {
            let along = (was - twig.foot).dot(twig.way);
            if along < (twig.long * 0.06).max(0.004) {
                part.vertices[i as usize].position = (was + to - twig.foot).to_array();
            }
        }
    }
}

/// Adds the missing piece from a branch to the foot of a twig. It leaves in the direction of the twig.
fn grow(mesh: &mut Mesh, twig: &Twig, from: Vec3, far: f32) {
    let part = &mut mesh.parts[twig.part];
    let steps = if far > 0.3 { 2 } else { 1 };
    let thick = twig.thick.clamp(0.0018, 0.03);
    let bend = twig.foot - twig.way * far * 0.45;
    let first = part.vertices.len() as u32;
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let at = from.lerp(bend, t).lerp(bend.lerp(twig.foot, t), t);
        let way = (bend - from).lerp(twig.foot - bend, t).normalize_or(twig.way);
        let side = way.any_orthonormal_vector();
        let other = way.cross(side);
        for k in 0..3 {
            let (sin, cos) = (k as f32 / 3.0 * std::f32::consts::TAU).sin_cos();
            let out = side * cos + other * sin;
            let uv = [twig.corner.uv[0] + k as f32 * 0.002, twig.corner.uv[1] + t * 0.02];
            part.vertices.push(Vertex { position: (at + out * thick * (1.3 - 0.3 * t)).to_array(), normal: pack_normal(out), uv });
        }
    }
    for step in 0..steps {
        for k in 0..3 {
            let (a, b) = (first + step * 3 + k, first + step * 3 + (k + 1) % 3);
            part.triangles.extend([[a, b, a + 3], [b, b + 3, a + 3]]);
        }
    }
}
