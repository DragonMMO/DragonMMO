//! Turns the model of a fish in `art` into the files that the game loads, as its recipe there says it. Its pictures are
//! inside of the models.

use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use defs::Fish;
use glam::Vec3;
use rig::fish::{FINS, LENGTH, MIDDLE, Rig};
use world::model::{pack_normal, unpack_normal};
use world::skin::{Corner, Material, Pictures, Shape, Skin};

use crate::animals::{pictures, save, skin, stack};
use crate::creature::{Recipe, cleared};

pub fn make(fish: &Fish, art: &Path, recipe: &Recipe, assets: &Path) -> Result<(), Box<dyn Error>> {
    let read = |name: &String| fs::read(art.join(name).with_extension("glb")).map_err(|error| format!("{name}.glb: {error}"));
    // All of them look alike, whatever their sex and age.
    let levels = recipe.shapes.get("All").filter(|_| recipe.shapes.len() == 1).ok_or("a fish only has the shape All")?;
    let picture = |what: &str| format!("fish_{what}");
    let own = Pictures { color: picture("color"), normal: Some(picture("normal")), surface: Some(picture("surface")) };
    let material = Material { male: own.clone(), female: own.clone(), young: own, roughness: 0.08, pupils: [0.0; 2] };
    let mut whole = Skin::default();
    let mut scale = None;
    for name in levels {
        let mut level = skin(&read(name)?, &[""], vec![material.clone()])?;
        recipe.rename(&mut level)?;
        smooth(&mut level);
        two_sided(&mut level);
        // Simpler shapes are a little shorter, but their bones are the same.
        let scale = *scale.get_or_insert_with(|| LENGTH / long(&level));
        fit(&mut level, scale)?;
        println!("{name}: {} triangles", level.indices.len() / 3);
        stack(&mut whole, level).map_err(|why| format!("{name}: {why}"))?;
    }
    whole.female = whole.corners.iter().map(|corner| Shape { position: corner.position, normal: corner.normal }).collect();
    whole.young = whole.female.clone();
    let to = fish.folder(assets);
    cleared(&to)?;
    save(&mut whole, &recipe.simpler, 0.0, &[], &to.join("model.skin"))?;
    // This says which bone is missing, if one is.
    Rig::new(&whole)?;
    pictures(&read(levels.first().ok_or("it has no shape")?)?, &to, "fish", recipe.side)
}

/// Degrees between two triangles that still look like one round surface. The edges of fins are sharper.
const ROUND: f32 = 70.0;

/// In the file every triangle is flat, and one would see each of them in the light. Here the ones that meet in a
/// corner share its direction, and corners that are the same become one.
fn smooth(skin: &mut Skin) {
    let place = |i: u32| skin.corners[i as usize].position.map(|x| (x * 1e4).round() as i32);
    let at = |i: u32| Vec3::from(skin.corners[i as usize].position);
    let triangles = skin.indices.as_chunks::<3>().0;
    let flat: Vec<Vec3> = triangles.iter().map(|&[a, b, c]| (at(b) - at(a)).cross(at(c) - at(a)).normalize_or_zero()).collect();
    // The triangles around each place, and how much of the way around it each one takes.
    let mut around: HashMap<[i32; 3], Vec<(Vec3, f32)>> = HashMap::new();
    for (triangle, flat) in triangles.iter().zip(&flat) {
        for k in 0..3 {
            let [own, next, last] = [0, 1, 2].map(|i| triangle[(k + i) % 3]);
            let angle = (at(next) - at(own)).angle_between(at(last) - at(own));
            around.entry(place(own)).or_default().push((*flat, if angle.is_finite() { angle } else { 0.0 }));
        }
    }
    let least = ROUND.to_radians().cos();
    let (mut corners, mut indices, mut known) = (Vec::new(), Vec::new(), HashMap::new());
    for (triangle, flat) in triangles.iter().zip(&flat) {
        for &i in triangle {
            let near = around[&place(i)].iter().filter(|(other, _)| other.dot(*flat) > least);
            let normal = near.map(|(other, angle)| *other * *angle).sum::<Vec3>().normalize_or(*flat);
            let corner = Corner { normal: pack_normal(normal), ..skin.corners[i as usize] };
            indices.push(*known.entry(bytemuck::bytes_of(&corner).to_vec()).or_insert_with(|| {
                corners.push(corner);
                corners.len() as u32 - 1
            }));
        }
    }
    (skin.corners, skin.indices) = (corners, indices);
}

/// The paired fins are single sheets, and the game only draws the front of a triangle. So they get a back.
fn two_sided(skin: &mut Skin) {
    let fins: Vec<u8> = (0..).zip(&skin.bones).filter(|(_, bone)| FINS.contains(&&*bone.name)).map(|(i, _)| i).collect();
    let of_fin = |corner: u32| {
        let corner = &skin.corners[corner as usize];
        let share = |(bone, weight): (&u8, &u8)| if fins.contains(bone) { u32::from(*weight) } else { 0 };
        corner.bones.iter().zip(&corner.weights).map(share).sum::<u32>() > 60
    };
    let backs: Vec<[u32; 3]> = skin.indices.as_chunks::<3>().0.iter().filter(|t| t.iter().all(|&i| of_fin(i))).copied().collect();
    for [a, b, c] in backs {
        for i in [a, c, b] {
            let mut corner = skin.corners[i as usize];
            corner.normal = pack_normal(-unpack_normal(corner.normal));
            skin.indices.push(skin.corners.len() as u32);
            skin.corners.push(corner);
        }
    }
}

/// From its nose to the end of its tail.
fn long(skin: &Skin) -> f32 {
    let along = skin.corners.iter().map(|corner| corner.position[2]);
    along.clone().fold(f32::MIN, f32::max) - along.fold(f32::MAX, f32::min)
}

/// Makes it as long as it is in the game, with the middle of its body at the origin.
fn fit(skin: &mut Skin, scale: f32) -> Result<(), Box<dyn Error>> {
    let middle = skin.bones.iter().find(|bone| bone.name == MIDDLE).ok_or("it has no middle")?.at;
    let own = |p: Vec3| (p - middle.with_x(0.0)) * scale;
    skin.corners.iter_mut().for_each(|corner| corner.position = own(corner.position.into()).to_array());
    for bone in &mut skin.bones {
        bone.at = own(bone.at);
        (bone.female, bone.young) = (bone.at, bone.at);
    }
    Ok(())
}
