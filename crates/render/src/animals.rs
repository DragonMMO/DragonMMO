//! Animals: models with bones, one for all dragons and one for each creature. The card moves its corners
//! with their bones in every frame, and blends the shapes and pictures of a young one and an adult of either
//! sex by age. Each dragon has a shape and colours of its own instead, see the crate `looks`.
//!
//! All that look the same are one draw, however many there are. Each view only gets those that it sees, and
//! simpler shapes of the ones that are far away.

use std::collections::{HashMap, HashSet};
use std::io;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, DVec3, Vec3, Vec3A, Vec4};
use looks::Dress;
use looks::body::{Bearing, Figure, Point};
use looks::coat::Coat;
use rayon::prelude::*;
use world::skin::{Corner, Fields, Pictures, Shape, Skin};
use world::texture::Packed;

use crate::frame::{VIEWS, View};
use crate::gpu::{Gpu, Texture};
use crate::nature::upload;
use crate::shader::{Bound, Draw, group};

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
/// How far each simpler shape of a model looks off, in metres. That is about five times as far as `tools dragon` and
/// `tools creature` say that most of its surface is, because light shows more than an outline does.
pub const DRAGON_OFF: [f32; 4] = [0.008, 0.020, 0.045, 0.11];
/// Measured on a sheep. Those of a deer are a third of that off, but its thin legs and antlers show it as much as a fleece.
pub const HOOFED_OFF: [f32; 3] = [0.010, 0.025, 0.069];
pub const TROUT_OFF: [f32; 2] = [0.0012, 0.0075];
/// How many pixels a shape may be off, and for one that was already there, or it would go to and fro.
const PIXELS: [f32; 2] = [0.62, 0.68];
/// In a shadow map it may be so many times more, because only the outline counts there.
const IN_SHADOW: f32 = 5.0;
/// So many dragons can have a shape of their own at the same time: a few, and all of a full server once there are more. A shape
/// takes about a megabyte, and more room for them costs a hitch, so there is only one such step.
const SHAPES: [usize; 2] = [8, 128];
/// A body without a shape of its own.
const NONE: u32 = u32::MAX;

/// A dragon or any other animal to draw.
#[derive(Clone, Debug)]
pub struct Animal {
    /// Stays the same from frame to frame.
    pub id: u64,
    pub at: DVec3,
    /// 1 for the shape of a hatchling or a young one, and 0 for that of an adult.
    pub young: f32,
    pub female: bool,
    /// The shape and the colours of a dragon at its age. Without this it looks like the model.
    pub dress: Option<Arc<Dress>>,
    /// What fire did to its fleece: 0 for nothing, 1 for well done and 2 for burnt.
    pub toasted: f32,
    /// From the model at rest to metres around `at`, for each bone of the model.
    pub bones: Vec<Affine3A>,
}

/// Where claws tore the skin of a dragon, on its model at rest: four lines next to each other.
#[derive(Clone, Copy, Debug)]
pub struct Wound {
    /// The middle of the lines, which way they go, and out of the skin.
    pub at: Vec3,
    pub along: Vec3,
    pub out: Vec3,
    /// Half as long as they are, and how far they are from each other, in metres of the model.
    pub long: f32,
    pub gap: f32,
    /// 1 when they are new, and 0 when nothing is left of them.
    pub fresh: f32,
    /// Another number for each, from 0 to 1.
    pub luck: f32,
}

/// So many of them can be on one dragon. They have their place behind its bones.
const WOUNDS: usize = 6;

impl Animal {
    /// Where its joints are at rest, for `rig`.
    pub fn figure(&self) -> &Figure {
        static PLAIN: Figure = Figure { joints: Vec::new(), tips: [Vec3::ZERO; 4], below: [0.0; 10], bearing: Bearing::USUAL };
        self.dress.as_ref().map_or(&PLAIN, |dress| &dress.figure)
    }
}

/// Rows of the matrix from the model to metres around the animal. The last row says how black the skin there is.
type Bone = [Vec4; 4];

/// One animal as `dragon.wgsl` reads it.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Body {
    /// From the eye to it, and its first bone. Then the same in the last frame.
    away: Vec3,
    bones: u32,
    away_before: Vec3,
    bones_before: u32,
    young: f32,
    toasted: f32,
    /// 1 if some of its bones have soot.
    sooty: f32,
    /// The place of its first wound among the bones, and in the upper 8 bits how many it has.
    wounds: u32,
    /// Its first corner among the shapes, or [`NONE`].
    corners: u32,
    unused: [u32; 3],
}

// The shader steps through a list of these in whole 16 bytes. With any other size, only the first one is right.
const _: () = assert!(size_of::<Body>().is_multiple_of(16) && size_of::<Coat>().is_multiple_of(16));

/// What the last frame showed of one, for motion: where it was, the place of its bones, and its shape in each view.
struct Last {
    at: DVec3,
    bones: u32,
    levels: [u8; VIEWS],
}

/// The shapes of dragons on the graphics card. Each has a slot as long as anybody wears it.
struct Shapes {
    corners: usize,
    buffer: wgpu::Buffer,
    slots: Vec<Option<Arc<Dress>>>,
}

impl Shapes {
    fn new(gpu: &Gpu, corners: usize, slots: usize) -> Self {
        let size = (slots * corners * size_of::<Point>()) as u64;
        let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        Self { corners, buffer: gpu.buffer("shapes of dragons", size, usage), slots: vec![None; slots] }
    }

    /// Makes room for more. Those that are there already are copied by the card, because to send all of them again takes long.
    fn grow(&mut self, gpu: &Gpu, slots: usize) {
        let mut larger = Self::new(gpu, self.corners, slots);
        let mut encoder = gpu.encoder("shapes of dragons");
        encoder.copy_buffer_to_buffer(&self.buffer, 0, &larger.buffer, 0, self.buffer.size());
        gpu.queue().submit([encoder.finish()]);
        larger.slots.iter_mut().zip(self.slots.drain(..)).for_each(|(to, from)| *to = from);
        *self = larger;
    }

    /// The first corner of each dress, or [`NONE`] if there is no room for it.
    fn places(&mut self, gpu: &Gpu, wanted: &[Option<&Arc<Dress>>]) -> Vec<u32> {
        let fits = |dress: &&Arc<Dress>| dress.points.len() == self.corners;
        // The same dress has the same address, as long as somebody wears it. The nearest dragons come first.
        let mut places: HashMap<*const Dress, usize> = HashMap::with_capacity(wanted.len());
        let all = wanted.iter().copied().flatten().filter(fits);
        let mut all: Vec<&Arc<Dress>> = all.filter(|dress| places.insert(Arc::as_ptr(dress), usize::MAX).is_none()).collect();
        for dress in all.drain(SHAPES[1].min(all.len())..) {
            places.remove(&Arc::as_ptr(dress));
        }
        if all.len() > self.slots.len() {
            self.grow(gpu, SHAPES[1]);
        }
        for (i, slot) in self.slots.iter_mut().enumerate() {
            match slot.as_ref().and_then(|own| places.get_mut(&Arc::as_ptr(own))) {
                Some(place) => *place = i,
                None => *slot = None,
            }
        }
        for dress in all {
            let place = places.get_mut(&Arc::as_ptr(dress)).expect("it was just put there");
            if *place == usize::MAX {
                let free = self.slots.iter().position(Option::is_none).expect("there are as many slots as shapes");
                gpu.write_at(&self.buffer, (free * self.corners * size_of::<Point>()) as u64, &dress.points);
                self.slots[free] = Some(dress.clone());
                *place = free;
            }
        }
        let place = |dress: &Arc<Dress>| places.get(&Arc::as_ptr(dress)).map_or(NONE, |slot| (slot * self.corners) as u32);
        wanted.iter().map(|dress| dress.map_or(NONE, place)).collect()
    }
}

/// Animals that one draw shows: their sex, their shape, and their places in the list.
struct Same {
    female: bool,
    level: usize,
    places: Range<u32>,
}

pub struct Animals {
    /// Where each bone starts while the model is at rest.
    joints: Vec<Vec3A>,
    /// The farthest that anything is from a bone that it follows, in metres of the model.
    flesh: f32,
    off: &'static [f32],
    /// For males and for females.
    corners: [wgpu::Buffer; 2],
    young: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Indices of each material, for the full shape and for each simpler one.
    levels: Vec<Vec<Range<u32>>>,
    /// Colour, normal and surface of each material: for males, females and young ones.
    materials: Vec<[[Texture; 3]; 3]>,
    /// Where on a dragon something is, for each material.
    fields: Vec<[Texture; 3]>,
    /// See [`world::skin::Material::pupils`] and [`Fields::kind`].
    kinds: Vec<([f32; 2], u32)>,
    shapes: Shapes,
    coats: wgpu::Buffer,
    /// The colours of the model.
    usual: Option<Coat>,
    /// The bones of this frame and of the last one take turns in the two halves.
    bones: wgpu::Buffer,
    half: usize,
    /// Those of this frame, before they go to the card.
    filled: Vec<Bone>,
    bodies: wgpu::Buffer,
    /// The places of the bodies that each view shows.
    lists: wgpu::Buffer,
    views: [Vec<Same>; VIEWS],
    /// How many there were to draw in this frame, and how many had room.
    count: [usize; 2],
    last: HashMap<u64, Last>,
}

/// How black fire has made some of them, from 0 to 1, for each bone, and what claws have torn.
type Skins<'a> = (&'a HashMap<u64, &'a [f32]>, &'a HashMap<u64, Vec<Wound>>);

/// All that a model needs from the disk. Another thread can read it.
pub struct Files {
    skin: Skin,
    pictures: HashMap<String, Packed>,
}

impl Files {
    /// Reads a model, and its pictures from a folder.
    pub fn read(path: &Path, textures: &Path) -> io::Result<Self> {
        let wrong = |path: &Path, error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", path.display()));
        let skin = Skin::load(path).map_err(|error| wrong(path, error))?;
        let mut names = HashSet::new();
        for (i, material) in skin.materials.iter().enumerate() {
            let own = skin.varied.as_ref().and_then(|varied| varied.coats.get(i));
            // The colours of one that varies come from its traits, and a female has the skin of a male.
            let (all, colors) = match own {
                Some(own) => (vec![&material.male, &material.young], own.detail.iter().chain(own.places.iter().flatten()).collect()),
                None => {
                    let all = [&material.male, &material.female, &material.young];
                    (all.to_vec(), all.map(|of| &of.color).to_vec())
                }
            };
            names.extend(colors.into_iter().chain(all.into_iter().flat_map(|of| of.normal.iter().chain(&of.surface))).cloned());
        }
        let read = |name: &String| {
            let path = textures.join(name).with_extension("tex");
            Ok((name.clone(), Packed::load(&path).map_err(|error| wrong(&path, error))?))
        };
        let pictures = names.par_iter().map(read).collect::<io::Result<_>>()?;
        Ok(Self { skin, pictures })
    }
}

impl Animals {
    /// `off` belongs to its simpler shapes. One that varies has the `usual` colours without a [`Dress`].
    pub fn new(gpu: &Gpu, Files { skin, pictures }: Files, off: &'static [f32], usual: Option<Coat>) -> Self {
        let plain = |color: [u8; 4]| {
            let texture = gpu.texture("plain", [1, 1], wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::COPY_DST);
            gpu.upload(&texture.texture, 0, 0, [1, 1], &color);
            texture
        };
        // Forms that share a picture also share it on the card.
        let pictures: HashMap<String, Texture> = pictures.iter().map(|(name, packed)| (name.clone(), upload(gpu, name, packed))).collect();
        let picture = |name: &String| pictures[name].clone();
        let or = |name: &Option<String>, color: [u8; 4]| name.as_ref().map_or_else(|| plain(color), picture);
        let coats = skin.varied.as_ref().map_or(&[][..], |varied| &varied.coats);
        let materials = (skin.materials.iter().enumerate())
            .map(|(i, material)| {
                let rough = (material.roughness * 255.0).round() as u8;
                let load =
                    |of: &Pictures| [picture(&of.color), or(&of.normal, [128, 128, 255, 255]), or(&of.surface, [255, rough, 0, 255])];
                if let Some(Fields { detail: [grown, small], .. }) = coats.get(i) {
                    // Their colours come from their traits, and a female has the skin of a male.
                    let bare = |of: &Pictures, detail: &String| load(&Pictures { color: detail.clone(), ..of.clone() });
                    let blank = [plain([0; 4]), plain([0; 4]), plain([0; 4])];
                    return [bare(&material.male, grown), blank, bare(&material.young, small)];
                }
                [load(&material.male), load(&material.female), load(&material.young)]
            })
            .collect();
        let fields = (0..skin.materials.len())
            .map(|i| {
                let [a, b, c] = coats.get(i).map(|own| own.places.clone()).unwrap_or_default();
                [or(&a, [0; 4]), or(&b, [128, 128, 128, 0]), or(&c, [255, 128, 128, 0])]
            })
            .collect();
        let kind = |i: usize| coats.get(i).map_or(0, |own| own.kind);
        let females: Vec<Corner> = (skin.corners.iter().zip(&skin.female))
            .map(|(corner, female)| Corner { position: female.position, normal: female.normal, ..*corner })
            .collect();
        let joints: Vec<Vec3A> = skin.bones.iter().map(|bone| bone.at.into()).collect();
        let from_bone = |corner: &Corner| joints[usize::from(corner.bones[0])].distance(Vec3::from(corner.position).into());
        Self {
            flesh: skin.corners.iter().map(from_bone).fold(0.0, f32::max),
            off,
            corners: [
                gpu.filled("animals", &skin.corners, wgpu::BufferUsages::VERTEX),
                gpu.filled("females", &females, wgpu::BufferUsages::VERTEX),
            ],
            young: gpu.filled("young ones", &skin.young, wgpu::BufferUsages::VERTEX),
            indices: gpu.filled("animals", &skin.indices, wgpu::BufferUsages::INDEX),
            levels: (skin.parts.chunks(skin.materials.len().max(1)))
                .map(|parts| {
                    let of = |material: usize| parts.iter().find(|part| part.material as usize == material);
                    (0..skin.materials.len()).map(|i| of(i).map_or(0..0, |part| part.first..part.first + part.count)).collect()
                })
                .collect(),
            materials,
            fields,
            kinds: skin.materials.iter().enumerate().map(|(i, material)| (material.pupils, kind(i))).collect(),
            shapes: Shapes::new(gpu, skin.corners.len(), if usual.is_some() { SHAPES[0] } else { 0 }),
            coats: gpu.buffer(
                "colours of dragons",
                // The card wants room for one, even if all look the same, as animals do.
                (if usual.is_some() { MOST } else { 1 } * size_of::<Coat>()) as u64,
                wgpu::BufferUsages::STORAGE,
            ),
            usual,
            bones: gpu.buffer("bones", (2 * MOST * (joints.len() + WOUNDS) * size_of::<Bone>()) as u64, wgpu::BufferUsages::STORAGE),
            half: 0,
            filled: Vec::new(),
            bodies: gpu.buffer("animals", (MOST * size_of::<Body>()) as u64, wgpu::BufferUsages::STORAGE),
            lists: gpu.buffer("animals in view", (VIEWS * MOST * 4) as u64, wgpu::BufferUsages::STORAGE),
            views: Default::default(),
            count: [0; 2],
            last: HashMap::new(),
            joints,
        }
    }

    /// Takes the ones of this frame, and chooses those that each view shows. Without `moving` they stood still
    /// since the last one.
    pub fn show(&mut self, gpu: &Gpu, animals: &[Animal], (soot, all_wounds): Skins, eye: DVec3, moving: bool, views: &[View]) {
        let each = self.joints.len();
        self.count[0] = animals.len();
        // The nearest ones first, because they hide what is behind them.
        let mut animals: Vec<(f64, &Animal)> =
            animals.iter().filter(|animal| animal.bones.len() == each).map(|animal| (animal.at.distance_squared(eye), animal)).collect();
        animals.sort_by(|a, b| a.0.total_cmp(&b.0));
        animals.truncate(MOST);
        self.count[1] = animals.len();
        self.half = 1 - self.half;
        // Each one has room for all of its bones and wounds, so every thread can fill some of them.
        let room = each + WOUNDS;
        let first = self.half * MOST * room;
        self.filled.resize(animals.len() * room, Bone::default());
        let of_bone = |((bone, joint), soot): ((&Affine3A, &Vec3A), f32)| {
            let (m, at) = (bone.matrix3, bone.translation);
            let [x, y, z] = [0, 1, 2].map(|i| Vec4::new(m.x_axis[i], m.y_axis[i], m.z_axis[i], at[i]));
            ([x, y, z, Vec4::new(soot, 0.0, 0.0, 0.0)], bone.transform_point3a(*joint))
        };
        let of_wound = |wound: &Wound| {
            let Wound { at, along, out, long, gap, fresh, luck } = *wound;
            [at.extend(long), along.extend(gap), out.extend(fresh), Vec4::new(luck, 0.0, 0.0, 0.0)]
        };
        let sooty = |animal: &Animal| {
            let soot = soot.get(&animal.id).filter(|soot| soot.len() == each);
            soot.filter(|soot| soot.iter().any(|much| *much > 0.004)).copied()
        };
        let fill = |(bones, (_, animal)): (&mut [Bone], &(f64, &Animal))| {
            let (own, torn) = bones.split_at_mut(each);
            let soot = sooty(animal);
            let much = (0..each).map(|i| soot.map_or(0.0, |soot| soot[i]));
            let (mut low, mut high) = (Vec3A::MAX, Vec3A::MIN);
            for (to, (bone, joint)) in own.iter_mut().zip(animal.bones.iter().zip(&self.joints).zip(much).map(of_bone)) {
                *to = bone;
                (low, high) = (low.min(joint), high.max(joint));
            }
            let wounds = all_wounds.get(&animal.id).map_or(&[][..], |torn| &torn[..torn.len().min(WOUNDS)]);
            torn.iter_mut().zip(wounds).for_each(|(to, wound)| *to = of_wound(wound));
            (low, high, soot.is_some(), wounds.len() as u32)
        };
        let filled = self.filled.par_chunks_mut(room).zip(&animals).with_min_len(8).map(fill);
        let filled: Vec<(Vec3A, Vec3A, bool, u32)> = filled.collect();
        let mut bodies = Vec::with_capacity(animals.len());
        let mut seen = HashMap::with_capacity(animals.len());
        let mut wanted: [Vec<(bool, u8, u32)>; VIEWS] = Default::default();
        let dresses: Vec<_> = animals.iter().map(|(_, animal)| animal.dress.as_ref()).collect();
        let corners = self.shapes.places(gpu, &dresses);
        if let Some(usual) = self.usual {
            let coats: Vec<Coat> = dresses.iter().map(|dress| dress.map_or(usual, |dress| dress.coat)).collect();
            gpu.write(&self.coats, &coats);
        }
        for (place, ((_, animal), (low, high, sooty, wounds))) in animals.into_iter().zip(filled).enumerate() {
            let own = (first + place * room) as u32;
            let away = (animal.at - eye).as_vec3();
            let size = animal.bones.first().map_or(1.0, |bone| bone.matrix3.y_axis.length());
            let middle = away + Vec3::from((low + high) / 2.0);
            // Horns and wings can be longer than those of the model.
            let radius = (high - low).length() / 2.0 + self.flesh * size * if animal.dress.is_some() { 1.5 } else { 1.1 };
            let old = self.last.get(&animal.id);
            let mut levels = [0; VIEWS];
            for (i, view) in views.iter().enumerate().take(VIEWS) {
                // Pixels of a metre. The light has no distance.
                let metre = view.pixels / if i == 0 { (middle.length() - radius).max(0.5) } else { 1.0 };
                let inside = view.sides.iter().all(|side| side.dot(middle.extend(1.0)) > -radius);
                if !inside || 2.0 * radius * metre < view.smallest {
                    continue;
                }
                let before = old.map_or(0, |old| old.levels[i]);
                let most = if i == 0 { 1.0 } else { IN_SHADOW };
                let fits = |(level, off): &(u8, &f32)| **off * size * metre < most * PIXELS[usize::from(*level <= before)];
                let level = (1..).zip(self.off).take(self.levels.len() - 1).take_while(fits).last().map_or(0, |(level, _)| level);
                levels[i] = level;
                wanted[i].push((animal.female && self.usual.is_none(), level, place as u32));
            }
            let still = Last { at: animal.at, bones: own, levels };
            let before = old.filter(|_| moving).unwrap_or(&still);
            bodies.push(Body {
                away,
                bones: own,
                away_before: (before.at - eye).as_vec3(),
                bones_before: before.bones,
                young: animal.young,
                toasted: animal.toasted,
                sooty: f32::from(sooty),
                wounds: (own + each as u32) | (wounds << 24),
                corners: corners[place],
                unused: [0; 3],
            });
            seen.insert(animal.id, still);
        }
        self.last = seen;
        let mut list: Vec<u32> = Vec::new();
        for (view, mut wanted) in self.views.iter_mut().zip(wanted) {
            // This keeps the order of those that look the same.
            wanted.sort_by_key(|&(female, level, _)| (female, level));
            view.clear();
            for same in wanted.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
                let start = list.len() as u32;
                list.extend(same.iter().map(|one| one.2));
                view.push(Same { female: same[0].0, level: same[0].1.into(), places: start..list.len() as u32 });
            }
        }
        gpu.write_at(&self.bones, (first * size_of::<Bone>()) as u64, &self.filled);
        gpu.write(&self.bodies, &bodies);
        gpu.write(&self.lists, &list);
    }

    /// How many there were to draw, and how many had room.
    pub fn room(&self) -> [usize; 2] {
        self.count
    }

    /// For each material the one of males and the one of females.
    pub fn groups(&self, gpu: &Gpu, program: &Draw) -> Vec<[wgpu::BindGroup; 2]> {
        let of = |[a, b, c]: &[Texture; 3], [d, e, f]: &[Texture; 3], [h, i, j]: &[Texture; 3]| {
            let all: [&dyn Bound; 14] =
                [&self.bones, &self.bodies, &self.lists, a, b, c, d, e, f, h, i, j, &self.shapes.buffer, &self.coats];
            group(gpu, &program.layout, &all)
        };
        let both =
            |([male, female, young], fields): (&[[Texture; 3]; 3], &[Texture; 3])| [of(male, young, fields), of(female, young, fields)];
        self.materials.iter().zip(&self.fields).map(both).collect()
    }

    /// Draws what one view shows: 0 for the camera, and then the shadows. The pipeline, group 0 and the number of
    /// the shadow are set by whoever calls this.
    pub fn draw(&self, pass: &mut wgpu::RenderPass, groups: &[[wgpu::BindGroup; 2]], view: usize) {
        if self.views[view].is_empty() {
            return;
        }
        pass.set_vertex_buffer(1, self.young.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for some in self.views[view].chunk_by(|a, b| a.female == b.female) {
            let sex = usize::from(some[0].female);
            pass.set_vertex_buffer(0, self.corners[sex].slice(..));
            for (material, groups) in groups.iter().enumerate() {
                pass.set_bind_group(1, &groups[sex], &[]);
                let (pupils, kind) = self.kinds[material];
                pass.set_immediates(4, bytemuck::bytes_of(&pupils));
                pass.set_immediates(12, bytemuck::bytes_of(&kind));
                for same in some {
                    pass.draw_indexed(self.levels[same.level][material].clone(), 0, same.places.clone());
                }
            }
        }
    }
}
