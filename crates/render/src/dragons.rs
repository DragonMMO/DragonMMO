//! Dragons: a model with bones. The card moves its corners with their bones in every frame, and blends
//! the shapes and pictures of a hatchling and an adult of either sex by age.

use std::collections::HashMap;
use std::io;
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
const MOST: usize = 64;

/// A dragon to draw.
#[derive(Clone, Debug)]
pub struct Dragon {
    /// Stays the same from frame to frame.
    pub id: u64,
    pub at: DVec3,
    /// 1 for the shape of a hatchling, and 0 for that of an adult.
    pub young: f32,
    pub female: bool,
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

struct Part {
    material: usize,
    indices: std::ops::Range<u32>,
}

pub struct Dragons {
    bones_each: usize,
    /// For males and for females.
    corners: [wgpu::Buffer; 2],
    young: wgpu::Buffer,
    indices: wgpu::Buffer,
    parts: Vec<Part>,
    /// Colour, normal and surface of each material: for males, females and hatchlings.
    materials: Vec<[[Texture; 3]; 3]>,
    /// See [`world::skin::Material::pupils`].
    pupils: Vec<[f32; 2]>,
    bones: wgpu::Buffer,
    /// How young each dragon of this frame is, and whether it is a female.
    looks: Vec<(f32, bool)>,
    /// What the last frame showed, for motion.
    last: HashMap<u64, (DVec3, Vec<Affine3A>)>,
}

impl Dragons {
    pub fn load(gpu: &Gpu, assets: &Path) -> io::Result<Self> {
        let skin = Skin::load(assets.join("models/dragon.skin"))?;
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
                gpu.filled("dragon", &skin.corners, wgpu::BufferUsages::VERTEX),
                gpu.filled("female dragon", &females, wgpu::BufferUsages::VERTEX),
            ],
            young: gpu.filled("young dragon", &skin.young, wgpu::BufferUsages::VERTEX),
            indices: gpu.filled("dragon", &skin.indices, wgpu::BufferUsages::INDEX),
            parts: (skin.parts.iter())
                .map(|part| Part { material: part.material as usize, indices: part.first..part.first + part.count })
                .collect(),
            materials,
            pupils: skin.materials.iter().map(|material| material.pupils).collect(),
            bones: gpu.buffer("dragon bones", (MOST * skin.bones.len() * size_of::<Bone>()) as u64, wgpu::BufferUsages::STORAGE),
            looks: Vec::new(),
            last: HashMap::new(),
        })
    }

    /// Takes the dragons of this frame. Without `moving` they stood still since the last one.
    pub fn show(&mut self, gpu: &Gpu, dragons: &[Dragon], eye: DVec3, moving: bool) {
        let mut all = Vec::with_capacity(dragons.len() * self.bones_each);
        let mut seen = HashMap::new();
        self.looks.clear();
        for dragon in dragons.iter().filter(|dragon| dragon.bones.len() == self.bones_each).take(MOST) {
            let rows = |at: DVec3, bone: &Affine3A| {
                let away = (at - eye).as_vec3() + Vec3::from(bone.translation);
                let m = bone.matrix3;
                [0, 1, 2].map(|i| Vec4::new(m.x_axis[i], m.y_axis[i], m.z_axis[i], away[i]))
            };
            let old = self.last.get(&dragon.id).filter(|_| moving);
            let (old_at, old_bones) = old.map_or((dragon.at, &dragon.bones), |(at, bones)| (*at, bones));
            all.extend(dragon.bones.iter().zip(old_bones).map(|(now, old)| Bone { now: rows(dragon.at, now), before: rows(old_at, old) }));
            seen.insert(dragon.id, (dragon.at, dragon.bones.clone()));
            self.looks.push((dragon.young, dragon.female));
        }
        self.last = seen;
        if !all.is_empty() {
            gpu.write(&self.bones, &all);
        }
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
            let mut some = self.looks.iter().enumerate().filter(|(_, look)| look.1 == sex).peekable();
            if some.peek().is_none() {
                continue;
            }
            pass.set_vertex_buffer(0, self.corners[usize::from(sex)].slice(..));
            for part in &self.parts {
                pass.set_bind_group(1, &groups[part.material][usize::from(sex)], &[]);
                let [grown, young] = self.pupils[part.material];
                for (i, &(age, _)) in some.clone() {
                    pass.set_immediates(4, bytemuck::bytes_of(&[age, grown, young]));
                    // The number of the instance is that of the first bone.
                    let first = (i * self.bones_each) as u32;
                    pass.draw_indexed(part.indices.clone(), 0, first..first + 1);
                }
            }
        }
    }
}
