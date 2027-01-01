//! Turns the deer in `art/deer` into the files that the game loads. Its simpler shapes come with it. Its bones only have
//! numbers, and it stands with one foot ahead of the other, so it gets the names and the even stance of a sheep here.

use std::error::Error;
use std::fs;
use std::path::Path;

use glam::{Affine3A, Quat, Vec3};
use protocol::sheep::DEER as SIZE;
use world::model::{pack_normal, unpack_normal};
use world::skin::{Shape, Skin};

use crate::animals::{Animal, pictures, skin, stack};

/// The full model, and what stands in for it farther away.
const LEVELS: [&str; 4] = ["hookhorn_deer_lod0", "hookhorn_deer_lod1", "hookhorn_deer_lod2", "hookhorn_deer_lod3"];
const SIDE: usize = 1024;
/// From the nose to the tail of an adult sheep, in metres.
const SHEEP: f32 = 1.3;

pub const DEER: Animal = Animal {
    name: "deer",
    // There is one model for all of them.
    kinds: [("", "deer"); 3],
    materials: &[("", "", SIDE)],
    pupils: [0.0; 2],
    small: 1.0,
    looks: None,
    levels: &[],
    bends: 0.0,
};

/// What the bones are called in the file, and what the rig looks for.
const NAMES: [(&str, &str); 39] = [
    ("Bone_000", "pelvis"),
    ("Bone_004", "spine_01"),
    ("Bone_003", "spine_01b"),
    ("Bone_002", "spine_02"),
    ("Bone_001", "spine_03"),
    ("Bone_023", "neck_01"),
    ("Bone_022", "neck_02"),
    ("Bone_021", "neck_02b"),
    ("Bone_020", "neck_03"),
    ("Bone_019", "head"),
    ("Bone_036", "ear.R"),
    ("Bone_037", "ear.L"),
    ("Bone_038", "jaw"),
    ("Bone_028", "clavicle.R"),
    ("Bone_027", "upperarm.R"),
    ("Bone_026", "forearm.R"),
    ("Bone_025", "hand.R"),
    ("Bone_024", "hoof_f.R"),
    ("Bone_033", "clavicle.L"),
    ("Bone_032", "upperarm.L"),
    ("Bone_031", "forearm.L"),
    ("Bone_030", "hand.L"),
    ("Bone_029", "hoof_f.L"),
    ("Bone_034", "withers.R"),
    ("Bone_035", "withers.L"),
    ("Bone_010", "tail_01"),
    ("Bone_009", "tail_02"),
    ("Bone_008", "tail_03"),
    ("Bone_007", "tail_04"),
    ("Bone_006", "tail_05"),
    ("Bone_005", "tail_06"),
    ("Bone_014", "thigh.L"),
    ("Bone_013", "shin.L"),
    ("Bone_012", "foot.L"),
    ("Bone_011", "hoof_h.L"),
    ("Bone_018", "thigh.R"),
    ("Bone_017", "shin.R"),
    ("Bone_016", "foot.R"),
    ("Bone_015", "hoof_h.R"),
];
/// From the shoulder or the hip down.
const LEGS: [[&str; 4]; 2] = [["upperarm", "forearm", "hand", "hoof_f"], ["thigh", "shin", "foot", "hoof_h"]];

pub fn make(art: &Path, assets: &Path) -> Result<(), Box<dyn Error>> {
    let read = |name: &str| fs::read(art.join("deer").join(name).with_extension("glb"));
    let mut whole = Skin::default();
    let mut stance = None;
    for name in LEVELS {
        let mut level = skin(&DEER, &read(name)?)?;
        for bone in &mut level.bones {
            let known = NAMES.iter().find(|(theirs, _)| *theirs == bone.name).ok_or_else(|| format!("the bone {} is new", bone.name))?;
            bone.name = known.1.into();
        }
        // Simpler shapes stand like the full one, to the millimetre.
        if stance.is_none() {
            stance = Some(Stance::new(&level)?);
        }
        stance.as_ref().ok_or("no stance")?.take(&mut level);
        println!("{name}: {} triangles", level.indices.len() / 3);
        stack(&mut whole, level).map_err(|why| format!("{name}: {why}"))?;
    }
    whole.female = whole.corners.iter().map(|corner| Shape { position: corner.position, normal: corner.normal }).collect();
    whole.young = whole.female.clone();
    let path = assets.join("models/deer.skin");
    fs::write(&path, whole.to_bytes())?;
    println!("{}: {} bones, {} corners", path.display(), whole.bones.len(), whole.corners.len());
    pictures(&read(LEVELS[0])?, assets, "deer", SIDE)
}

/// How each bone has to move for an even stance, and the way from there to the size and the place in the game.
struct Stance {
    moves: Vec<Affine3A>,
    rest: Vec<Vec3>,
    scale: f32,
    /// Between its feet, on the ground.
    middle: Vec3,
}

impl Stance {
    fn new(skin: &Skin) -> Result<Self, Box<dyn Error>> {
        let find = |name: &str| skin.bones.iter().position(|bone| bone.name == name).ok_or_else(|| format!("the bone {name} is missing"));
        let mut rest: Vec<Vec3> = skin.bones.iter().map(|bone| bone.at).collect();
        let mut moves = vec![Affine3A::IDENTITY; rest.len()];
        let mut feet = Vec::new();
        for leg in LEGS {
            let mut sides = [[0; 4]; 2];
            for (side, bones) in [".R", ".L"].into_iter().zip(&mut sides) {
                for (part, bone) in leg.into_iter().zip(bones) {
                    *bone = find(&format!("{part}{side}"))?;
                }
            }
            // Each joint goes to the middle between where it is on the right and on the left.
            let even: [Vec3; 4] = std::array::from_fn(|k| {
                let [right, left] = sides.map(|bones| skin.bones[bones[k]].at);
                (right + left * Vec3::new(-1.0, 1.0, 1.0)) / 2.0
            });
            for (bones, side) in sides.into_iter().zip([1.0, -1.0]) {
                let mut now = even.map(|at| at * Vec3::new(side, 1.0, 1.0));
                let old = bones.map(|bone| skin.bones[bone].at);
                // Both soles are flat on the ground.
                now[3].y = old[3].y - sole(skin, bones[3]);
                for k in 0..4 {
                    // Hooves already stand flat, so they only move.
                    let turn = if k < 3 {
                        Quat::from_rotation_arc((old[k + 1] - old[k]).normalize(), (now[k + 1] - now[k]).normalize())
                    } else {
                        Quat::IDENTITY
                    };
                    moves[bones[k]] = Affine3A::from_translation(now[k]) * Affine3A::from_quat(turn) * Affine3A::from_translation(-old[k]);
                    rest[bones[k]] = now[k];
                }
            }
            feet.push(even[3].z);
        }
        let along = skin.corners.iter().map(|corner| corner.position[2]);
        let long = along.clone().fold(f32::MIN, f32::max) - along.fold(f32::MAX, f32::min);
        let middle = Vec3::Z * (feet.iter().sum::<f32>() / feet.len() as f32);
        Ok(Self { moves, rest, scale: SHEEP * SIZE / long, middle })
    }

    fn take(&self, skin: &mut Skin) {
        for corner in &mut skin.corners {
            let (at, normal) = (Vec3::from(corner.position), unpack_normal(corner.normal));
            let (mut there, mut way) = (Vec3::ZERO, Vec3::ZERO);
            for (bone, weight) in corner.bones.iter().zip(corner.weights) {
                let (own, share) = (&self.moves[usize::from(*bone)], f32::from(weight) / 255.0);
                there += own.transform_point3(at) * share;
                way += own.transform_vector3(normal) * share;
            }
            corner.position = ((there - self.middle) * self.scale).to_array();
            corner.normal = pack_normal(way.normalize_or(normal));
        }
        for (bone, rest) in skin.bones.iter_mut().zip(&self.rest) {
            bone.at = (*rest - self.middle) * self.scale;
            (bone.female, bone.young) = (bone.at, bone.at);
        }
    }
}

/// How high the lowest point of a hoof is.
fn sole(skin: &Skin, hoof: usize) -> f32 {
    let own = skin.corners.iter().filter(|corner| usize::from(corner.bones[0]) == hoof && corner.weights[0] > 127);
    own.map(|corner| corner.position[1]).fold(f32::MAX, f32::min)
}
