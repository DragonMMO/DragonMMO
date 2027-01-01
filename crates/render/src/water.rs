//! The spectrum of the waves, and the surfaces of sea, lake and rivers.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec2, Vec3, Vec4, Vec4Swizzles};
use world::island::Island;
use world::noise::{hash, unit};

use crate::land::{Land, Square};
use crate::streams::{self, Puff};

/// Waves in a row, as in `waves.wgsl`.
pub const WAVES: u32 = 128;
pub const CASCADES: u32 = 3;
const METRES: [f32; 3] = [211.0, 37.0, 6.7];
const GRAVITY: f32 = 9.81;

#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
pub struct Ripple {
    pub position: [f32; 3],
    pub flow: [f32; 2],
    /// Metres that the stream falls per metre around here, and where it is in the stream: metres from its middle, and from
    /// its spring.
    pub run: [f32; 3],
    /// How much of it is water of the lake, which is clear and still.
    pub lake: f32,
    /// Where it is across falling water, from -1 to 1, seconds on the way, metres fallen, and how
    /// much of it falls.
    pub sheet: [f32; 4],
}

pub const RIPPLE: wgpu::VertexBufferLayout = wgpu::VertexBufferLayout {
    array_stride: size_of::<Ripple>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4],
};

/// Height and phase of each wave at the start: its own, and the one that comes the other way. The
/// sizes follow measurements in the North Sea (JONSWAP), for a wind that has blown over 60 km.
pub fn spectrum(wind: Vec2) -> Vec<[f32; 4]> {
    let speed = wind.length().max(1.0);
    let way = wind.normalize_or(Vec2::X);
    let fetch = 60_000.0;
    let alpha = 0.076 * (speed * speed / (fetch * GRAVITY)).powf(0.22);
    let peak = 22.0 * (GRAVITY * GRAVITY / (speed * fetch)).cbrt();
    // Each square has the waves that the others can't show.
    let limits = [1e-4f32, 0.42, 2.4, 45.0];
    let n = WAVES as i32;
    let mut all = Vec::with_capacity((n * n) as usize * METRES.len());
    for (cascade, metres) in METRES.iter().enumerate() {
        let one = std::f32::consts::TAU / metres;
        let start = |x: i32, z: i32| {
            let k = Vec2::new((x - n / 2) as f32, (z - n / 2) as f32) * one;
            let long = k.length();
            if long < limits[cascade] || long >= limits[cascade + 1] {
                return Vec2::ZERO;
            }
            let turn = (GRAVITY * long).sqrt();
            let wide = if turn <= peak { 0.07 } else { 0.09 };
            let sharp = 3.3f32.powf((-(turn / peak - 1.0).powi(2) / (2.0 * wide * wide)).exp());
            let power = alpha * GRAVITY * GRAVITY / turn.powi(5) * (-1.25 * (peak / turn).powi(4)).exp() * sharp;
            // Most waves run with the wind, and some across.
            let c = k.dot(way) / long;
            let along = if c > 0.0 { 0.60 * c * c + 0.02 } else { 0.02 };
            let share = power * GRAVITY / (2.0 * turn) / long * along;
            let luck = |i: u32| unit(hash(x + n * cascade as i32, z, i)).max(1e-6);
            let (s, c) = (luck(1) * std::f32::consts::TAU).sin_cos();
            Vec2::new(c, s) * (-2.0 * luck(2).ln()).sqrt() * (share / 4.0).sqrt() * one
        };
        for z in 0..n {
            for x in 0..n {
                let own = start(x, z);
                let other = if x == 0 || z == 0 { Vec2::ZERO } else { start(n - x, n - z) };
                all.push([own.x, own.y, other.x, -other.y]);
            }
        }
    }
    all
}

/// Patches of the sea out to the horizon.
pub fn sea(land: &Land, eye: DVec3, focus: Vec3, reach: f32, sides: &[Vec4], to: &mut Vec<Square>) {
    const ROOT: f32 = 262_144.0;
    let eye = eye.as_vec3();
    descend(land, Vec2::splat(-ROOT / 2.0), ROOT, eye, focus, reach, sides, to);
}

#[allow(clippy::too_many_arguments)]
fn descend(land: &Land, corner: Vec2, side: f32, eye: Vec3, focus: Vec3, reach: f32, sides: &[Vec4], to: &mut Vec<Square>) {
    if land.is_dry(corner, side) {
        return;
    }
    let far = side * 1.5 + (corner + side / 2.0 - Vec2::new(eye.x, eye.z)).length();
    let drop = (far - 7000.0).max(0.0).powi(2) / (2.0 * 6_360_000.0);
    let low = Vec3::new(corner.x, -4.0 - drop, corner.y) - eye;
    let high = Vec3::new(corner.x + side, 4.0, corner.y + side) - eye;
    let (middle, size) = ((low + high) / 2.0, (high - low) / 2.0);
    if sides.iter().any(|s| s.xyz().dot(middle) + s.w < -s.xyz().abs().dot(size)) {
        return;
    }
    let near = focus.clamp(low.with_y(-eye.y), high.with_y(-eye.y)).distance(focus);
    // The range of a patch is as many times its side as that of the finest one.
    if side > 64.0 && near < reach * side / 128.0 {
        for (i, j) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            descend(land, corner + Vec2::new(i, j) * side / 2.0, side / 2.0, eye, focus, reach, sides, to);
        }
        return;
    }
    to.push(Square::new(corner, side, reach * side / 64.0));
}

/// Lake and rivers as one mesh, and the spray of waterfalls.
pub fn fresh(island: &Island) -> (Vec<Ripple>, Vec<u32>, Vec<Puff>) {
    let (mut points, mut indices, mut spray) = (Vec::new(), Vec::new(), Vec::new());
    lake(island, &mut points, &mut indices);
    for river in &island.info.rivers {
        streams::add(island, &river.line, &mut points, &mut indices, &mut spray);
    }
    (points, indices, spray)
}

fn lake(island: &Island, points: &mut Vec<Ripple>, indices: &mut Vec<u32>) {
    // Counted in samples of the map, which are 2 m apart.
    const STEP: i32 = 2;
    const MARGIN: i32 = STEP * 5;
    let lake = &island.info.lake;
    let index = |metres: f32| (metres / 2.0).floor() as i32;
    let range = |axis: usize| {
        let (low, high) = (lake.middle[axis] - lake.size[axis], lake.middle[axis] + lake.size[axis]);
        (index(low - 20.0).div_euclid(STEP) * STEP..index(high + 20.0)).step_by(STEP as usize)
    };
    let level = |x: i32, z: i32| island.level(f64::from(x * 2), f64::from(z * 2));
    let is_lake = |x: i32, z: i32| (level(x, z) - lake.level).abs() < 0.02;
    for z in range(1) {
        for x in range(0) {
            // Some more squares all around, so the shore cuts the water and not its last square.
            let mut around = (z - MARGIN..=z + STEP + MARGIN)
                .step_by(STEP as usize)
                .flat_map(|z| (x - MARGIN..=x + STEP + MARGIN).step_by(STEP as usize).map(move |x| (x, z)));
            if !around.any(|(x, z)| is_lake(x, z)) {
                continue;
            }
            // But not where the land falls away behind the shore: water would hang in the air there.
            let holds = |x: i32, z: i32| {
                (level(x, z) - lake.level).abs() < 0.3 || island.bare_height(f64::from(x * 2), f64::from(z * 2)) > lake.level
            };
            if ![(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|(i, j)| holds(x + i * STEP, z + j * STEP)) {
                continue;
            }
            let base = points.len() as u32;
            for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let at = |k: i32| k as f32 * 2.0;
                points.push(Ripple {
                    position: [at(x + i * STEP), lake.level, at(z + j * STEP)],
                    flow: [0.12, 0.03],
                    run: [0.0; 3],
                    lake: 1.0,
                    sheet: [0.0; 4],
                });
            }
            indices.extend([0, 2, 1, 1, 2, 3].map(|i| base + i));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waves_have_the_height_that_was_measured() {
        // The mean square of the surface is the sum over all waves, both ways.
        let height = |wind: f32| {
            let sum: f32 = spectrum(Vec2::new(wind, 0.0)).iter().flatten().map(|x| x * x).sum();
            4.0 * sum.sqrt()
        };
        let (calm, strong) = (height(4.0), height(12.0));
        assert!((0.2..0.9).contains(&calm), "{calm}");
        assert!((1.2..3.5).contains(&strong), "{strong}");
    }
}
