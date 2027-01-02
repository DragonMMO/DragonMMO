//! Models with bones: the dragon, the animals, the deer and the trout. Commands with their names in `tools` make the files. They
//! start with a short description, and raw arrays follow.
//!
//! x is to its right, y up and z to its back, in metres for an adult.
//!
//! They hold the shapes of an adult male, of an adult female, and of a young one, which is scaled up to
//! the size of an adult. All have the same corners and bones, so every age between them is a blend.
//!
//! Some also say how one animal can differ from the next, see [`Varied`].

use std::fs;
use std::io;
use std::path::Path;

use bytemuck::{Pod, Zeroable};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

const SIGNATURE: [u8; 8] = *b"DRSKIN\0\x03";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bone {
    pub name: String,
    /// Parents come before their children.
    pub parent: Option<u32>,
    /// Where it starts while the model is at rest.
    pub at: Vec3,
    /// The same for a female and for a hatchling.
    pub female: Vec3,
    pub young: Vec3,
    /// Its y axis runs along the bone.
    pub turn: Quat,
}

/// Textures are file names in the folder of textures.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pictures {
    pub color: String,
    pub normal: Option<String>,
    /// Occlusion in red, roughness in green, and light that shines through in blue.
    pub surface: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub male: Pictures,
    pub female: Pictures,
    pub young: Pictures,
    /// Where there is no texture for it.
    pub roughness: f32,
    /// Half the width of the pupil in the picture of an adult's eye and of a hatchling's. 0 for
    /// everything else.
    pub pupils: [f32; 2],
}

/// Indices that share a material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub material: u32,
    pub first: u32,
    pub count: u32,
}

/// As the graphics card reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Corner {
    pub position: [f32; 3],
    /// See [`crate::model::unpack_normal`].
    pub normal: [i16; 2],
    pub uv: [f32; 2],
    pub bones: [u8; 4],
    /// They add up to 255.
    pub weights: [u8; 4],
}

/// How a corner of a female or a hatchling differs from that of a male.
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Shape {
    pub position: [f32; 3],
    pub normal: [i16; 2],
}

/// How animals of one kind can differ: shapes that move the corners, and pieces that grow in many forms. The crate `looks`
/// makes a body of these.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Varied {
    pub shapes: Vec<Named>,
    pub pieces: Vec<Piece>,
    /// For each material the names of its textures without colours, see `art/dragon/build/coat.py`.
    pub coats: Vec<Fields>,
    #[serde(skip)]
    pub moves: Vec<Move>,
    #[serde(skip)]
    pub grain: Vec<Grain>,
}

/// Textures that say where on a dragon something is. Its traits give that a colour.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fields {
    /// 1 for skin, 2 for wings, 3 for horn and 4 for eyes.
    pub kind: u32,
    /// Light and dark of scales, on an adult and on a hatchling.
    pub detail: [String; 2],
    /// Where it is, noises, and cells, as far as it has them.
    pub places: [Option<String>; 3],
}

/// A shape with a name. Any shapes can be added up, each as much as one likes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    /// How much of it a hatchling has already.
    pub young: f32,
    /// Its own part of [`Varied::moves`].
    pub first: u32,
    pub count: u32,
    /// How far each bone and each piece moves.
    pub joints: Vec<Vec3>,
    pub anchors: Vec<Vec3>,
}

/// A horn, a spine or something else that grows out of the skin: a tube around a line from its root to its tip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    /// Pieces of a kind grow in the same way.
    pub kind: String,
    /// Where on the body it is, such as the row on the trunk for a spine, and its number among those of its kind.
    pub at: f32,
    pub nth: u32,
    /// Its line is that of the left one, and it is the one on the right.
    pub mirror: bool,
    /// Corners around it, and steps along it.
    pub around: u32,
    pub rings: u32,
    /// How thick it is along `side`, compared with the other way.
    pub aspect: f32,
    pub side: Vec3,
    /// Metres that its rim lies deeper in the skin.
    pub sunk: f32,
    /// Half the width and the height of the body below it, if that matters.
    pub under: [f32; 2],
    /// Points on its line and how thick it is there, on a male and on a female.
    pub male: Vec<[f32; 4]>,
    pub female: Vec<[f32; 4]>,
}

/// How far a shape moves a corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Move {
    pub corner: u32,
    pub by: [f32; 3],
}

/// The place of a corner on a piece.
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Grain {
    pub corner: u32,
    pub piece: u16,
    pub ring: u8,
    pub around: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skin {
    pub bones: Vec<Bone>,
    pub materials: Vec<Material>,
    /// One for each material, and then the same again for each simpler shape for greater distances.
    pub parts: Vec<Part>,
    pub corners: Vec<Corner>,
    /// One for each corner.
    pub female: Vec<Shape>,
    pub young: Vec<Shape>,
    pub indices: Vec<u32>,
    /// Nothing for animals that all look alike.
    pub varied: Option<Varied>,
}

#[derive(Serialize, Deserialize)]
struct Header {
    bones: Vec<Bone>,
    materials: Vec<Material>,
    parts: Vec<Part>,
    corners: u32,
    indices: u32,
}

fn damaged(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

impl Skin {
    pub fn load(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref();
        let named = |error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", path.display()));
        Self::read(&fs::read(path).map_err(named)?).map_err(named)
    }

    fn read(bytes: &[u8]) -> io::Result<Self> {
        let rest = bytes.strip_prefix(&SIGNATURE).ok_or_else(|| damaged("not a model with bones"))?;
        let (header, rest) = postcard::take_from_bytes::<Header>(rest).map_err(|error| damaged(&error.to_string()))?;
        let (split, shape) = (header.corners as usize * size_of::<Corner>(), header.corners as usize * size_of::<Shape>());
        let whole = split + 2 * shape + header.indices as usize * 4;
        if rest.len() < whole {
            return Err(damaged("its parts do not add up"));
        }
        let (rest, more) = rest.split_at(whole);
        let varied = if more.is_empty() { None } else { Some(Varied::read(more, header.corners, header.bones.len())?) };
        let (corners, rest) = rest.split_at(split);
        let (female, rest) = rest.split_at(shape);
        let (young, indices) = rest.split_at(shape);
        let skin = Self {
            bones: header.bones,
            materials: header.materials,
            parts: header.parts,
            corners: bytemuck::pod_collect_to_vec(corners),
            female: bytemuck::pod_collect_to_vec(female),
            young: bytemuck::pod_collect_to_vec(young),
            indices: bytemuck::pod_collect_to_vec(indices),
            varied,
        };
        let wrong = skin.indices.iter().any(|&i| i >= header.corners)
            || skin.corners.iter().flat_map(|corner| corner.bones).any(|bone| usize::from(bone) >= skin.bones.len())
            || skin.bones.iter().zip(0..).any(|(bone, i)| bone.parent.is_some_and(|parent| parent >= i))
            || skin.parts.iter().any(|part| {
                part.material as usize >= skin.materials.len() || u64::from(part.first) + u64::from(part.count) > u64::from(header.indices)
            });
        if wrong { Err(damaged("an index is out of range")) } else { Ok(skin) }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let header = Header {
            bones: self.bones.clone(),
            materials: self.materials.clone(),
            parts: self.parts.clone(),
            corners: self.corners.len() as u32,
            indices: self.indices.len() as u32,
        };
        let mut bytes = SIGNATURE.to_vec();
        bytes.extend(postcard::to_stdvec(&header).expect("plain numbers and names"));
        bytes.extend_from_slice(bytemuck::cast_slice(&self.corners));
        bytes.extend_from_slice(bytemuck::cast_slice(&self.female));
        bytes.extend_from_slice(bytemuck::cast_slice(&self.young));
        bytes.extend_from_slice(bytemuck::cast_slice(&self.indices));
        if let Some(varied) = &self.varied {
            bytes.extend(
                postcard::to_stdvec(&(varied, varied.moves.len() as u32, varied.grain.len() as u32)).expect("plain numbers and names"),
            );
            bytes.extend_from_slice(bytemuck::cast_slice(&varied.moves));
            bytes.extend_from_slice(bytemuck::cast_slice(&varied.grain));
        }
        bytes
    }
}

impl Varied {
    /// It follows the rest of the model, so models without it stay as they are.
    fn read(bytes: &[u8], corners: u32, bones: usize) -> io::Result<Self> {
        let about = postcard::take_from_bytes::<(Self, u32, u32)>(bytes);
        let ((mut varied, moves, grain), rest) = about.map_err(|error| damaged(&error.to_string()))?;
        let split = moves as usize * size_of::<Move>();
        if rest.len() != split + grain as usize * size_of::<Grain>() {
            return Err(damaged("its shapes do not add up"));
        }
        varied.moves = bytemuck::pod_collect_to_vec(&rest[..split]);
        varied.grain = bytemuck::pod_collect_to_vec(&rest[split..]);
        let pieces = varied.pieces.len();
        let wrong = varied.moves.iter().any(|by| by.corner >= corners)
            || varied.grain.iter().any(|grain| {
                let piece = varied.pieces.get(usize::from(grain.piece));
                grain.corner >= corners
                    || piece.is_none_or(|piece| u32::from(grain.ring) > piece.rings || u32::from(grain.around) >= piece.around)
            })
            || varied.pieces.iter().any(|piece| piece.male.len() < 2 || piece.male.len() != piece.female.len() || piece.rings == 0)
            || varied.shapes.iter().any(|shape| {
                shape.joints.len() != bones
                    || shape.anchors.len() != pieces
                    || u64::from(shape.first) + u64::from(shape.count) > u64::from(moves)
            });
        if wrong { Err(damaged("a shape is out of range")) } else { Ok(varied) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_survives_as_bytes_and_damage_is_noticed() {
        let mut skin = Skin {
            bones: vec![Bone { name: "tail".into(), parent: None, at: Vec3::Z, female: Vec3::X, young: Vec3::Y, turn: Quat::IDENTITY }],
            materials: vec![Material { male: Pictures { color: "green".into(), ..Default::default() }, ..Default::default() }],
            parts: vec![Part { material: 0, first: 0, count: 3 }],
            corners: vec![Corner { weights: [255, 0, 0, 0], ..Default::default() }; 3],
            female: vec![Shape { position: [6.0, 7.0, 8.0], normal: [9, 10] }; 3],
            young: vec![Shape { position: [1.0, 2.0, 3.0], normal: [4, 5] }; 3],
            indices: vec![0, 1, 2],
            varied: None,
        };
        let bytes = skin.to_bytes();
        assert_eq!(Skin::read(&bytes).unwrap(), skin);
        assert!(Skin::read(&bytes[..bytes.len() - 1]).is_err());
        let line = vec![[0.0; 4], [0.0, 1.0, 0.0, 0.1]];
        let piece = Piece {
            kind: "horn".into(),
            at: 2.0,
            nth: 1,
            mirror: true,
            around: 3,
            rings: 1,
            aspect: 1.0,
            side: Vec3::X,
            sunk: 0.1,
            under: [0.2, 0.3],
            male: line.clone(),
            female: line,
        };
        let shape = Named { name: "long".into(), young: 0.5, first: 0, count: 1, joints: vec![Vec3::Y], anchors: vec![Vec3::Z] };
        skin.varied = Some(Varied {
            shapes: vec![shape],
            pieces: vec![piece],
            coats: vec![Fields { kind: 1, detail: ["a".into(), "b".into()], places: [Some("c".into()), None, None] }],
            moves: vec![Move { corner: 2, by: [1.0, 2.0, 3.0] }],
            grain: vec![Grain { corner: 1, piece: 0, ring: 1, around: 2 }],
        });
        let bytes = skin.to_bytes();
        assert_eq!(Skin::read(&bytes).unwrap(), skin);
        assert!(Skin::read(&bytes[..bytes.len() - 1]).is_err());
        skin.varied.as_mut().unwrap().grain[0].ring = 2;
        assert!(Skin::read(&skin.to_bytes()).is_err());
        skin.varied = None;
        skin.corners[1].bones[2] = 1;
        assert!(Skin::read(&skin.to_bytes()).is_err());
        skin.corners[1].bones[2] = 0;
        skin.bones[0].parent = Some(0);
        assert!(Skin::read(&skin.to_bytes()).is_err());
    }
}
