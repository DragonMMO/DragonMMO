//! Turns the animals in `art` into the files that the game loads.

use std::error::Error;
use std::fs;
use std::path::Path;

use glam::{Quat, Vec3};
use serde_json::Value;
use world::model::pack_normal;
use world::skin::{Bone, Corner, Material, Part, Pictures, Shape, Skin};
use world::texture::Format;

use crate::blocks::{Picture, to_linear};
use crate::simpler;

/// Which files in `art` belong to an animal, and what they become.
pub struct Animal {
    /// Its folder in the art, and its name in the game.
    pub(crate) name: &'static str,
    /// Names of a male, a female and a young one, in the art and in the game.
    pub(crate) kinds: [(&'static str, &'static str); 3],
    /// Name in the art, name in the game, and the side of the textures. Without names, there is only one.
    pub(crate) materials: &'static [(&'static str, &'static str, usize)],
    /// Half the width of the pupils of an adult and of a hatchling, in widths of the picture.
    pub(crate) pupils: [f32; 2],
    /// How long the young one in the art is, compared with an adult.
    pub(crate) small: f32,
    /// How many triangles to keep for each greater distance, and how much more to keep where it bends.
    pub(crate) levels: &'static [usize],
    pub(crate) bends: f64,
}

pub const DRAGON: Animal = Animal {
    name: "dragon",
    kinds: [("Dragon", "dragon"), ("DragonFemale", "dragon_female"), ("DragonBaby", "dragon_young")],
    materials: &[("Body", "body", 2048), ("Head", "head", 2048), ("Wing", "wing", 2048), ("Hard", "hard", 1024), ("Eye", "eye", 512)],
    pupils: [0.036, 0.090],
    // It weighs 5 of 1000 kg.
    small: 0.170_998,
    levels: &[40000, 16000, 6000, 2000],
    bends: 0.1,
};

pub const SHEEP: Animal = Animal {
    name: "sheep",
    kinds: [("SheepRam", "sheep_ram"), ("Sheep", "sheep"), ("SheepLamb", "sheep_lamb")],
    materials: &[("", "", 1024)],
    pupils: [0.0; 2],
    small: rig::sheep::LAMB,
    levels: &[5000, 1500, 400],
    bends: 0.0,
};

/// Words with a line between them, without the empty ones.
fn joined(words: &[&str]) -> String {
    words.iter().filter(|word| !word.is_empty()).copied().collect::<Vec<_>>().join("_")
}

/// In the file an animal looks along +z, and in the game along -z.
fn turned(p: Vec3) -> Vec3 {
    Vec3::new(-p.x, p.y, -p.z)
}

pub fn make(animal: &Animal, art: &Path, assets: &Path) -> Result<(), Box<dyn Error>> {
    let art = art.join(animal.name);
    let read = |kind: (&str, &str)| skin(animal, &fs::read(art.join(kind.0).with_extension("glb"))?);
    let [male, female, young] = animal.kinds;
    let (mut skin, female, young) = (read(male)?, read(female)?, read(young)?);
    (skin.female, skin.young) = (shape(&skin, &female, 1.0)?, shape(&skin, &young, animal.small)?);
    for ((bone, female), young) in skin.bones.iter_mut().zip(&female.bones).zip(&young.bones) {
        (bone.female, bone.young) = (female.at, young.at / animal.small);
    }
    let triangles = skin.indices.len() / 3;
    simpler::add(&mut skin, animal.levels, animal.bends);
    let path = assets.join("models").join(animal.name).with_extension("skin");
    fs::write(&path, skin.to_bytes())?;
    println!("{}: {} bones, {} corners, {triangles} triangles", path.display(), skin.bones.len(), skin.corners.len());
    for level in skin.parts.chunks(skin.materials.len()).skip(1) {
        println!("  and {} from farther away", level.iter().map(|part| part.count / 3).sum::<u32>());
    }
    let textures = assets.join("textures");
    for ((theirs, ours, side), kind) in animal.materials.iter().flat_map(|material| animal.kinds.map(|kind| (*material, kind))) {
        let picture = |what: &str, format: Format| -> Result<Option<Picture>, Box<dyn Error>> {
            let path = art.join(format!("textures/T_{}.png", joined(&[kind.0, theirs, what])));
            if path.exists() { Ok(Some(open(&path, side, format)?)) } else { Ok(None) }
        };
        let mut surface = picture("ORM", Format::Data)?;
        if let Some(surface) = &mut surface {
            // Nothing on an animal is metal, so that channel holds the light that shines through.
            let through = picture("Transmission", Format::Data)?;
            for (i, pixel) in surface.pixels.iter_mut().enumerate() {
                pixel[2] = through.as_ref().map_or(0.0, |through| through.pixels[i][0]);
            }
        }
        for (what, picture, format) in [
            ("color", picture("BaseColor", Format::Color)?, Format::Color),
            ("normal", picture("Normal", Format::Normal)?, Format::Normal),
            ("surface", surface, Format::Data),
        ] {
            let Some(picture) = picture else { continue };
            let packed = picture.pack(format);
            let path = textures.join(joined(&[kind.1, ours, what])).with_extension("tex");
            fs::write(&path, packed.to_bytes())?;
            println!("{}: {}x{}", path.display(), packed.width, packed.height);
        }
    }
    Ok(())
}

fn open(path: &Path, side: usize, format: Format) -> Result<Picture, Box<dyn Error>> {
    decode(&fs::read(path)?, side, format)
}

/// A picture from the bytes of a PNG file, no larger than `side`.
pub(crate) fn decode(bytes: &[u8], side: usize, format: Format) -> Result<Picture, Box<dyn Error>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info()?;
    let mut bytes = vec![0; reader.output_buffer_size().ok_or("too large")?];
    let about = reader.next_frame(&mut bytes)?;
    let channels = about.color_type.samples();
    let pixels = bytes[..about.buffer_size()].chunks_exact(channels).map(|pixel| {
        let get = |i: usize| f32::from(pixel[if channels < 3 { 0 } else { i }]);
        let color = [get(0), get(1), get(2)];
        let [r, g, b] = if format == Format::Color { color.map(to_linear) } else { color };
        [r, g, b, 255.0]
    });
    let mut picture = Picture { width: about.width as usize, height: about.height as usize, pixels: pixels.collect() };
    while picture.width > side {
        picture = picture.half(format);
    }
    Ok(picture)
}

/// Adds a simpler shape that came with a model. It must have the same bones.
pub(crate) fn stack(whole: &mut Skin, level: Skin) -> Result<(), Box<dyn Error>> {
    if whole.bones.is_empty() {
        (whole.bones, whole.materials) = (level.bones, level.materials);
    } else if !whole.bones.iter().zip(&level.bones).all(|(a, b)| a.name == b.name && a.at.distance(b.at) < 1e-4) {
        return Err("it has other bones".into());
    }
    let (corner, first) = (whole.corners.len() as u32, whole.indices.len() as u32);
    whole.parts.push(Part { material: 0, first, count: level.indices.len() as u32 });
    whole.indices.extend(level.indices.iter().map(|i| corner + i));
    whole.corners.extend(level.corners);
    Ok(())
}

/// Takes the pictures out of a model that has them inside.
pub(crate) fn pictures(bytes: &[u8], assets: &Path, name: &str, side: usize) -> Result<(), Box<dyn Error>> {
    for (what, format) in [("color", Format::Color), ("normal", Format::Normal), ("surface", Format::Data)] {
        let mut picture = decode(image(bytes, what)?, side, format)?;
        if what == "surface" {
            // Red holds nothing in these files, and nothing on an animal is metal.
            picture.pixels.iter_mut().for_each(|pixel| (pixel[0], pixel[2]) = (255.0, 0.0));
        }
        let packed = picture.pack(format);
        let path = assets.join("textures").join(format!("{name}_{what}.tex"));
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

/// The numbers of an accessor, as many for each entry as it has.
struct Reader<'a> {
    json: &'a Value,
    data: &'a [u8],
}

impl Reader<'_> {
    fn numbers(&self, accessor: &Value) -> Option<Vec<f32>> {
        let accessor = &self.json["accessors"][accessor.as_u64()? as usize];
        let view = &self.json["bufferViews"][accessor["bufferView"].as_u64()? as usize];
        let start = view["byteOffset"].as_u64().unwrap_or(0) + accessor["byteOffset"].as_u64().unwrap_or(0);
        let width = match accessor["type"].as_str()? {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            _ => return None,
        };
        let kind = accessor["componentType"].as_u64()?;
        let size = match kind {
            5121 => 1,
            5123 => 2,
            5125 | 5126 => 4,
            _ => return None,
        };
        let stride = view["byteStride"].as_u64().map_or(width * size, |stride| stride as usize);
        let scale = match (accessor["normalized"].as_bool().unwrap_or(false), kind) {
            (true, 5121) => 1.0 / 255.0,
            (true, 5123) => 1.0 / 65535.0,
            _ => 1.0,
        };
        let mut numbers = Vec::new();
        for entry in 0..accessor["count"].as_u64()? as usize {
            for i in 0..width {
                let at = start as usize + entry * stride + i * size;
                let bytes = self.data.get(at..at + size)?;
                numbers.push(match kind {
                    5121 => f32::from(bytes[0]) * scale,
                    5123 => f32::from(u16::from_le_bytes(bytes.try_into().ok()?)) * scale,
                    5125 => u32::from_le_bytes(bytes.try_into().ok()?) as f32,
                    _ => f32::from_le_bytes(bytes.try_into().ok()?),
                });
            }
        }
        Some(numbers)
    }
}

/// The shape of a female or a young one, which must be the same model. `size` is how large it is there.
fn shape(skin: &Skin, other: &Skin, size: f32) -> Result<Vec<Shape>, Box<dyn Error>> {
    let alike = |(a, b): (&Corner, &Corner)| a.uv == b.uv && a.bones == b.bones && a.weights == b.weights;
    if skin.indices != other.indices || skin.corners.len() != other.corners.len() || !skin.corners.iter().zip(&other.corners).all(alike) {
        return Err("one model has other corners than the male".into());
    }
    for (bone, other) in skin.bones.iter().zip(&other.bones) {
        if bone.name != other.name || bone.parent != other.parent || bone.turn.angle_between(other.turn) > 0.01 {
            return Err(format!("the bone {} is another one in one model", bone.name).into());
        }
    }
    Ok(other.corners.iter().map(|corner| Shape { position: corner.position.map(|x| x / size), normal: corner.normal }).collect())
}

pub(crate) fn skin(animal: &Animal, bytes: &[u8]) -> Result<Skin, Box<dyn Error>> {
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    let (Some(0x4654_6C67), Some(length)) = (word(0), word(12)) else { return Err("not a GLB file".into()) };
    let json: Value = serde_json::from_slice(bytes.get(20..20 + length).ok_or("too short")?)?;
    let reader = Reader { json: &json, data: bytes.get(28 + length..).ok_or("too short")? };

    // Bones, from the root on.
    let nodes = json["nodes"].as_array().ok_or("no nodes")?;
    let mut parents = vec![None; nodes.len()];
    for (i, node) in nodes.iter().enumerate() {
        for child in node["children"].as_array().into_iter().flatten() {
            parents[child.as_u64().ok_or("a child is not a number")? as usize] = Some(i);
        }
    }
    let list = |value: &Value| -> Vec<f32> { value.as_array().into_iter().flatten().filter_map(|x| Some(x.as_f64()? as f32)).collect() };
    let place = |mut i: usize| {
        let (mut at, mut turn) = (Vec3::ZERO, Quat::IDENTITY);
        loop {
            let q = match list(&nodes[i]["rotation"])[..] {
                [x, y, z, w] => Quat::from_xyzw(x, y, z, w),
                _ => Quat::IDENTITY,
            };
            let p = if let [x, y, z] = list(&nodes[i]["translation"])[..] { Vec3::new(x, y, z) } else { Vec3::ZERO };
            (at, turn) = (p + q * at, q * turn);
            match parents[i] {
                Some(parent) => i = parent,
                None => return (at, turn),
            }
        }
    };
    let mut bones = Vec::new();
    let joints = json["skins"][0]["joints"].as_array().ok_or("no bones")?;
    for joint in joints {
        let i = joint.as_u64().ok_or("a bone is not a number")? as usize;
        let (at, turn) = place(i);
        let name = nodes[i]["name"].as_str().ok_or("a bone has no name")?.to_owned();
        let parent = parents[i].and_then(|parent| joints.iter().position(|joint| joint.as_u64() == Some(parent as u64)));
        let (parent, at) = (parent.map(|parent| parent as u32), turned(at));
        bones.push(Bone {
            name,
            parent,
            at,
            female: at,
            young: at,
            turn: (Quat::from_rotation_y(std::f32::consts::PI) * turn).normalize(),
        });
    }

    let materials = animal.materials.iter().map(|&(_, ours, _)| {
        let [male, female, young] = animal.kinds.map(|(_, kind)| Pictures {
            color: joined(&[kind, ours, "color"]),
            normal: (ours != "eye").then(|| joined(&[kind, ours, "normal"])),
            surface: (ours != "eye").then(|| joined(&[kind, ours, "surface"])),
        });
        Material { male, female, young, roughness: 0.08, pupils: if ours == "eye" { animal.pupils } else { [0.0; 2] } }
    });
    let mut skin = Skin { bones, materials: materials.collect(), ..Default::default() };
    // One part for each material, so there are few draws.
    let mut triangles = vec![Vec::new(); animal.materials.len()];
    for piece in json["meshes"].as_array().into_iter().flatten().flat_map(|mesh| mesh["primitives"].as_array()).flatten() {
        let material = json["materials"][piece["material"].as_u64().unwrap_or(0) as usize]["name"].as_str().unwrap_or_default();
        let which = animal.materials.iter().position(|m| material.ends_with(m.0)).ok_or_else(|| format!("material {material} is new"))?;
        let get = |name: &str| reader.numbers(&piece["attributes"][name]).ok_or_else(|| format!("{name} is missing"));
        let (positions, normals, uvs) = (get("POSITION")?, get("NORMAL")?, get("TEXCOORD_0")?);
        let (joints, weights) = (get("JOINTS_0")?, get("WEIGHTS_0")?);
        let base = skin.corners.len() as u32;
        for i in 0..positions.len() / 3 {
            let v = |from: &[f32]| turned(Vec3::from_slice(&from[i * 3..]));
            let own = &weights[i * 4..i * 4 + 4];
            let sum: f32 = own.iter().sum();
            let mut shares: [u8; 4] = std::array::from_fn(|k| (own[k] / sum * 255.0).round() as u8);
            // Rounding must not make it grow or shrink.
            let left = 255 - shares.iter().map(|&share| i32::from(share)).sum::<i32>();
            let most = (0..4).max_by_key(|&k| shares[k]).unwrap_or(0);
            shares[most] = (i32::from(shares[most]) + left) as u8;
            skin.corners.push(Corner {
                position: v(&positions).to_array(),
                normal: pack_normal(v(&normals)),
                uv: [uvs[i * 2], uvs[i * 2 + 1]],
                bones: std::array::from_fn(|k| if shares[k] == 0 { 0 } else { joints[i * 4 + k] as u8 }),
                weights: shares,
            });
        }
        let indices = reader.numbers(&piece["indices"]).ok_or("no triangles")?;
        triangles[which].extend(indices.iter().map(|&i| base + i as u32));
    }
    for (material, indices) in triangles.into_iter().enumerate() {
        skin.parts.push(Part { material: material as u32, first: skin.indices.len() as u32, count: indices.len() as u32 });
        skin.indices.extend(indices);
    }
    Ok(skin)
}
