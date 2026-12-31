//! What the ground looks like, and which patches of the land to draw how finely.

use std::io;
use std::path::Path;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec2, Vec3, Vec4, Vec4Swizzles};
use rayon::prelude::*;
use world::island::{HALF, Island};
use world::tile::{RANGES, TILE};
use world::tiles::TILES;

use crate::gpu::{Gpu, Texture};
use crate::mosaic::Mosaic;
use crate::smaller::{mean_bytes, smaller};

/// Squares in a row of a patch.
const GRID: u32 = 64;
/// How often a patch of the coarsest kind can be cut into four.
const LEVELS: usize = 5;
/// Metres of the finest patch, and how many there are in a row of the world. Those of the coarsest kind.
const LEAF: usize = TILE / RANGES;
const LEAVES: usize = TILES * RANGES;
const ROOTS: usize = LEAVES >> (LEVELS - 1);
/// Side of the map of turf on the rock blocks.
const PATCH: usize = 512;
/// Side of the texture with noise.
const NOISE: usize = 256;

pub struct Land {
    pub mosaic: Mosaic,
    pub patch: Texture,
    /// Its corner as x and z, and its side.
    pub patch_area: [f32; 4],
    pub colors: Texture,
    pub shapes: Texture,
    /// Four different smooth noises, for colours and shapes over the land.
    pub noise: Texture,
    pub indices: wgpu::Buffer,
    pub index_count: u32,
    /// Lowest and highest point of each patch, finest level first.
    ranges: Vec<Vec<[f32; 2]>>,
}

/// One patch to draw.
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
pub struct Square {
    corner: [f32; 2],
    step: f32,
    fade: [f32; 2],
}

impl Square {
    /// `reach` is the distance where it has turned into the next coarser one. It takes over from finer
    /// ones when its near side is half as far away, and by then its far side must not have begun yet.
    pub fn new(corner: Vec2, side: f32, reach: f32) -> Self {
        let begin = (reach * 0.5 + side * 1.48).clamp(reach * 0.7, reach * 0.9);
        Self { corner: corner.to_array(), step: side / GRID as f32, fade: [begin, reach * 0.97] }
    }

    /// Whether it shares ground with a square, given as x and z of its corner and its side.
    pub fn touches(&self, [x, z, size, _]: [f32; 4]) -> bool {
        let side = self.step * GRID as f32;
        let apart = |a: f32, b: f32| a > b + size || a + side < b;
        !apart(self.corner[0], x) && !apart(self.corner[1], z)
    }
}

pub const SQUARE: wgpu::VertexBufferLayout = wgpu::VertexBufferLayout {
    array_stride: size_of::<Square>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32, 2 => Float32x2],
};

fn put<T: Pod>(gpu: &Gpu, to: &Texture, layer: u32, levels: &[(usize, Vec<T>)]) {
    for (mip, (side, values)) in levels.iter().enumerate() {
        gpu.upload(&to.texture, mip as u32, layer, [*side as u32; 2], bytemuck::cast_slice(values));
    }
}

fn square_texture(gpu: &Gpu, label: &str, side: usize, layers: u32, mips: usize, format: wgpu::TextureFormat) -> Texture {
    gpu.texture_with(
        label,
        [side as u32, side as u32, layers],
        mips as u32,
        wgpu::TextureDimension::D2,
        format,
        wgpu::TextureUsages::COPY_DST,
    )
}

/// Views of textures with several layers have to say so, also if there is only one layer.
fn as_layers(texture: &mut Texture) {
    texture.view = texture
        .texture
        .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
}

impl Land {
    pub fn load(gpu: &Gpu, assets: &Path, island: &Island) -> io::Result<Self> {
        let (patch_area, tops) = tops(island);
        let patch = square_texture(gpu, "patch", PATCH, 1, 1, wgpu::TextureFormat::R32Float);
        put(gpu, &patch, 0, &[(PATCH, tops)]);

        let names =
            ["grass", "moss", "mud", "pebbles", "rock", "soil", "trail", "cliff", "scree", "meadow", "wall", "stone", "sand", "foam"];
        let colors = pictures(gpu, assets, &names, "color", wgpu::TextureFormat::Rgba8UnormSrgb)?;
        let shapes = pictures(gpu, assets, &names, "shape", wgpu::TextureFormat::Rgba8Unorm)?;

        let noise = square_texture(gpu, "noise", NOISE, 1, 9, wgpu::TextureFormat::Rgba8Unorm);
        put(gpu, &noise, 0, &smaller(noises(), NOISE, 9, mean_bytes));

        let row = GRID as u16 + 1;
        let indices: Vec<u16> = (0..GRID as u16 * GRID as u16)
            .flat_map(|i| {
                let i = i / GRID as u16 * row + i % GRID as u16;
                // From above, against the clock. The cut is the same as in the simulation.
                [i, i + row, i + 1, i + 1, i + row, i + row + 1]
            })
            .collect();
        Ok(Self {
            mosaic: Mosaic::new(gpu),
            patch,
            patch_area,
            colors,
            shapes,
            noise,
            indices: gpu.filled("patch", &indices, wgpu::BufferUsages::INDEX),
            index_count: indices.len() as u32,
            ranges: ranges(island),
        })
    }

    /// Chooses patches for one view. `sides` face inwards, relative to the eye. `reach` is how far
    /// the finest patches go. `focus` is where detail is chosen from, relative to the eye.
    pub fn select(&self, eye: DVec3, focus: Vec3, reach: f32, sides: &[Vec4], coarser: usize, to: &mut Vec<Square>) {
        let eye = eye.as_vec3();
        for z in 0..ROOTS {
            for x in 0..ROOTS {
                self.descend(LEVELS - 1, x, z, eye, focus, reach, sides, coarser, to);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn descend(
        &self,
        level: usize,
        x: usize,
        z: usize,
        eye: Vec3,
        focus: Vec3,
        reach: f32,
        sides: &[Vec4],
        coarser: usize,
        to: &mut Vec<Square>,
    ) {
        let [bottom, top] = self.ranges[level][z * (LEAVES >> level) + x];
        if bottom > top {
            return;
        }
        let side = (LEAF << level) as f32;
        let low = Vec3::new(x as f32 * side - HALF, bottom, z as f32 * side - HALF) - eye;
        let high = low + Vec3::new(side, top - bottom, side);
        let (middle, size) = ((low + high) / 2.0, (high - low) / 2.0);
        let outside = |s: &Vec4| s.xyz().dot(middle) + s.w < -s.xyz().abs().dot(size);
        if sides.iter().any(outside) {
            return;
        }
        let near = focus.clamp(low, high).distance(focus);
        if level > coarser && near < reach * (1u32 << (level - 1)) as f32 {
            for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                self.descend(level - 1, x * 2 + i, z * 2 + j, eye, focus, reach, sides, coarser, to);
            }
            return;
        }
        let end = if level == LEVELS - 1 { 1e9 } else { reach * (1u32 << level) as f32 };
        to.push(Square::new(Vec2::new(x as f32 * side - HALF, z as f32 * side - HALF), side, end));
    }

    /// Whether the sea can't be seen in a square, because land stands above it.
    pub fn is_dry(&self, corner: Vec2, side: f32) -> bool {
        if side > LEAF as f32 || corner.abs().max_element() >= HALF {
            return false;
        }
        let at = |v: f32| ((v + HALF) / LEAF as f32).max(0.0) as usize;
        let [low, high] = self.ranges[0][at(corner.y) * LEAVES + at(corner.x)];
        low <= high && low > 2.0
    }
}

/// Where there is no land, the lowest point is above the highest one.
const NOTHING: [f32; 2] = [f32::MAX, f32::MIN];

fn ranges(island: &Island) -> Vec<Vec<[f32; 2]>> {
    let mut finest = vec![NOTHING; LEAVES * LEAVES];
    for tile in island.tiles.known().iter().filter(|tile| tile.at.scale == 0) {
        let [x, z] = [tile.at.column, tile.at.row].map(|i| (i32::from(i) + TILES as i32 / 2) as usize * RANGES);
        for (i, range) in tile.ranges.iter().enumerate() {
            finest[(z + i / RANGES) * LEAVES + x + i % RANGES] = *range;
        }
    }
    let mut all: Vec<Vec<[f32; 2]>> = vec![finest];
    for level in 1..LEVELS {
        let (side, below) = (LEAVES >> level, &all[level - 1]);
        let next = (0..side * side).map(|i| {
            let (x, z) = (i % side * 2, i / side * 2);
            let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| below[(z + j) * side * 2 + x + i]);
            four.iter().fold(NOTHING, |[low, high], of| [low.min(of[0]), high.max(of[1])])
        });
        all.push(next.collect());
    }
    all
}

/// Noise that repeats. One side has 4 waves in the first and second channel, 8 in the third, and 16
/// in the last, and finer ones on top. Each channel fills the range from 0 to 1.
fn noises() -> Vec<[u8; 4]> {
    use world::noise::{hash, unit};
    let one = |x: f32, y: f32, count: i32, seed: u32| {
        let (fx, fy) = (x.floor(), y.floor());
        let value = |i: i32, j: i32| unit(hash((fx as i32 + i).rem_euclid(count), (fy as i32 + j).rem_euclid(count), seed));
        let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let (u, v) = (fade(x - fx), fade(y - fy));
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        mix(mix(value(0, 0), value(1, 0), u), mix(value(0, 1), value(1, 1), u), v)
    };
    let mut all = vec![[0u8; 4]; NOISE * NOISE];
    for (channel, (first, octaves)) in [(4, 5), (4, 5), (8, 4), (16, 3)].into_iter().enumerate() {
        let values: Vec<f32> = (0..NOISE * NOISE)
            .into_par_iter()
            .map(|i| {
                let (x, y) = ((i % NOISE) as f32 / NOISE as f32, (i / NOISE) as f32 / NOISE as f32);
                let layer = |k: i32| {
                    let count = first << k;
                    one(x * count as f32, y * count as f32, count, (channel as u32 * 31 + k as u32) + 900) * 0.55f32.powi(k)
                };
                (0..octaves).map(layer).sum()
            })
            .collect();
        let (low, high) = values.iter().fold((f32::MAX, f32::MIN), |(low, high), &v| (low.min(v), high.max(v)));
        for (to, v) in all.iter_mut().zip(values) {
            to[channel] = ((v - low) / (high - low) * 255.0) as u8;
        }
    }
    all
}

/// Heights of the turf on the rock blocks: -100 beside them, and -1000 on their walls.
fn tops(island: &Island) -> ([f32; 4], Vec<f32>) {
    let (mut low, mut high) = (DVec3::MAX, DVec3::MIN);
    for crag in &island.info.crags {
        let [a, b] = crag.bounds();
        (low, high) = (low.min(a), high.max(b));
    }
    if island.info.crags.is_empty() {
        return ([1e9, 1e9, 1.0, 0.0], vec![-100.0; PATCH * PATCH]);
    }
    let side = (high - low).x.max((high - low).z);
    let top = |x: f64, z: f64| {
        let from = DVec3::new(x, high.y, z);
        island.info.crags.iter().filter_map(|crag| crag.floor(from)).reduce(f64::max)
    };
    let tops = (0..PATCH * PATCH).into_par_iter().map(|i| {
        let at = |i: usize| (i as f64 + 0.5) / PATCH as f64 * side;
        let (x, z) = (low.x + at(i % PATCH), low.z + at(i / PATCH));
        let Some(y) = top(x, z).filter(|&y| y > f64::from(island.bare_height(x, z)) - 0.1) else { return -100.0 };
        let near = [(0.18, 0.0), (-0.18, 0.0), (0.0, 0.18), (0.0, -0.18)];
        let steep = near.iter().any(|(i, j)| top(x + i, z + j).is_none_or(|other| (other - y).abs() > 0.17));
        if steep { -1000.0 } else { y as f32 }
    });
    ([low.x as f32, low.z as f32, side as f32, 0.0], tops.collect())
}

/// Loads pictures of the same size as layers of one texture.
fn pictures(gpu: &Gpu, assets: &Path, names: &[&str], what: &str, format: wgpu::TextureFormat) -> io::Result<Texture> {
    let loaded: Vec<(usize, Vec<[u8; 4]>)> = (names.par_iter())
        .map(|name| {
            let path = assets.join("textures").join(format!("ground_{name}_{what}.png"));
            let wrong = |why: String| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {why}", path.display()));
            let file = std::fs::File::open(&path).map_err(|error| wrong(error.to_string()))?;
            let mut reader = png::Decoder::new(io::BufReader::new(file)).read_info().map_err(|error| wrong(error.to_string()))?;
            let mut bytes = vec![0; reader.output_buffer_size().ok_or_else(|| wrong("too large".into()))?];
            let info = reader.next_frame(&mut bytes).map_err(|error| wrong(error.to_string()))?;
            if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight || info.width != info.height {
                return Err(wrong("it has to be square with four channels of 8 bits".into()));
            }
            Ok((info.width as usize, bytemuck::pod_collect_to_vec(&bytes)))
        })
        .collect::<io::Result<_>>()?;
    let side = loaded[0].0;
    let mips = side.ilog2() as usize + 1;
    let mut texture = square_texture(gpu, what, side, names.len() as u32, mips, format);
    let mean: fn([[u8; 4]; 4]) -> [u8; 4] = if format == wgpu::TextureFormat::Rgba8UnormSrgb { mean_light } else { mean_shape };
    let levels: Vec<_> = loaded.into_par_iter().map(|(_, raw)| smaller(raw, side, mips, mean)).collect();
    for (layer, levels) in levels.iter().enumerate() {
        put(gpu, &texture, layer as u32, levels);
    }
    as_layers(&mut texture);
    Ok(texture)
}

/// How much of the bumps in the ground textures the land shows, as in `ground.wgsl`.
const BUMPS: f32 = 0.85;

/// The mean of colours in sRGB, taken of their light. Close to a square root is good enough here.
fn mean_light(of: [[u8; 4]; 4]) -> [u8; 4] {
    std::array::from_fn(|i| {
        if i == 3 {
            return (of.iter().map(|c| u32::from(c[3])).sum::<u32>() / 4) as u8;
        }
        let sum: f32 = of.iter().map(|c| (f32::from(c[i]) / 255.0).powf(2.2)).sum();
        ((sum / 4.0).powf(1.0 / 2.2) * 255.0).round() as u8
    })
}

/// The mean of shapes: turn of the normal, roughness and occlusion. Bumps too small for the smaller
/// picture make it rougher instead, or ground would shine like a polished floor from afar.
fn mean_shape(of: [[u8; 4]; 4]) -> [u8; 4] {
    let mut mean = mean_bytes(of);
    let part = |byte: u8| f32::from(byte) / 255.0;
    // How far the four normals lie apart.
    let turns = of.map(|v| Vec2::new(part(v[0]), part(v[1])) * 2.0 - 1.0);
    let middle = turns.iter().sum::<Vec2>() / 4.0;
    let spread = turns.iter().map(|turn| turn.distance_squared(middle)).sum::<f32>() / 4.0;
    // Highlights are as wide as the square of the roughness, and widths add up as squares.
    let wide = of.iter().map(|v| part(v[2]).powi(4)).sum::<f32>() / 4.0;
    mean[2] = ((wide + spread * BUMPS * BUMPS).min(1.0).powf(0.25) * 255.0).round() as u8;
    mean
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_bumps_make_ground_rougher() {
        let flat = [128, 128, 150, 200];
        assert_eq!(mean_shape([flat; 4]), flat);
        let bumpy = mean_shape([[40, 128, 150, 200], [216, 128, 150, 200], [128, 40, 150, 200], [128, 216, 150, 200]]);
        assert_eq!([bumpy[0], bumpy[1], bumpy[3]], [128, 128, 200]);
        assert!(bumpy[2] > 200, "{bumpy:?}");
    }
}
