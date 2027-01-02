//! Loads trees, rocks and plants into the big buffers that the card draws from.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;

use bytemuck::{Pod, Zeroable};
use glam::{IVec3, Vec2, Vec3};
use rayon::prelude::*;
use world::model::{Level, Model, unpack_normal};
use world::nature::{Nature, Sort};
use world::noise::{hash, unit};
use world::texture::{Format, Packed, versions};

use crate::gpu::{Gpu, Texture};
use crate::simpler::simpler;

/// Entries of `pictures` in the shaders.
pub const PICTURES: u32 = 64;
/// Has to be more than there are draws. `MOST_BATCHES` in the shaders is the same.
pub const MOST_BATCHES: usize = 2048;
const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct Corner {
    at: [u16; 4],
    normal: [i16; 2],
    uv: [u16; 2],
}

pub const CORNER: wgpu::VertexBufferLayout = wgpu::VertexBufferLayout {
    array_stride: size_of::<Corner>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Uint16x4, 1 => Snorm16x2, 2 => Unorm16x2],
};

#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
#[repr(C)]
struct Kind {
    first: u32,
    variants: u32,
    middle: f32,
    radius: f32,
    shadow: u32,
    unused: [u32; 3],
}

#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
struct Variant {
    limit: u32,
    first: u32,
    levels: u32,
    /// The batch with pictures for far away, or [`NONE`].
    far: u32,
}

#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
struct Batch {
    low: [f32; 3],
    indices: u32,
    span: [f32; 3],
    first_index: u32,
    uv_low: [f32; 2],
    uv_span: [f32; 2],
    base_vertex: i32,
    triangles: f32,
    height: f32,
    sway: f32,
    leaf: [f32; 2],
    kite: [f32; 2],
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Material {
    tint: [f32; 3],
    roughness: f32,
    color: u32,
    normal: u32,
    surface: u32,
    transmission: f32,
    foot: f32,
    /// How much of the colour of the ground its green takes.
    ground: f32,
    room: [f32; 2],
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Plant {
    likes: [f32; 8],
    scale: [f32; 2],
    tall: f32,
    kind: u32,
}

pub struct Library {
    pub corners: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub kinds: wgpu::Buffer,
    pub variants: wgpu::Buffer,
    pub batches: wgpu::Buffer,
    pub plants: wgpu::Buffer,
    pub materials: wgpu::Buffer,
    pub pictures: Vec<Texture>,
    /// Batches from here on are pictures of far trees.
    pub batch_count: usize,
    /// Colours and shapes of these pictures.
    pub faces: [Texture; 2],
    /// Name of the files, the finest mesh and the batch of each tree that has pictures.
    pub portraits: Vec<Portrait>,
    /// For each kind, up to which luck each of its variants goes, and its place in `portraits` if it has one.
    looks: Vec<Vec<(u32, Option<usize>)>>,
    /// Height of the middle, and radius, of a ball around each kind.
    pub balls: Vec<[f32; 2]>,
}

pub struct Portrait {
    pub name: String,
    pub indices: std::ops::Range<u32>,
    pub base: i32,
    /// The mesh and the pictures.
    pub batches: [u32; 2],
}

/// Pictures along each side of a texture of a far tree, and the pixels of each. The same as in
/// `faces.wgsl`.
pub const FACES: u32 = 8;
pub const FACE_SIDE: u32 = 192;

/// One mesh while it is made: corners with their material, and triangles.
#[derive(Clone, Default)]
pub struct Shape {
    pub corners: Vec<Loose>,
    pub triangles: Vec<[u32; 3]>,
}

#[derive(Clone, Copy)]
pub struct Loose {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    pub material: u32,
}

/// A model with all levels that the game draws, finest first.
struct Ready {
    /// Limit of the luck, and the levels.
    variants: Vec<(u32, Vec<Shape>)>,
    materials: Vec<world::model::Material>,
    sway: f32,
}

pub fn load(gpu: &Gpu, assets: &Path, nature: &Nature) -> io::Result<Library> {
    let jobs: Vec<(&str, Option<Sort>, usize)> = (nature.objects.iter())
        .map(|kind| (kind.model.as_str(), Some(kind.sort), usize::MAX))
        .chain(nature.plants.iter().map(|plant| (plant.model.as_str(), None, plant.variants as usize)))
        .collect();
    let ready: Vec<Ready> = (jobs.par_iter())
        .map(|&(name, sort, most)| {
            let model = Model::load(assets.join("models").join(format!("{name}.model")))?;
            Ok(prepare(model, name, sort, most))
        })
        .collect::<io::Result<_>>()?;

    let mut names: HashMap<String, u32> = HashMap::new();
    let mut ordered = Vec::new();
    let mut picture = |name: &Option<String>| {
        name.as_ref().map_or(NONE, |name| {
            *names.entry(name.clone()).or_insert_with(|| {
                ordered.push(name.clone());
                ordered.len() as u32 - 1
            })
        })
    };
    let (mut corners, mut indices) = (Vec::<Corner>::new(), Vec::<u32>::new());
    let (mut kinds, mut variants, mut batches) = (Vec::new(), Vec::new(), Vec::new());
    let mut materials = Vec::new();
    let mut portraits = Vec::new();
    let mut looks = Vec::new();
    let mut far = Vec::new();
    for (model, &(name, sort, _)) in ready.iter().zip(&jobs) {
        let first_material = materials.len() as u32;
        materials.extend(model.materials.iter().map(|m| Material {
            tint: m.tint.to_array(),
            roughness: m.roughness,
            color: picture(&m.color),
            normal: picture(&m.normal),
            surface: picture(&m.surface),
            // Rock is marked by a number below 0.
            transmission: if m.kind == world::model::Kind::Rock { -1.0 } else { m.transmission },
            // Birches are dark at the foot and white above.
            foot: if m.color.as_ref().is_some_and(|name| name.starts_with("silver_bark")) { 0.36 } else { 0.0 },
            // Ferns are green by themselves. Shrubs would look black in a meadow without its colour.
            ground: if name.ends_with("fern") { 0.12 } else { 0.7 },
            room: [0.0; 2],
        }));
        let all = model.variants.iter().flat_map(|variant| &variant.1[..1]).flat_map(|shape| &shape.corners);
        let (low, high) = bounds(all.clone().map(|corner| corner.position));
        let middle = Vec3::Y * (low.y + high.y) / 2.0;
        let radius = all.map(|corner| corner.position.distance(middle)).fold(0.0, f32::max);
        kinds.push(Kind {
            first: variants.len() as u32,
            variants: model.variants.len() as u32,
            middle: middle.y,
            radius,
            // Grass glows around a small shadow, so without that light it would be a black hole.
            shadow: u32::from(sort.is_some() || name.ends_with("fern") || name.ends_with("reeds")),
            unused: [0; 3],
        });
        let mut own = Vec::new();
        for (number, (limit, levels)) in model.variants.iter().enumerate() {
            own.push((*limit, is_tree(sort).then_some(portraits.len())));
            let first = batches.len() as u32;
            variants.push(Variant { limit: *limit, first, levels: levels.len() as u32, far: NONE });
            if is_tree(sort) {
                portraits.push(Portrait {
                    name: format!("{name}_{number}"),
                    indices: indices.len() as u32..(indices.len() + levels[0].triangles.len() * 3) as u32,
                    base: corners.len() as i32,
                    batches: [first, 0],
                });
                let points = levels[0].corners.iter().map(|corner| corner.position);
                let wide = points.clone().map(|p| p.x.hypot(p.z)).fold(0.0, f32::max) * 1.01;
                let (low, high) = bounds(points);
                far.push((
                    variants.len() - 1,
                    Batch {
                        low: [-wide, low.y, -wide],
                        indices: far.len() as u32,
                        span: [wide * 2.0, high.y - low.y, wide * 2.0],
                        first_index: 0,
                        uv_low: [0.0, radius],
                        uv_span: [0.0; 2],
                        base_vertex: 0,
                        triangles: 2.0,
                        height: high.y.max(0.05),
                        sway: model.sway,
                        leaf: [0.0; 2],
                        kite: [0.0; 2],
                    },
                ));
            }
            for shape in levels {
                let (low, high) = bounds(shape.corners.iter().map(|corner| corner.position));
                let uvs = shape.corners.iter().map(|corner| corner.uv.extend(0.0));
                let (uv_low, uv_high) = bounds(uvs);
                let (leaf, kite) = if is_tree(sort) { leaf_size(shape, &model.materials) } else { ([0.0; 2], [0.0; 2]) };
                let (span, uv_span) = ((high - low).max(Vec3::splat(1e-4)), (uv_high - uv_low).max(Vec3::splat(1e-4)));
                batches.push(Batch {
                    low: low.to_array(),
                    indices: shape.triangles.len() as u32 * 3,
                    span: span.to_array(),
                    first_index: indices.len() as u32,
                    uv_low: uv_low.truncate().to_array(),
                    uv_span: uv_span.truncate().to_array(),
                    base_vertex: corners.len() as i32,
                    triangles: shape.triangles.len() as f32,
                    height: high.y.max(0.05),
                    sway: model.sway,
                    leaf,
                    kite,
                });
                indices.extend(shape.triangles.iter().flatten());
                corners.extend(shape.corners.iter().map(|corner| {
                    let at = ((corner.position - low) / span * 65535.0).round();
                    let uv = ((corner.uv.extend(0.0) - uv_low) / uv_span * 65535.0).round();
                    let material = (first_material + corner.material) as u16;
                    Corner {
                        at: [at.x as u16, at.y as u16, at.z as u16, material],
                        normal: world::model::pack_normal(corner.normal),
                        uv: [uv.x as u16, uv.y as u16],
                    }
                }));
            }
        }
        looks.push(own);
    }
    let batch_count = batches.len();
    for (portrait, (variant, batch)) in portraits.iter_mut().zip(far) {
        variants[variant].far = batches.len() as u32;
        portrait.batches[1] = batches.len() as u32;
        batches.push(batch);
    }
    assert!(batches.len() < MOST_BATCHES, "{} draws are more than there is room for", batches.len());
    assert!(ordered.len() <= PICTURES as usize, "{} textures are more than there is room for", ordered.len());

    let plants: Vec<Plant> = (nature.plants.iter().enumerate())
        .map(|(i, plant)| Plant {
            likes: plant.likes,
            scale: [plant.least_scale, plant.most_scale],
            tall: f32::from(is_tall(&plant.model)),
            kind: (nature.objects.len() + i) as u32,
        })
        .collect();
    let packed: Vec<Packed> = (ordered.par_iter())
        .map(|name| Packed::load(assets.join("textures").join(name).with_extension("tex")))
        .collect::<io::Result<_>>()?;
    let pictures = ordered.iter().zip(&packed).map(|(name, packed)| upload(gpu, name, packed)).collect();
    let faces = faces(gpu, assets, &portraits)?;
    let storage = wgpu::BufferUsages::STORAGE;
    Ok(Library {
        corners: gpu.filled("corners", &corners, wgpu::BufferUsages::VERTEX),
        indices: gpu.filled("indices", &indices, wgpu::BufferUsages::INDEX),
        kinds: gpu.filled("kinds", &kinds, storage),
        variants: gpu.filled("variants", &variants, storage),
        batches: gpu.filled("batches", &batches, storage),
        plants: gpu.filled("plants", &plants, storage),
        materials: gpu.filled("materials", &materials, storage),
        pictures,
        batch_count,
        faces,
        portraits,
        looks,
        balls: kinds.iter().map(|kind| [kind.middle, kind.radius]).collect(),
    })
}

impl Library {
    /// The place in `portraits` of a tree of this kind and luck, as `cull.wgsl` picks it.
    pub fn portrait(&self, kind: u16, luck: u16) -> Option<usize> {
        let looks = self.looks.get(usize::from(kind))?;
        looks.iter().find(|(limit, _)| u32::from(luck) < *limit).or(looks.last())?.1
    }
}

fn is_tree(sort: Option<Sort>) -> bool {
    !matches!(sort, None | Some(Sort::Rock | Sort::Cliff))
}

/// Loads the pictures of far trees, one layer for each. Without files they stay empty.
fn faces(gpu: &Gpu, assets: &Path, portraits: &[Portrait]) -> io::Result<[Texture; 2]> {
    let side = FACES * FACE_SIDE;
    let mips = FACE_SIDE.ilog2() - 1;
    let make = |ending: &str, format| {
        let size = [side, side, portraits.len().max(1) as u32];
        let texture = gpu.texture_with("far trees", size, mips, wgpu::TextureDimension::D2, format, wgpu::TextureUsages::COPY_DST);
        for (layer, portrait) in portraits.iter().enumerate() {
            let path = assets.join("textures").join(format!("{}_{ending}.tex", portrait.name));
            let packed = match Packed::load(&path) {
                Ok(packed) if packed.width == side && packed.height == side => packed,
                Ok(_) => return Err(io::Error::other(format!("{} has another size", path.display()))),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    eprintln!("{} is missing. Run `tools portraits`.", path.display());
                    continue;
                }
                Err(error) => return Err(error),
            };
            let mut from = 0;
            for (mip, (width, height)) in versions(side, side).take(mips as usize).enumerate() {
                let size = width.div_ceil(4) as usize * height.div_ceil(4) as usize * 16;
                gpu.upload(&texture.texture, mip as u32, layer as u32, [width, height], &packed.blocks[from..from + size]);
                from += size;
            }
        }
        Ok(texture)
    };
    Ok([make("color", wgpu::TextureFormat::Bc7RgbaUnormSrgb)?, make("shape", wgpu::TextureFormat::Bc7RgbaUnorm)?])
}

/// Metres across and along the picture of one leaf, on average over a tree. Then where a leaf is widest,
/// as parts of its picture: across from its middle, and along from the stalk. Each of the 3 by 3 leaves
/// in the texture has a square to itself.
fn leaf_size(shape: &Shape, materials: &[world::model::Material]) -> ([f32; 2], [f32; 2]) {
    let (mut size, mut kite, mut count) = (Vec2::ZERO, Vec2::ZERO, 0);
    for triangle in &shape.triangles {
        let corners = triangle.map(|i| &shape.corners[i as usize]);
        if materials[corners[0].material as usize].transmission <= 0.0 {
            continue;
        }
        if let Some(one) = picture_size(corners) {
            size += one / 3.0;
            let at = corners.map(|corner| {
                let cell = ((corner.uv + 0.004) * 3.0).fract();
                Vec2::new((cell.x - 0.512).abs(), (cell.y - 0.097) / 0.83)
            });
            kite += at.into_iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or_default();
            count += 1;
        }
    }
    let count = count.max(1) as f32;
    ((size / count).to_array(), (kite / count).to_array())
}

/// Metres that a whole picture covers across and along, where it lies on this triangle.
fn picture_size([a, b, c]: [&Loose; 3]) -> Option<Vec2> {
    let (p, q) = (b.position - a.position, c.position - a.position);
    let (s, t) = (b.uv - a.uv, c.uv - a.uv);
    let area = s.perp_dot(t).abs();
    (area > 1e-6).then(|| Vec2::new((p * t.y - q * s.y).length(), (q * s.x - p * t.x).length()) / area)
}

/// Bark is stretched on many trees, and far too large on the thickest. This lays its picture so that it
/// covers about a square metre at the foot of the trunk. It still meets itself on the other side.
fn lay_bark(shapes: &mut [Shape], materials: &[world::model::Material]) {
    let first = &shapes[0];
    let high = first.corners.iter().map(|corner| corner.position.y).fold(0.0, f32::max);
    let mut sums = vec![(Vec2::ZERO, 0.0); materials.len()];
    for triangle in &first.triangles {
        let corners = triangle.map(|i| &first.corners[i as usize]);
        let material = corners[0].material as usize;
        if materials[material].transmission > 0.0 || corners[0].position.y > high * 0.08 {
            continue;
        }
        if let Some(size) = picture_size(corners) {
            let [a, b, c] = corners.map(|corner| corner.position);
            let area = (b - a).cross(c - a).length();
            sums[material].0 += size * area;
            sums[material].1 += area;
        }
    }
    let Some((bark, &(sum, area))) = sums.iter().enumerate().max_by(|a, b| a.1.1.total_cmp(&b.1.1)) else { return };
    if area == 0.0 {
        return;
    }
    let size = sum / area;
    let around = (size.x / 1.1).round().max(1.0);
    let more = Vec2::new(around, (size.y * around / size.x).clamp(1.0, 24.0));
    for corner in shapes.iter_mut().flat_map(|shape| &mut shape.corners).filter(|corner| corner.material as usize == bark) {
        corner.uv *= more;
    }
}

/// The models have needles on pieces like arrowheads, with a stalk, a tip, a notch and another tip. Real
/// twigs end in one point, so the notch becomes the tip, and the tips become the sides.
fn point_twigs(shape: &mut Shape, materials: &[world::model::Material]) {
    for i in 1..shape.triangles.len() {
        let ([stalk, right, notch], [other, same, left]) = (shape.triangles[i - 1], shape.triangles[i]);
        let is_piece = stalk == other && notch == same;
        if !is_piece || materials[shape.corners[stalk as usize].material as usize].transmission <= 0.0 {
            continue;
        }
        let [from, right_at, notch_at, left_at] = [stalk, right, notch, left].map(|i| shape.corners[i as usize]);
        let mut put = |i: u32, out: Loose, a: f32, b: f32| {
            let corner = &mut shape.corners[i as usize];
            corner.position = from.position + (out.position - from.position) * a + (notch_at.position - from.position) * b;
            corner.uv = from.uv + (out.uv - from.uv) * a + (notch_at.uv - from.uv) * b;
        };
        put(right, right_at, 0.72, -0.28);
        put(left, left_at, 0.72, -0.28);
        put(notch, notch_at, 0.0, 1.8);
    }
}

/// Triangles of a rock that is hardly larger than a pixel.
const LEAST_ROCK: usize = 12;

/// How much light needles and broad leaves let through. `nature.wgsl` tells them apart by it.
const NEEDLES: f32 = 0.25;
const LEAVES: f32 = 0.51;

/// Tall plants are seen from farther away, and stand farther apart.
fn is_tall(model: &str) -> bool {
    ["fern", "bramble", "reeds", "sprout"].iter().any(|name| model.ends_with(name))
}

fn bounds(points: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    points.fold((Vec3::MAX, Vec3::MIN), |(low, high), p| (low.min(p), high.max(p)))
}

fn prepare(model: Model, name: &str, sort: Option<Sort>, most: usize) -> Ready {
    let used = &model.variants[..model.variants.len().min(most)];
    let sum: f32 = used.iter().map(|variant| variant.weight.max(1e-3)).sum();
    let mut share = 0.0;
    let variants = (used.iter().enumerate())
        .map(|(i, variant)| {
            share += variant.weight.max(1e-3) / sum;
            // The finest level of trees is put together from hundreds of pieces, for ray tracing.
            let levels = variant.levels.iter().filter(|level| level.pieces.len() == 1);
            let mut shapes: Vec<Shape> = levels.map(|level| gather(&model, level)).collect();
            let seed = hash(i as i32, name.len() as i32, 77);
            let finest = shapes[0].triangles.len();
            match sort {
                // Thousands of pieces of cliff are in sight, and most of them are only a few pixels large.
                Some(Sort::Rock | Sort::Cliff) => {
                    let more = simpler(shapes.last().expect("a model has levels"), LEAST_ROCK);
                    shapes.extend(more);
                }
                // Pictures take over from the coarsest mesh, which would look like cut paper.
                Some(_) => {
                    shapes.retain(|shape| shape.triangles.len() > 2500 || shape.triangles.len() * 4 > finest);
                    // The steps between the models are large, so one goes into each of them.
                    for i in (1..shapes.len()).rev() {
                        if let Some(shape) = between(&shapes[i - 1], &shapes[i], &model.materials, seed) {
                            shapes.insert(i, shape);
                        }
                    }
                    lay_bark(&mut shapes, &model.materials);
                    if matches!(sort, Some(Sort::Grand | Sort::Pine)) {
                        shapes.iter_mut().for_each(|shape| point_twigs(shape, &model.materials));
                    }
                }
                None => {
                    // Some have a simple form of their own for farther away.
                    let simple =
                        (["flowers", "straw"].iter().any(|one| name.ends_with(one)) && shapes.len() > 1).then(|| shapes.swap_remove(1));
                    shapes.truncate(1);
                    let first = shapes[0].clone();
                    let end = simple.as_ref().map_or(12, |simple| (simple.triangles.len() * 2).max(first.triangles.len() / 9));
                    // Small steps, so that nobody sees them.
                    let mut target = first.triangles.len() / 2;
                    while target >= end {
                        shapes.push(thin(&first, target, seed));
                        target /= 2;
                    }
                    if let Some(simple) = simple {
                        let mut target = simple.triangles.len() / 2;
                        shapes.push(simple.clone());
                        while target >= 12 {
                            shapes.push(thin(&simple, target, seed));
                            target /= 2;
                        }
                    }
                }
            }
            ((share * 65536.0) as u32, shapes)
        })
        .collect();
    let sway = match sort {
        Some(Sort::Rock | Sort::Cliff) => 0.0,
        Some(Sort::Dead) => 0.08,
        Some(Sort::Grand) => 0.55,
        Some(Sort::Young) => 0.22,
        Some(_) => 0.42,
        None if name.ends_with("litter") => 0.0,
        None => 0.10,
    };
    // Some models share one list of materials between needles and broad leaves.
    let mut materials = model.materials;
    let through = match sort {
        Some(Sort::Grand | Sort::Pine) => Some(NEEDLES),
        Some(Sort::Broadleaf | Sort::Young) => Some(LEAVES),
        _ => None,
    };
    if let Some(through) = through {
        materials.iter_mut().filter(|material| material.transmission > 0.0).for_each(|material| material.transmission = through);
    }
    Ready { variants, materials, sway }
}

fn gather(model: &Model, level: &Level) -> Shape {
    let mut shape = Shape::default();
    for piece in &level.pieces {
        for part in &model.meshes[piece.mesh as usize].parts {
            let base = shape.corners.len() as u32;
            shape.corners.extend(part.vertices.iter().map(|v| Loose {
                position: piece.position + piece.rotation * (Vec3::from(v.position) * piece.scale),
                normal: piece.rotation * unpack_normal(v.normal),
                uv: v.uv.into(),
                material: part.material,
            }));
            shape.triangles.extend(part.triangles.iter().map(|t| t.map(|i| i + base)));
        }
    }
    shape
}

/// A tree between two levels of detail. It has the wood of the coarser one, and its leaves are in the middle:
/// fewer than in the finer one, and larger, so the crown stays as full. Leaves that are in both are also here.
fn between(finer: &Shape, coarser: &Shape, materials: &[world::model::Material], seed: u32) -> Option<Shape> {
    let leafy = |shape: &Shape, t: &[u32; 3]| materials[shape.corners[t[0] as usize].material as usize].transmission > 0.0;
    // Each leaf is two triangles that begin at its stalk.
    let leaves = |shape: &Shape| -> Vec<[u32; 4]> {
        let pairs = shape.triangles.windows(2).filter(|t| t[0][0] == t[1][0] && t[0][2] == t[1][1] && leafy(shape, &t[0]));
        pairs.map(|t| [t[0][0], t[0][1], t[0][2], t[1][2]]).collect()
    };
    let (fine, coarse) = (leaves(finer), leaves(coarser));
    if coarse.is_empty() || fine.len() < coarse.len() * 2 {
        return None;
    }
    // They grow around their middle, which is the same in all levels.
    let middle = |shape: &Shape, leaf: &[u32; 4]| leaf.iter().map(|&i| shape.corners[i as usize].position).sum::<Vec3>() / 4.0;
    let place = |shape: &Shape, leaf: &[u32; 4]| (middle(shape, leaf) * 500.0).round().as_ivec3();
    let stay: HashSet<IVec3> = coarse.iter().map(|leaf| place(coarser, leaf)).collect();
    let both = fine.iter().filter(|leaf| stay.contains(&place(finer, leaf))).count();
    let target = ((fine.len() * coarse.len()) as f32).sqrt();
    let share = (target - both as f32) / (fine.len() - both).max(1) as f32;
    let mut result = Shape::default();
    let mut known = HashMap::new();
    for t in coarser.triangles.iter().filter(|t| !leafy(coarser, t)) {
        result.triangles.push(t.map(|i| {
            *known.entry(i).or_insert_with(|| {
                result.corners.push(coarser.corners[i as usize]);
                result.corners.len() as u32 - 1
            })
        }));
    }
    let wider = (fine.len() as f32 / target).sqrt();
    for (i, leaf) in fine.iter().enumerate() {
        if !stay.contains(&place(finer, leaf)) && unit(hash(i as i32, 1, seed)) >= share {
            continue;
        }
        let middle = middle(finer, leaf);
        let base = result.corners.len() as u32;
        result.corners.extend(leaf.map(|i| {
            let corner = finer.corners[i as usize];
            Loose { position: middle + (corner.position - middle) * wider, ..corner }
        }));
        result.triangles.extend([[base, base + 1, base + 2], [base, base + 2, base + 3]]);
    }
    Some(result)
}

/// Keeps some of the blades and leaves of a small plant and makes them wider, so the whole covers as
/// much as before.
fn thin(shape: &Shape, target: usize, seed: u32) -> Shape {
    let pieces = split(shape);
    let share = (target as f32 / shape.triangles.len() as f32).min(1.0);
    let mut result = Shape::default();
    for (i, piece) in pieces.iter().enumerate() {
        // The same luck at every step, so a coarser form never has a piece that the finer one lacks.
        if unit(hash(i as i32, 0, seed)) < share {
            add(shape, piece, share.powf(-0.62), &mut result);
        }
    }
    if result.triangles.is_empty() {
        add(shape, &pieces[0], 1.0, &mut result);
    }
    result
}

fn add(shape: &Shape, piece: &[[u32; 3]], wide: f32, to: &mut Shape) {
    let mut known = HashMap::new();
    let sum: Vec3 = piece.iter().flatten().map(|&i| shape.corners[i as usize].position).sum();
    let middle = sum / (piece.len() * 3) as f32;
    for t in piece {
        to.triangles.push(t.map(|i| {
            *known.entry(i).or_insert_with(|| {
                let mut corner = shape.corners[i as usize];
                let out = corner.position - middle;
                corner.position = middle + out * Vec3::new(wide, 1.0, wide);
                to.corners.push(corner);
                to.corners.len() as u32 - 1
            })
        }));
    }
}

/// Splits a mesh into pieces that don't touch each other.
fn split(shape: &Shape) -> Vec<Vec<[u32; 3]>> {
    let mut parent: Vec<u32> = (0..shape.corners.len() as u32).collect();
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    let mut places = HashMap::new();
    for (i, corner) in shape.corners.iter().enumerate() {
        let key = (corner.position.to_array().map(f32::to_bits), corner.material);
        let first = *places.entry(key).or_insert(i as u32);
        let (a, b) = (root(&mut parent, first), root(&mut parent, i as u32));
        parent[b as usize] = a;
    }
    for t in &shape.triangles {
        for (a, b) in [(t[0], t[1]), (t[0], t[2])] {
            let (a, b) = (root(&mut parent, a), root(&mut parent, b));
            parent[b as usize] = a;
        }
    }
    let mut pieces: HashMap<u32, Vec<[u32; 3]>> = HashMap::new();
    let mut order = Vec::new();
    for t in &shape.triangles {
        let which = root(&mut parent, t[0]);
        pieces
            .entry(which)
            .or_insert_with(|| {
                order.push(which);
                Vec::new()
            })
            .push(*t);
    }
    order.iter().map(|which| pieces.remove(which).unwrap_or_default()).collect()
}

pub fn upload(gpu: &Gpu, name: &str, packed: &Packed) -> Texture {
    let format = match packed.format {
        Format::Color => wgpu::TextureFormat::Bc7RgbaUnormSrgb,
        Format::Data => wgpu::TextureFormat::Bc7RgbaUnorm,
        Format::Normal => wgpu::TextureFormat::Bc5RgUnorm,
    };
    // Sides have to be whole blocks. All of ours are.
    let sizes: Vec<(u32, u32)> = versions(packed.width, packed.height).collect();
    let texture = gpu.texture_with(
        name,
        [packed.width, packed.height, 1],
        sizes.len() as u32,
        wgpu::TextureDimension::D2,
        format,
        wgpu::TextureUsages::COPY_DST,
    );
    let mut from = 0;
    for (mip, &(width, height)) in sizes.iter().enumerate() {
        let size = width.div_ceil(4) as usize * height.div_ceil(4) as usize * 16;
        gpu.upload(&texture.texture, mip as u32, 0, [width, height], &packed.blocks[from..from + size]);
        from += size;
    }
    texture
}
