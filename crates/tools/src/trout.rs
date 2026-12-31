//! Turns the trout in `art/trout` into the files that the game loads. Other than for the sheep and the dragon,
//! its simpler shapes come with it, and its pictures are inside of the models.

use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use glam::Vec3;
use rig::trout::{FINS, LENGTH, MIDDLE};
use serde_json::Value;
use world::model::{pack_normal, unpack_normal};
use world::skin::{Corner, Part, Shape, Skin};
use world::texture::Format;

use crate::animals::{Animal, decode, skin};

/// The full model, and what stands in for it farther away.
const LEVELS: [&str; 3] = ["copperfin_trout_lod0", "copperfin_trout_lod1", "copperfin_trout_lod2"];
const SIDE: usize = 512;

pub const TROUT: Animal = Animal {
    name: "trout",
    // All of them look alike, whatever their sex and age.
    kinds: [("", "trout"); 3],
    materials: &[("", "", SIDE)],
    pupils: [0.0; 2],
    small: 1.0,
    levels: &[],
    bends: 0.0,
};

pub fn make(art: &Path, assets: &Path) -> Result<(), Box<dyn Error>> {
    let read = |name: &str| fs::read(art.join("trout").join(name).with_extension("glb"));
    let mut whole = Skin::default();
    let mut scale = None;
    for name in LEVELS {
        let mut level = skin(&TROUT, &read(name)?)?;
        smooth(&mut level);
        two_sided(&mut level);
        // Simpler shapes are a little shorter, but their bones are the same.
        let scale = *scale.get_or_insert_with(|| LENGTH / long(&level));
        fit(&mut level, scale)?;
        if whole.bones.is_empty() {
            (whole.bones, whole.materials) = (level.bones, level.materials);
        } else if !whole.bones.iter().zip(&level.bones).all(|(a, b)| a.name == b.name && a.at.distance(b.at) < 1e-4) {
            return Err(format!("{name} has other bones").into());
        }
        let (corner, first) = (whole.corners.len() as u32, whole.indices.len() as u32);
        whole.parts.push(Part { material: 0, first, count: level.indices.len() as u32 });
        whole.indices.extend(level.indices.iter().map(|i| corner + i));
        whole.corners.extend(level.corners);
        println!("{name}: {} triangles", level.indices.len() / 3);
    }
    whole.female = whole.corners.iter().map(|corner| Shape { position: corner.position, normal: corner.normal }).collect();
    whole.young = whole.female.clone();
    let path = assets.join("models/trout.skin");
    fs::write(&path, whole.to_bytes())?;
    println!("{}: {} bones, {} corners", path.display(), whole.bones.len(), whole.corners.len());

    let bytes = read(LEVELS[0])?;
    for (what, format) in [("color", Format::Color), ("normal", Format::Normal), ("surface", Format::Data)] {
        let mut picture = decode(image(&bytes, what)?, SIDE, format)?;
        if what == "surface" {
            // Red holds nothing in this file, and nothing on an animal is metal.
            picture.pixels.iter_mut().for_each(|pixel| (pixel[0], pixel[2]) = (255.0, 0.0));
        }
        let packed = picture.pack(format);
        let path = assets.join("textures").join(format!("trout_{what}.tex"));
        fs::write(&path, packed.to_bytes())?;
        println!("{}: {}x{}", path.display(), packed.width, packed.height);
    }
    Ok(())
}

/// One of the pictures inside a model.
fn image<'a>(bytes: &'a [u8], what: &str) -> Result<&'a [u8], Box<dyn Error>> {
    let length = u32::from_le_bytes(bytes.get(12..16).ok_or("too short")?.try_into()?) as usize;
    let json: Value = serde_json::from_slice(bytes.get(20..20 + length).ok_or("too short")?)?;
    let material = &json["materials"][0];
    let texture = match what {
        "color" => &material["pbrMetallicRoughness"]["baseColorTexture"],
        "normal" => &material["normalTexture"],
        _ => &material["pbrMetallicRoughness"]["metallicRoughnessTexture"],
    };
    let number = |value: &Value| value.as_u64().map(|x| x as usize).ok_or_else(|| format!("the picture {what} is missing"));
    let source = number(&json["textures"][number(&texture["index"])?]["source"])?;
    let view = &json["bufferViews"][number(&json["images"][source]["bufferView"])?];
    let start = 28 + length + view["byteOffset"].as_u64().unwrap_or(0) as usize;
    Ok(bytes.get(start..start + number(&view["byteLength"])?).ok_or("too short")?)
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
