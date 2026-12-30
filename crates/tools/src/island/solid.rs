//! How far rocks stand above the bare ground, so that dragons can walk on what they see.

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use glam::{DVec3, Quat, Vec3};
use rayon::prelude::*;
use world::cave::Cave;
use world::island::{HALF, SIDE};
use world::model::Model;
use world::nature::{Nature, Sort};
use world::tile::Object;

use super::grid::Grid;

/// Metres from the ground to the top of the rock above it, for each height of the map.
pub fn rocks(objects: &[Object], nature: &Nature, ground: &Grid, cave: &Cave) -> io::Result<Vec<f32>> {
    let shapes: Vec<Option<Vec<Shape>>> = (nature.objects.par_iter())
        .map(|kind| {
            let solid = matches!(kind.sort, Sort::Rock | Sort::Cliff);
            let path = Path::new("assets/models").join(format!("{}.model", kind.model));
            solid.then(|| Model::load(path).map(|model| shapes(&model))).transpose()
        })
        .collect::<io::Result<_>>()?;
    // Numbers above 0 keep their order as bits, so the highest one of many threads wins.
    let tops: Vec<AtomicU32> = (0..SIDE * SIDE).map(|_| AtomicU32::new(0)).collect();
    objects.par_iter().for_each(|object| {
        let Some(shapes) = &shapes[object.kind as usize] else { return };
        let shape = shapes.iter().find(|shape| u32::from(object.luck) < shape.limit).unwrap_or(&shapes[shapes.len() - 1]);
        let (s, c) = object.yaw.sin_cos();
        let place = |v: Vec3| {
            let turned = Vec3::new(v.x * c + v.z * s + object.lean[0] * v.y, v.y, v.z * c - v.x * s + object.lean[1] * v.y);
            Vec3::from(object.position) + Vec3::new(HALF, 0.0, HALF) + turned * object.scale
        };
        for corners in &shape.triangles {
            cover(corners.map(place), |x, z, y| {
                let i = z * SIDE + x;
                let above = y - ground.v[i];
                if above > 0.0 {
                    tops[i].fetch_max(above.to_bits(), Ordering::Relaxed);
                }
            });
        }
    });
    let mut tops: Vec<f32> = tops.into_iter().map(|bits| f32::from_bits(bits.into_inner())).collect();
    // Nothing that hangs over the shelf of the nest may count as its floor.
    tops.par_iter_mut().enumerate().for_each(|(i, top)| {
        let at = cave.inside(DVec3::new(ground.at(i).x, cave.mouth.y, ground.at(i).y));
        if at.x > -14.0 && at.x < 1.0 && at.z.abs() < 10.0 {
            *top = 0.0;
        }
    });
    Ok(tops)
}

struct Shape {
    /// Objects with less luck than this look so.
    limit: u32,
    triangles: Vec<[Vec3; 3]>,
}

fn shapes(model: &Model) -> Vec<Shape> {
    let sum: f32 = model.variants.iter().map(|variant| variant.weight.max(1e-3)).sum();
    let mut share = 0.0;
    let shape = |variant: &world::model::Variant| {
        share += variant.weight.max(1e-3) / sum;
        let mut triangles = Vec::new();
        for piece in variant.levels.first().iter().flat_map(|level| &level.pieces) {
            let place = |p: [f32; 3]| Quat::mul_vec3(piece.rotation, Vec3::from(p)) * piece.scale + piece.position;
            for part in &model.meshes[piece.mesh as usize].parts {
                triangles.extend(part.triangles.iter().map(|corners| corners.map(|i| place(part.vertices[i as usize].position))));
            }
        }
        Shape { limit: (share * 65536.0) as u32, triangles }
    };
    model.variants.iter().map(shape).collect()
}

/// Calls `put` with the height of a triangle at each whole metre below or above it.
fn cover([a, b, c]: [Vec3; 3], put: impl Fn(usize, usize, f32)) {
    let (low, high) = (a.min(b).min(c), a.max(b).max(c));
    let area = (b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x);
    if area.abs() < 1e-7 {
        return;
    }
    let from = |low: f32| low.ceil().max(0.0) as usize;
    let to = |high: f32| (high.floor() + 1.0).clamp(0.0, SIDE as f32) as usize;
    for z in from(low.z)..to(high.z) {
        for x in from(low.x)..to(high.x) {
            let (px, pz) = (x as f32, z as f32);
            let v = ((px - a.x) * (c.z - a.z) - (pz - a.z) * (c.x - a.x)) / area;
            let w = ((b.x - a.x) * (pz - a.z) - (b.z - a.z) * (px - a.x)) / area;
            if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
                put(x, z, a.y + (b.y - a.y) * v + (c.y - a.y) * w);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_triangle_covers_what_is_below_it() {
        let found = std::cell::RefCell::new(Vec::new());
        let corners = [Vec3::new(0.5, 2.0, 0.5), Vec3::new(3.25, 4.75, 0.5), Vec3::new(0.5, 2.0, 3.25)];
        cover(corners, |x, z, y| found.borrow_mut().push((x, z, (y * 100.0).round())));
        assert_eq!(*found.borrow(), [(1, 1, 250.0), (2, 1, 350.0), (1, 2, 250.0)]);
    }
}
