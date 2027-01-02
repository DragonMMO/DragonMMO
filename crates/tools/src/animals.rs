//! Turns the dragon in `art` into the files that the game loads, with what all animals need for that.

use std::error::Error;
use std::fs;
use std::path::Path;

use defs::Definitions;
use glam::{Quat, Vec3};
use looks::body::Tailor;
use looks::{Catalogue, Look, Trait};
use serde::Deserialize;
use serde_json::Value;
use world::model::pack_normal;
use world::skin::{Bone, Corner, Fields, Grain, Material, Move, Named, Part, Pictures, Piece, Shape, Skin, Varied};
use world::texture::Format;

use crate::blocks::{Picture, to_linear};
use crate::simpler;

/// Which files in `art` belong to the dragon, and what they become.
struct Model {
    /// Names of a male, a female and a young one, in the art and in the game.
    kinds: [(&'static str, &'static str); 3],
    /// Name in the art, name in the game, and the side of the textures.
    materials: [(&'static str, &'static str, usize); 5],
    /// Half the width of the pupils of an adult and of a hatchling, in widths of the picture.
    pupils: [f32; 2],
    /// How long the young one in the art is, compared with an adult.
    small: f32,
    /// What makes one look different from the next.
    looks: &'static str,
    /// How many triangles to keep for each greater distance, and how much more to keep where it bends.
    levels: [usize; 4],
    bends: f64,
}

const DRAGON: Model = Model {
    kinds: [("Dragon", "dragon"), ("DragonFemale", "dragon_female"), ("DragonBaby", "dragon_young")],
    materials: [("Body", "body", 2048), ("Head", "head", 2048), ("Wing", "wing", 2048), ("Hard", "hard", 1024), ("Eye", "eye", 512)],
    pupils: [0.036, 0.090],
    // It weighs 5 of 1000 kg.
    small: 0.170_998,
    looks: "DragonLooks.bin",
    levels: [40000, 16000, 6000, 2000],
    bends: 0.1,
};

/// Words with a line between them, without the empty ones.
fn joined(words: &[&str]) -> String {
    words.iter().filter(|word| !word.is_empty()).copied().collect::<Vec<_>>().join("_")
}

/// In the file an animal looks along +z, and in the game along -z.
fn turned(p: Vec3) -> Vec3 {
    Vec3::new(-p.x, p.y, -p.z)
}

/// Without `pictures`, only the shape is new, which is much quicker.
pub fn make(art: &Path, assets: &Path, pictures: bool) -> Result<(), Box<dyn Error>> {
    let (animal, art) = (DRAGON, art.join("dragon"));
    let materials: Vec<Material> = (animal.materials.iter())
        .map(|&(_, ours, _)| {
            let [male, female, young] = animal.kinds.map(|(_, kind)| Pictures {
                color: joined(&[kind, ours, "color"]),
                normal: (ours != "eye").then(|| joined(&[kind, ours, "normal"])),
                surface: (ours != "eye").then(|| joined(&[kind, ours, "surface"])),
            });
            Material { male, female, young, roughness: 0.08, pupils: if ours == "eye" { animal.pupils } else { [0.0; 2] } }
        })
        .collect();
    let read = |kind: (&str, &str)| {
        let names: Vec<&str> = animal.materials.iter().map(|material| material.0).collect();
        skin(&fs::read(art.join(kind.0).with_extension("glb"))?, &names, materials.clone())
    };
    let [male, female, young] = animal.kinds;
    let (mut skin, hers, small) = (read(male)?, read(female)?, read(young)?);
    blend(&mut skin, &hers, &small, animal.small)?;
    let known = skin.corners.len();
    let bytes = fs::read(art.join(animal.looks));
    vary(&mut skin, &bytes.map_err(|error| format!("{}: {error}. art/dragon/build/looks.py makes it", animal.looks))?)?;
    let coat = |(i, &(theirs, ours, _)): (usize, &(&str, &str, usize))| Fields {
        kind: [1, 1, 2, 3, 4][i],
        detail: [male.1, young.1].map(|kind| joined(&[kind, ours, "detail"])),
        places: ["Where", "Fields", "Cells"].map(|what| {
            let file = art.join(format!("textures/T_{}.png", joined(&[male.0, theirs, what])));
            file.exists().then(|| joined(&[male.1, ours, &what.to_lowercase()]))
        }),
    };
    skin.varied.as_mut().ok_or("it does not vary")?.coats = animal.materials.iter().enumerate().map(coat).collect();
    let forms = extremes(&skin, known, &Catalogue::new(&Definitions::read(&assets.join("data"))?))?;
    save(&mut skin, &animal.levels, animal.bends, &forms, &assets.join("models/dragon.skin"))?;
    if !pictures {
        return Ok(());
    }
    for ((theirs, ours, side), kind) in animal.materials.iter().flat_map(|material| animal.kinds.map(|kind| (*material, kind))) {
        // Those that differ in their traits have the skin of a male, and no colours yet.
        if kind != female {
            bake(&art, &joined(&[kind.0, theirs]), side, false, &assets.join("textures"), &joined(&[kind.1, ours]))?;
        }
    }
    Ok(())
}

/// Gives a male the shapes of a female and of a young one, which is as large as `small` in the art.
pub fn blend(skin: &mut Skin, hers: &Skin, small: &Skin, size: f32) -> Result<(), Box<dyn Error>> {
    (skin.female, skin.young) = (shape(skin, hers, 1.0)?, shape(skin, small, size)?);
    for ((bone, female), young) in skin.bones.iter_mut().zip(&hers.bones).zip(&small.bones) {
        (bone.female, bone.young) = (female.at, young.at / size);
    }
    Ok(())
}

/// Adds simpler shapes with so many triangles, and writes the file.
pub fn save(skin: &mut Skin, levels: &[usize], bends: f64, forms: &[Vec<Vec3>], path: &Path) -> Result<(), Box<dyn Error>> {
    let triangles = skin.parts.iter().take(skin.materials.len()).map(|part| part.count / 3).sum::<u32>();
    simpler::add(skin, levels, bends, forms);
    fs::write(path, skin.to_bytes())?;
    println!("{}: {} bones, {} corners, {triangles} triangles", path.display(), skin.bones.len(), skin.corners.len());
    let mut levels = skin.parts.chunks(skin.materials.len());
    let full = levels.next().ok_or("it has no parts")?;
    for level in levels {
        let triangles = level.iter().map(|part| part.count / 3).sum::<u32>();
        println!("  and {triangles} from farther away, {:.3} m off", simpler::off(skin, full, level));
    }
    Ok(())
}

/// Turns the pictures of one material, such as `textures/T_Sheep_Normal.png`, into files for the card.
pub fn bake(art: &Path, theirs: &str, side: usize, colors: bool, to: &Path, ours: &str) -> Result<(), Box<dyn Error>> {
    let picture = |what: &str, format: Format| -> Result<Option<Picture>, Box<dyn Error>> {
        let path = art.join(format!("textures/T_{theirs}_{what}.png"));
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
        ("color", if colors { picture("BaseColor", Format::Color)? } else { None }, Format::Color),
        ("detail", picture("Detail", Format::Data)?, Format::Data),
        ("where", picture("Where", Format::Data)?, Format::Data),
        ("fields", picture("Fields", Format::Data)?, Format::Data),
        ("cells", picture("Cells", Format::Data)?, Format::Data),
        ("normal", picture("Normal", Format::Normal)?, Format::Normal),
        ("surface", surface, Format::Data),
    ] {
        let Some(picture) = picture else { continue };
        let packed = picture.pack(format);
        let path = to.join(format!("{ours}_{what}.tex"));
        fs::write(&path, packed.to_bytes())?;
        println!("{}: {}x{}", path.display(), packed.width, packed.height);
    }
    Ok(())
}

/// The list at the start of the file with shapes. Arrays follow it: their name, kind of numbers, and how many there are.
#[derive(Deserialize)]
struct Listed {
    corners: usize,
    joints: Vec<String>,
    pieces: Vec<Grown>,
    shapes: Vec<ShapeName>,
    arrays: Vec<(String, String, Vec<usize>)>,
}

#[derive(Deserialize)]
struct ShapeName {
    name: String,
    young: f32,
}

#[derive(Deserialize)]
struct Grown {
    kind: String,
    at: f32,
    nth: u32,
    mirror: bool,
    seg: u32,
    rings: u32,
    aspect: f32,
    side: Vec3,
    sunk: f32,
    under: [f32; 2],
    male: Vec<[f32; 4]>,
    female: Vec<[f32; 4]>,
}

/// Adds the shapes and pieces that `art/dragon/build/looks.py` made for a model.
fn vary(skin: &mut Skin, bytes: &[u8]) -> Result<(), Box<dyn Error>> {
    let length = u32::from_le_bytes(bytes.get(..4).ok_or("too short")?.try_into()?) as usize;
    let listed: Listed = serde_json::from_slice(bytes.get(4..4 + length).ok_or("too short")?)?;
    if listed.corners != skin.corners.len() || !listed.joints.iter().eq(skin.bones.iter().map(|bone| &bone.name)) {
        return Err("the shapes belong to another model. Run art/dragon/build/looks.py again".into());
    }
    let mut rest = &bytes[4 + length..];
    let mut arrays = listed.arrays.iter();
    // Every number has four bytes, or one.
    let mut next = |name: &str| -> Result<Vec<u8>, Box<dyn Error>> {
        let (own, kind, size) = arrays.next().ok_or("an array is missing")?;
        let long = size.iter().product::<usize>() * if kind.ends_with('1') { 1 } else { 4 };
        if own != name || rest.len() < long {
            return Err(format!("{own} is where {name} should be").into());
        }
        let (own, more) = rest.split_at(long);
        rest = more;
        Ok(own.to_vec())
    };
    let vectors = |bytes: &[u8]| bytemuck::pod_collect_to_vec::<u8, [f32; 3]>(bytes);
    let mut varied = Varied::default();
    for &[corner, piece, ring, around] in &bytemuck::pod_collect_to_vec::<u8, [u32; 4]>(&next("grain")?) {
        varied.grain.push(Grain { corner, piece: piece.try_into()?, ring: ring.try_into()?, around: around.try_into()? });
    }
    let (at, uv) = (vectors(&next("new_position")?), bytemuck::pod_collect_to_vec::<u8, [f32; 2]>(&next("new_uv")?));
    let (bones, weights) = (next("new_bones")?, bytemuck::pod_collect_to_vec::<u8, [f32; 4]>(&next("new_weights")?));
    let triangles: Vec<u32> = bytemuck::pod_collect_to_vec(&next("new_triangles")?);
    // A hatchling has only a point there, as the others have, so it is where the skin of a hatchling is.
    let skins = |p: Vec3, from: &[Corner]| {
        let far = |(_, corner): &(usize, &Corner)| Vec3::from(corner.position).distance_squared(p);
        from.iter().enumerate().min_by(|a, b| far(a).total_cmp(&far(b))).map_or(0, |(i, _)| i)
    };
    let grown = skin.corners.len();
    let mut last = (Vec3::NAN, 0);
    for (((at, uv), bones), weights) in at.iter().zip(uv).zip(bones.as_chunks::<4>().0).zip(weights) {
        let at = Vec3::from(*at);
        if at != last.0 {
            last = (at, skins(at, &skin.corners[..grown]));
        }
        let (normal, weights) = (skin.corners[last.1].normal, shares(&weights));
        let bones = std::array::from_fn(|k| if weights[k] == 0 { 0 } else { bones[k] });
        skin.corners.push(Corner { position: at.to_array(), normal, uv, bones, weights });
        skin.female.push(skin.female[last.1]);
        skin.young.push(skin.young[last.1]);
    }
    // They are of the same stuff as the horns.
    let hard = skin.parts.iter().position(|part| skin.materials[part.material as usize].male.color.contains("hard")).ok_or("no horns")?;
    let end = skin.parts[hard].first + skin.parts[hard].count;
    skin.indices.splice(end as usize..end as usize, triangles.iter().copied());
    skin.parts[hard].count += triangles.len() as u32;
    skin.parts[hard + 1..].iter_mut().for_each(|part| part.first += triangles.len() as u32);
    for ShapeName { name, young } in listed.shapes {
        let corners: Vec<u32> = bytemuck::pod_collect_to_vec(&next("corners")?);
        let first = varied.moves.len() as u32;
        varied.moves.extend(corners.iter().zip(vectors(&next("moves")?)).map(|(&corner, by)| Move { corner, by }));
        let mut all = |name: &str| Ok::<_, Box<dyn Error>>(vectors(&next(name)?).into_iter().map(Vec3::from).collect());
        varied.shapes.push(Named { name, young, first, count: corners.len() as u32, joints: all("joints")?, anchors: all("anchors")? });
    }
    let piece = |own: Grown| {
        let Grown { kind, at, nth, mirror, seg, rings, aspect, side, sunk, under, male, female } = own;
        Piece { kind, at, nth, mirror, around: seg, rings, aspect, side, sunk, under, male, female }
    };
    varied.pieces = listed.pieces.into_iter().map(piece).collect();
    skin.varied = Some(varied);
    Ok(())
}

/// Dragons that have all there is, so that no simpler shape loses it.
fn extremes(skin: &Skin, known: usize, catalogue: &Catalogue) -> Result<Vec<Vec<Vec3>>, Box<dyn Error>> {
    use Trait::*;
    let tailor = Tailor::new(skin)?;
    let usual = tailor.points(&catalogue.values(&Look::default()), 0.0);
    // Horns that a male doesn't have are inside its skin, so where exactly doesn't matter.
    let far = usual.iter().zip(&skin.corners).take(known).map(|(own, corner)| Vec3::from(own.position).distance(corner.position.into()));
    let mut far: Vec<f32> = far.collect();
    far.sort_by(f32::total_cmp);
    println!("the usual look is at most {:.4} m away from the model, and for 99 % {:.5} m", far[known - 1], far[known * 99 / 100]);
    let spiky = [
        CrestNeck,
        CrestBack,
        CrestTail,
        SecondHorns,
        SideHorns,
        CheekHorns,
        NoseHorn,
        BrowSpikes,
        JawSpikes,
        ChinSpikes,
        Mane,
        ShoulderSpikes,
        Scutes,
        JointSpikes,
        TailThorns,
        TailBarb,
    ];
    let form = |most: &[Trait]| {
        let mut look = Look::default();
        most.iter().for_each(|&which| look.set(which, 210));
        tailor.points(&catalogue.values(&look), 0.0).iter().map(|point| point.position.into()).collect()
    };
    Ok(vec![form(&spiky), form(&[WingLength, WingScallops, WingTears, TailClub, HornCurl, HornLength, Crown, NoseBump, Beak])])
}

/// Weights as bytes that add up to 255.
fn shares(own: &[f32]) -> [u8; 4] {
    let sum: f32 = own.iter().sum();
    let mut shares: [u8; 4] = std::array::from_fn(|k| (own[k] / sum * 255.0).round() as u8);
    // Rounding must not make it grow or shrink.
    let left = 255 - shares.iter().map(|&share| i32::from(share)).sum::<i32>();
    let most = (0..4).max_by_key(|&k| shares[k]).unwrap_or(0);
    shares[most] = (i32::from(shares[most]) + left) as u8;
    shares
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
        [r, g, b, if channels == 4 && format == Format::Data { get(3) } else { 255.0 }]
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
pub(crate) fn pictures(bytes: &[u8], to: &Path, name: &str, side: usize) -> Result<(), Box<dyn Error>> {
    for (what, format) in [("color", Format::Color), ("normal", Format::Normal), ("surface", Format::Data)] {
        let mut picture = decode(image(bytes, what)?, side, format)?;
        if what == "surface" {
            // Red holds nothing in these files, and nothing on an animal is metal.
            picture.pixels.iter_mut().for_each(|pixel| (pixel[0], pixel[2]) = (255.0, 0.0));
        }
        let packed = picture.pack(format);
        let path = to.join(format!("{name}_{what}.tex"));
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

/// Reads a model. `names` are the ends of the names of its materials in the file, for each of `materials`.
pub(crate) fn skin(bytes: &[u8], names: &[&str], materials: Vec<Material>) -> Result<Skin, Box<dyn Error>> {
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

    let mut skin = Skin { bones, materials, ..Default::default() };
    // One part for each material, so there are few draws.
    let mut triangles = vec![Vec::new(); names.len()];
    for piece in json["meshes"].as_array().into_iter().flatten().flat_map(|mesh| mesh["primitives"].as_array()).flatten() {
        let material = json["materials"][piece["material"].as_u64().unwrap_or(0) as usize]["name"].as_str().unwrap_or_default();
        let which = names.iter().position(|name| material.ends_with(name)).ok_or_else(|| format!("material {material} is new"))?;
        let get = |name: &str| reader.numbers(&piece["attributes"][name]).ok_or_else(|| format!("{name} is missing"));
        let (positions, normals, uvs) = (get("POSITION")?, get("NORMAL")?, get("TEXCOORD_0")?);
        let (joints, weights) = (get("JOINTS_0")?, get("WEIGHTS_0")?);
        let base = skin.corners.len() as u32;
        for i in 0..positions.len() / 3 {
            let v = |from: &[f32]| turned(Vec3::from_slice(&from[i * 3..]));
            let shares = shares(&weights[i * 4..i * 4 + 4]);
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
