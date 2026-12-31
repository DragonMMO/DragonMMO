//! Animals: models with bones, one for all dragons and one for all sheep. The card moves its corners with
//! their bones in every frame, and blends the shapes and pictures of a young one and an adult of either
//! sex by age.

use std::collections::HashMap;
use std::io;
use std::ops::Range;
use std::path::Path;

use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, DVec3, Vec3, Vec4};
use world::skin::{Corner, Pictures, Shape, Skin};
use world::texture::Packed;

use crate::gpu::{Gpu, Texture};
use crate::nature::upload;
use crate::shader::{Draw, group};

pub const SKIN: [Option<wgpu::VertexBufferLayout>; 2] = [
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<Corner>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm16x2, 2 => Float32x2, 3 => Uint8x4, 4 => Unorm8x4],
    }),
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<Shape>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![5 => Float32x3, 6 => Snorm16x2],
    }),
];
/// So many are drawn of each kind. A server has up to 128 dragons, and the lookout has some of its own.
const MOST: usize = 160;
/// Metres from the eye to where the next simpler shape begins, if the model has one.
const SIMPLER: [f64; 3] = [16.0, 40.0, 110.0];

/// A dragon or a sheep to draw.
#[derive(Clone, Debug)]
pub struct Animal {
    /// Stays the same from frame to frame.
    pub id: u64,
    pub at: DVec3,
    /// 1 for the shape of a hatchling or a lamb, and 0 for that of an adult.
    pub young: f32,
    pub female: bool,
    /// What fire did to its fleece: 0 for nothing, 1 for well done and 2 for burnt.
    pub toasted: f32,
    /// From the model at rest to metres around `at`, for each bone of the model.
    pub bones: Vec<Affine3A>,
}

/// Rows of the matrices from the model to metres relative to the eye, now and in the last frame.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Bone {
    now: [Vec4; 3],
    before: [Vec4; 3],
}

/// How one looks in this frame.
struct Look {
    young: f32,
    female: bool,
    toasted: f32,
    level: usize,
}

pub struct Animals {
    bones_each: usize,
    /// For males and for females.
    corners: [wgpu::Buffer; 2],
    young: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Indices of each material, for the full shape and for each simpler one.
    levels: Vec<Vec<Range<u32>>>,
    /// Colour, normal and surface of each material: for males, females and young ones.
    materials: Vec<[[Texture; 3]; 3]>,
    /// See [`world::skin::Material::pupils`].
    pupils: Vec<[f32; 2]>,
    bones: wgpu::Buffer,
    looks: Vec<Look>,
    /// How many there were to draw in this frame, also those without room.
    wanted: usize,
    /// What the last frame showed, for motion.
    last: HashMap<u64, (DVec3, Vec<Affine3A>)>,
}

impl Animals {
    /// `name` is that of the model.
    pub fn load(gpu: &Gpu, assets: &Path, name: &str) -> io::Result<Self> {
        let skin = Skin::load(assets.join("models").join(name).with_extension("skin"))?;
        let plain = |color: [u8; 4]| {
            let texture = gpu.texture("plain", [1, 1], wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::COPY_DST);
            gpu.upload(&texture.texture, 0, 0, [1, 1], &color);
            texture
        };
        let picture =
            |name: &str| Ok::<_, io::Error>(upload(gpu, name, &Packed::load(assets.join("textures").join(name).with_extension("tex"))?));
        let or = |name: &Option<String>, color: [u8; 4]| name.as_deref().map_or_else(|| Ok(plain(color)), picture);
        let materials = (skin.materials.iter())
            .map(|material| {
                let rough = (material.roughness * 255.0).round() as u8;
                let load = |of: &Pictures| {
                    Ok::<_, io::Error>([picture(&of.color)?, or(&of.normal, [128, 128, 255, 255])?, or(&of.surface, [255, rough, 0, 255])?])
                };
                Ok([load(&material.male)?, load(&material.female)?, load(&material.young)?])
            })
            .collect::<io::Result<_>>()?;
        let females: Vec<Corner> = (skin.corners.iter().zip(&skin.female))
            .map(|(corner, female)| Corner { position: female.position, normal: female.normal, ..*corner })
            .collect();
        Ok(Self {
            bones_each: skin.bones.len(),
            corners: [
                gpu.filled(name, &skin.corners, wgpu::BufferUsages::VERTEX),
                gpu.filled("females", &females, wgpu::BufferUsages::VERTEX),
            ],
            young: gpu.filled("young ones", &skin.young, wgpu::BufferUsages::VERTEX),
            indices: gpu.filled(name, &skin.indices, wgpu::BufferUsages::INDEX),
            levels: (skin.parts.chunks(skin.materials.len().max(1)))
                .map(|parts| {
                    let of = |material: usize| parts.iter().find(|part| part.material as usize == material);
                    (0..skin.materials.len()).map(|i| of(i).map_or(0..0, |part| part.first..part.first + part.count)).collect()
                })
                .collect(),
            materials,
            pupils: skin.materials.iter().map(|material| material.pupils).collect(),
            bones: gpu.buffer("bones", (MOST * skin.bones.len() * size_of::<Bone>()) as u64, wgpu::BufferUsages::STORAGE),
            looks: Vec::new(),
            wanted: 0,
            last: HashMap::new(),
        })
    }

    /// Takes the ones of this frame. Without `moving` they stood still since the last one.
    pub fn show(&mut self, gpu: &Gpu, animals: &[Animal], eye: DVec3, moving: bool) {
        let mut all = Vec::with_capacity(animals.len().min(MOST) * self.bones_each);
        let mut seen = HashMap::new();
        self.looks.clear();
        self.wanted = animals.len();
        for animal in animals.iter().filter(|animal| animal.bones.len() == self.bones_each).take(MOST) {
            let rows = |at: DVec3, bone: &Affine3A| {
                let away = (at - eye).as_vec3() + Vec3::from(bone.translation);
                let m = bone.matrix3;
                [0, 1, 2].map(|i| Vec4::new(m.x_axis[i], m.y_axis[i], m.z_axis[i], away[i]))
            };
            let old = self.last.get(&animal.id).filter(|_| moving);
            let (old_at, old_bones) = old.map_or((animal.at, &animal.bones), |(at, bones)| (*at, bones));
            all.extend(animal.bones.iter().zip(old_bones).map(|(now, old)| Bone { now: rows(animal.at, now), before: rows(old_at, old) }));
            seen.insert(animal.id, (animal.at, animal.bones.clone()));
            let far = animal.at.distance(eye);
            let level = SIMPLER.iter().filter(|&&from| far > from).count().min(self.levels.len() - 1);
            self.looks.push(Look { young: animal.young, female: animal.female, toasted: animal.toasted, level });
        }
        self.last = seen;
        if !all.is_empty() {
            gpu.write(&self.bones, &all);
        }
    }

    /// How many there were to draw, and how many are drawn.
    pub fn room(&self) -> [usize; 2] {
        [self.wanted, self.looks.len()]
    }

    /// For each material the one of males and the one of females.
    pub fn groups(&self, gpu: &Gpu, program: &Draw) -> Vec<[wgpu::BindGroup; 2]> {
        let of = |[a, b, c]: &[Texture; 3], [d, e, f]: &[Texture; 3]| group(gpu, &program.layout, &[&self.bones, a, b, c, d, e, f]);
        self.materials.iter().map(|[male, female, young]| [of(male, young), of(female, young)]).collect()
    }

    /// The pipeline, group 0 and the view are set by whoever calls this.
    pub fn draw(&self, pass: &mut wgpu::RenderPass, groups: &[[wgpu::BindGroup; 2]]) {
        if self.looks.is_empty() {
            return;
        }
        pass.set_vertex_buffer(1, self.young.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for sex in [false, true] {
            let mut some = self.looks.iter().enumerate().filter(|(_, look)| look.female == sex).peekable();
            if some.peek().is_none() {
                continue;
            }
            pass.set_vertex_buffer(0, self.corners[usize::from(sex)].slice(..));
            for (material, groups) in groups.iter().enumerate() {
                pass.set_bind_group(1, &groups[usize::from(sex)], &[]);
                let [grown, young] = self.pupils[material];
                for (i, look) in some.clone() {
                    pass.set_immediates(4, bytemuck::bytes_of(&[look.young, grown, young, look.toasted]));
                    // The number of the instance is that of the first bone.
                    let first = (i * self.bones_each) as u32;
                    pass.draw_indexed(self.levels[look.level][material].clone(), 0, first..first + 1);
                }
            }
        }
    }
}
