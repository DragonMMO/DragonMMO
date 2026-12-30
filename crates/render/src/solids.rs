//! Meshes that are made when the game starts: the cave and the rock blocks.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};
use rayon::prelude::*;
use world::island::Island;
use world::nets::{nets, slope};

#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
pub struct Point {
    position: [f32; 3],
    normal: [f32; 3],
    shade: f32,
}

pub const POINT: wgpu::VertexBufferLayout = wgpu::VertexBufferLayout {
    array_stride: size_of::<Point>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32],
};

#[derive(Clone, Default)]
pub struct Mesh {
    pub points: Vec<Point>,
    pub indices: Vec<u32>,
}

/// How open a place on a solid is, from 0 to 1.
fn openness(p: DVec3, n: Vec3, inside: &impl Fn(DVec3) -> f32) -> f32 {
    let mut hidden = 0.0;
    for i in 1..=6 {
        let far = 0.12 * (i * i) as f32;
        let free = inside(p + n.as_dvec3() * f64::from(far));
        hidden += (far - free).max(0.0) / far * 0.22 / i as f32 * 1.6;
    }
    (1.0 - hidden).clamp(0.12, 1.0)
}

/// A solid of the island. Its positions are relative to the returned point.
fn solid(
    low: DVec3,
    high: DVec3,
    step: f64,
    inside: impl Fn(DVec3) -> f32 + Sync,
    shade: impl Fn(DVec3) -> f32 + Sync,
    keep: impl Fn(DVec3) -> bool + Sync,
) -> (DVec3, Mesh) {
    let (corners, faces) = nets(low, high, step, &inside);
    let points = corners.par_iter().map(|&corner| {
        let p = low + corner.as_dvec3();
        let n = slope(p, 0.04, &inside);
        Point { position: corner.to_array(), normal: n.to_array(), shade: openness(p, n, &inside) * shade(p) }
    });
    let kept: Vec<bool> = corners.par_iter().map(|&corner| keep(low + corner.as_dvec3())).collect();
    let faces = faces.iter().filter(|face| face.iter().any(|&i| kept[i as usize]));
    let indices = faces.flat_map(|&[a, b, c, d]| [a, b, c, a, c, d]).collect();
    (low, Mesh { points: points.collect(), indices })
}

/// The walls of the cave, seen from inside.
pub fn cave(island: &Island) -> (DVec3, Mesh) {
    let cave = &island.info.cave;
    let (mut low, mut high) = (DVec3::MAX, DVec3::MIN);
    let into = -cave.out;
    let right = Vec3::new(-into.z, 0.0, into.x);
    for room in &cave.rooms {
        let m = room.middle;
        let at = cave.mouth + (into * m.x + Vec3::Y * m.y + right * m.z).as_dvec3();
        let size = f64::from(room.size.max_element()) + 1.5;
        low = low.min(at - size);
        high = high.max(at + size);
    }
    let shade = |p: DVec3| {
        let deep = cave.inside(p).x;
        dragon_core::lerp(0.10, 1.0, dragon_core::smoothstep(19.0, -1.0, deep))
    };
    let keep = |p: DVec3| p.y < f64::from(island.bare_height(p.x, p.z)) + 0.1;
    solid(low, high, 0.34, |p| -cave.air(p), shade, keep)
}

pub fn crags(island: &Island) -> Vec<(DVec3, Mesh)> {
    let all = |p: DVec3| island.info.crags.iter().map(|crag| crag.rock(p)).fold(f32::MAX, f32::min);
    (island.info.crags.iter())
        .map(|crag| {
            let [low, high] = crag.bounds();
            // Other blocks and the ground nearby make corners dark, too.
            let shade = |p: DVec3| {
                let n = slope(p, 0.04, &|p| crag.rock(p));
                let ground = (p.y - f64::from(island.bare_height(p.x, p.z))) as f32;
                openness(p, n, &all) * dragon_core::lerp(0.55, 1.0, (ground / 1.6).clamp(0.0, 1.0))
            };
            solid(low, high, 0.13, |p| crag.rock(p), shade, |_| true)
        })
        .collect()
}

/// Where the land is cut open for the cave: less than 0 in the hole. Its corner and side come first.
pub fn hole(island: &Island, side: usize) -> ([f32; 4], Vec<f32>) {
    const METRES: f64 = 40.0;
    let cave = &island.info.cave;
    let corner = cave.mouth - DVec3::new(METRES / 2.0, 0.0, METRES / 2.0);
    let values = (0..side * side).into_par_iter().map(|i| {
        let at = |i: usize| (i as f64 + 0.5) / side as f64 * METRES;
        let (x, z) = (corner.x + at(i % side), corner.z + at(i / side));
        cave.air(DVec3::new(x, f64::from(island.bare_height(x, z)), z)).clamp(-5.0, 5.0)
    });
    ([corner.x as f32, corner.z as f32, METRES as f32, 0.0], values.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ball_becomes_a_closed_mesh_that_faces_outwards() {
        let ball = |p: DVec3| p.length() as f32 - 1.0;
        let (corners, faces) = nets(DVec3::splat(-1.5), DVec3::splat(1.5), 0.2, ball);
        assert!(faces.len() > 100);
        for corner in &corners {
            assert!(((*corner - 1.5).length() - 1.0).abs() < 0.05);
        }
        for face in &faces {
            let [a, b, c, _] = face.map(|i| corners[i as usize] - 1.5);
            assert!((b - a).cross(c - a).dot(a) > 0.0);
        }
        // Every edge has two faces.
        let mut edges = std::collections::HashMap::new();
        for face in &faces {
            for i in 0..4 {
                let (a, b) = (face[i], face[(i + 1) % 4]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        assert!(edges.values().all(|&count| count == 2));
    }
}
