//! Makes meshes from functions that say how far a point is from a surface.

use glam::{DVec3, UVec3, Vec3};
use rayon::prelude::*;

/// Turns a function into a mesh, where it is less than 0 inside. Positions are relative to `low`.
/// This is the method of "naive surface nets": one corner in each cell that the surface crosses.
pub fn nets(low: DVec3, high: DVec3, step: f64, inside: impl Fn(DVec3) -> f32 + Sync) -> (Vec<Vec3>, Vec<[u32; 4]>) {
    let size = ((high - low) / step).ceil().as_uvec3() + 1;
    let row = size.x as usize;
    let layer = row * size.y as usize;
    let mut values = vec![0f32; layer * size.z as usize];
    values.par_chunks_mut(layer).enumerate().for_each(|(z, values)| {
        for (i, value) in values.iter_mut().enumerate() {
            let at = UVec3::new((i % row) as u32, (i / row) as u32, z as u32);
            *value = inside(low + at.as_dvec3() * step);
        }
    });
    let mut corners = Vec::new();
    let mut which = vec![u32::MAX; values.len()];
    let index = |x: usize, y: usize, z: usize| z * layer + y * row + x;
    let (nx, ny, nz) = (size.x as usize, size.y as usize, size.z as usize);
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let v: [f32; 8] = std::array::from_fn(|i| values[index(x + (i & 1), y + (i >> 1 & 1), z + (i >> 2))]);
                let count = v.iter().filter(|&&v| v < 0.0).count();
                if count == 0 || count == 8 {
                    continue;
                }
                let (mut sum, mut crossed) = (Vec3::ZERO, 0.0);
                for i in 0..8usize {
                    for axis in 0..3 {
                        let j = i | 1 << axis;
                        if j != i && (v[i] < 0.0) != (v[j] < 0.0) {
                            let corner = |i: usize| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32);
                            sum += corner(i).lerp(corner(j), v[i] / (v[i] - v[j]));
                            crossed += 1.0;
                        }
                    }
                }
                which[index(x, y, z)] = corners.len() as u32;
                corners.push((Vec3::new(x as f32, y as f32, z as f32) + sum / crossed) * step as f32);
            }
        }
    }
    let mut faces = Vec::new();
    for z in 1..nz - 1 {
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = values[index(x, y, z)] < 0.0;
                let mut face = |other: usize, cells: [usize; 4]| {
                    if here != (values[other] < 0.0) {
                        let face = cells.map(|cell| which[cell]);
                        faces.push(if here { face } else { [face[3], face[2], face[1], face[0]] });
                    }
                };
                face(index(x + 1, y, z), [index(x, y - 1, z - 1), index(x, y, z - 1), index(x, y, z), index(x, y - 1, z)]);
                face(index(x, y + 1, z), [index(x - 1, y, z - 1), index(x - 1, y, z), index(x, y, z), index(x, y, z - 1)]);
                face(index(x, y, z + 1), [index(x - 1, y - 1, z), index(x, y - 1, z), index(x, y, z), index(x - 1, y, z)]);
            }
        }
    }
    (corners, faces)
}

/// The way out of a solid at a point, from points `e` metres around it.
pub fn slope(p: DVec3, e: f64, inside: &impl Fn(DVec3) -> f32) -> Vec3 {
    let along = |axis: DVec3| inside(p + axis * e) - inside(p - axis * e);
    Vec3::new(along(DVec3::X), along(DVec3::Y), along(DVec3::Z)).normalize_or(Vec3::Y)
}
