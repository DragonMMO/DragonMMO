//! Noise that is the same on every PC, for making the land and for things scattered at run time.

use glam::{DVec2, DVec3, Vec2, Vec3};

/// Mixes three whole numbers into 32 random bits.
pub fn hash(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = seed ^ 0x9e37_79b9;
    for v in [x as u32, y as u32] {
        h = (h ^ v).wrapping_mul(0x85eb_ca6b);
        h ^= h >> 15;
        h = h.wrapping_mul(0xc2b2_ae35);
        h ^= h >> 13;
    }
    h
}

/// From 0 up to 1.
pub fn unit(hash: u32) -> f32 {
    (hash >> 8) as f32 / (1u32 << 24) as f32
}

/// Several numbers from 0 to 1 for one cell.
pub fn cell<const N: usize>(x: i32, y: i32, seed: u32) -> [f32; N] {
    std::array::from_fn(|i| unit(hash(x, y, seed.wrapping_add(i as u32 * 0x6d2b_79f5))))
}

fn slope(x: i32, y: i32, seed: u32) -> Vec2 {
    let (s, c) = (unit(hash(x, y, seed)) * std::f32::consts::TAU).sin_cos();
    Vec2::new(c, s)
}

fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Smooth noise from about -1 to 1, with features about 1 wide.
pub fn noise(p: DVec2, seed: u32) -> f32 {
    let floor = p.floor();
    let f = (p - floor).as_vec2();
    let (x, y) = (floor.x as i32, floor.y as i32);
    let corner = |i: i32, j: i32| slope(x + i, y + j, seed).dot(f - Vec2::new(i as f32, j as f32));
    let (u, v) = (fade(f.x), fade(f.y));
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * u;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * u;
    (top + (bottom - top) * v) * 1.5
}

/// Octaves of [`noise`], each twice as fine and half as strong.
pub fn layered(p: DVec2, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut size, mut p) = (0.0, 0.5, p);
    for i in 0..octaves {
        sum += size * noise(p, seed.wrapping_add(i * 1013));
        size *= 0.5;
        // Turned a little each time, so that the grids do not line up.
        p = DVec2::new(p.x * 1.6 - p.y * 1.2, p.x * 1.2 + p.y * 1.6) + 17.3;
    }
    sum
}

/// Like [`layered`], with sharp crests. From 0 to about 1.
pub fn ridged(p: DVec2, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut size, mut p, mut last) = (0.0, 0.5, p, 1.0);
    for i in 0..octaves {
        let crest = 1.0 - noise(p, seed.wrapping_add(i * 977)).abs();
        let crest = crest * crest;
        sum += size * crest * last;
        last = crest.clamp(0.0, 1.0);
        size *= 0.5;
        p = DVec2::new(p.x * 1.6 - p.y * 1.2, p.x * 1.2 + p.y * 1.6) + 9.1;
    }
    sum
}

/// Smooth noise in space, from about -1 to 1.
pub fn solid(p: DVec3, seed: u32) -> f32 {
    let floor = p.floor();
    let f = (p - floor).as_vec3();
    let (x, y, z) = (floor.x as i32, floor.y as i32, floor.z as i32);
    let value = |i: i32, j: i32, k: i32| unit(hash(x + i, (y + j).wrapping_mul(7919) ^ (z + k), seed)) * 2.0 - 1.0;
    let u = Vec3::new(fade(f.x), fade(f.y), fade(f.z));
    let mut sum = 0.0;
    for (i, wx) in [(0, 1.0 - u.x), (1, u.x)] {
        for (j, wy) in [(0, 1.0 - u.y), (1, u.y)] {
            for (k, wz) in [(0, 1.0 - u.z), (1, u.z)] {
                sum += value(i, j, k) * wx * wy * wz;
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_smooth_and_bounded() {
        let mut most: f32 = 0.0;
        for i in 0..20_000 {
            let p = DVec2::new(f64::from(i) * 0.013 - 90.0, f64::from(i % 137) * 0.31);
            let here = noise(p, 5);
            most = most.max(here.abs());
            assert!((noise(p + DVec2::new(1e-4, 0.0), 5) - here).abs() < 1e-3);
        }
        assert!((0.6..=1.1).contains(&most), "{most}");
    }
}
