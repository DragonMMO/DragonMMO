//! Turns the model of a creature in `art` into the files that the game loads, which are in `assets/creatures`.
//!
//! Beside the model is a recipe, `art/<name>/model.json`. So a new animal needs no code here.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use defs::{Creature, Definitions, FormName};
use glam::{Affine3A, Quat, Vec3};
use rig::hoofed::Rig;
use serde::Deserialize;
use world::model::{pack_normal, unpack_normal};
use world::skin::{Material, Pictures, Skin};

use crate::animals::{bake, blend, pictures, save, skin, stack};

/// From the nose to the tail of an animal of size 1, in metres.
const LONG: f32 = 1.3;
/// From the shoulder or the hip down.
const LEGS: [[&str; 4]; 2] = [["upperarm", "forearm", "hand", "hoof_f"], ["thigh", "shin", "foot", "hoof_h"]];

/// How files of an artist become a creature.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Recipe {
    /// The GLB files of each form, or of `All` for a fish. After the first one come simpler shapes of it for greater
    /// distances, if there are some.
    pub shapes: BTreeMap<String, Vec<String>>,
    /// Pixels on each side of the pictures. Those are in `textures`, or inside the models.
    pub side: usize,
    /// How many triangles to keep for each greater distance, if no simpler shapes come with it.
    #[serde(default)]
    pub simpler: Vec<usize>,
    /// What the rig calls each bone, if the file calls them something else.
    #[serde(default)]
    pub bones: BTreeMap<String, String>,
    /// It stands with one foot ahead of the other, and has another size. So it gets an even stance and the size in the data.
    #[serde(default)]
    even_stance: bool,
}

impl Recipe {
    /// From the folder of the model.
    fn read(art: &Path) -> Result<Self, Box<dyn Error>> {
        let file = art.join("model.json");
        let text = fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        Ok(serde_json::from_slice(&text).map_err(|error| format!("{}: {error}", file.display()))?)
    }

    /// Gives the bones of a model the names that the rig looks for.
    pub fn rename(&self, skin: &mut Skin) -> Result<(), String> {
        for bone in skin.bones.iter_mut().filter(|_| !self.bones.is_empty()) {
            bone.name = self.bones.get(&bone.name).ok_or_else(|| format!("the recipe doesn't know the bone {}", bone.name))?.clone();
        }
        Ok(())
    }
}

/// The folder that the files of a creature go to, without what an older model left there.
pub fn cleared(to: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(to)?;
    for old in fs::read_dir(to)? {
        let old = old?.path();
        if old.extension().is_some_and(|end| end == "tex" || end == "skin") {
            fs::remove_file(old)?;
        }
    }
    Ok(())
}

/// In the order of the shapes in a skin.
const FORMS: [(FormName, &str); 3] = [(FormName::Male, "male"), (FormName::Female, "female"), (FormName::Young, "young")];

pub fn make(name: &str, art: &Path, assets: &Path) -> Result<(), Box<dyn Error>> {
    let Definitions { creatures: all, fish, .. } = Definitions::read(&assets.join("data"))?;
    let art = art.join(name);
    if let Some(fish) = fish.iter().find(|fish| fish.name == name) {
        return crate::fish::make(fish, &art, &Recipe::read(&art)?, assets);
    }
    let known = all.iter().map(|creature| &creature.name).chain(fish.iter().map(|fish| &fish.name));
    let known = known.map(String::as_str).collect::<Vec<_>>().join(", ");
    let creature = all.iter().find(|creature| creature.name == name);
    let creature = creature.ok_or_else(|| format!("there is no creature {name} in ontology/data/creatures, only {known}"))?;
    let recipe = Recipe::read(&art)?;
    let files = |form: FormName| recipe.shapes.get(&format!("{form:?}"));
    for (form, _) in FORMS {
        if creature.forms.iter().any(|own| own.form == form) != files(form).is_some() {
            return Err(format!("the recipe and the data of the {name} don't have the same forms: {form:?}").into());
        }
    }
    // A form that it doesn't have looks like the first one.
    let first = creature.forms[0].form;
    let like = FORMS.map(|(form, own)| if files(form).is_some() { own } else { FORMS[first as usize].1 });
    let [male, female, young] = like.map(|own| Pictures {
        color: format!("{own}_color"),
        normal: Some(format!("{own}_normal")),
        surface: Some(format!("{own}_surface")),
    });
    let material = Material { male, female, young, roughness: 0.08, pupils: [0.0; 2] };
    let glb = |file: &String| fs::read(art.join(file).with_extension("glb")).map_err(|error| format!("{file}.glb: {error}"));
    let read = |form: FormName| -> Result<Skin, Box<dyn Error>> {
        let (mut whole, mut stance) = (Skin::default(), None);
        for file in files(form).into_iter().flatten() {
            let mut level = skin(&glb(file)?, &[""], vec![material.clone()])?;
            recipe.rename(&mut level)?;
            if recipe.even_stance {
                // Simpler shapes stand like the full one, to the millimetre.
                if stance.is_none() {
                    stance = Some(Stance::new(&level, LONG * creature.form(form).size)?);
                }
                stance.as_ref().ok_or("no stance")?.take(&mut level);
            }
            println!("{file}: {} triangles", level.indices.len() / 3);
            stack(&mut whole, level).map_err(|why| format!("{file}: {why}"))?;
        }
        Ok(whole)
    };
    let mut whole = read(first)?;
    let other = |form: FormName| if files(form).is_some() && form != first { read(form).map(Some) } else { Ok(None) };
    let (hers, small) = (other(FormName::Female)?, other(FormName::Young)?);
    let own = whole.clone();
    let scale = if small.is_some() { creature.scale(FormName::Young) } else { 1.0 };
    blend(&mut whole, hers.as_ref().unwrap_or(&own), small.as_ref().unwrap_or(&own), scale)?;

    let to = creature.folder(assets);
    cleared(&to)?;
    save(&mut whole, &recipe.simpler, 0.0, &[], &to.join("model.skin"))?;
    // This says which bone is missing, if one is.
    Rig::new(&whole, creature)?;
    for (form, own) in FORMS {
        let Some(file) = files(form).and_then(|files| files.first()) else { continue };
        if art.join("textures").is_dir() {
            bake(&art, file, recipe.side, true, &to, own)?;
        } else {
            pictures(&glb(file)?, &to, own, recipe.side)?;
        }
    }
    measure(&whole, creature);
    Ok(())
}

/// Says how high and how thick the trunk of each form is, next to what its data says.
fn measure(skin: &Skin, creature: &Creature) {
    let trunk: Vec<usize> = (0..skin.bones.len()).filter(|&i| ["spine_01", "spine_02"].contains(&&*skin.bones[i].name)).collect();
    for form in &creature.forms {
        let shape = |i: usize| match form.form {
            FormName::Male => skin.corners[i].position,
            FormName::Female => skin.female[i].position,
            FormName::Young => skin.young[i].position,
        };
        let on =
            (0..skin.female.len()).filter(|&i| trunk.contains(&usize::from(skin.corners[i].bones[0])) && skin.corners[i].weights[0] > 127);
        let high: Vec<f32> = on.map(|i| shape(i)[1] * creature.scale(form.form)).collect();
        let (low, top) = (high.iter().copied().fold(f32::MAX, f32::min), high.iter().copied().fold(f32::MIN, f32::max));
        println!(
            "{:?}: its trunk is from {low:.3} to {top:.3} m high, so about toMiddle {:.2} and toSkin {:.2}. The data says {} and {}",
            form.form,
            (low + top) / 2.0,
            (top - low) / 2.0,
            form.to_middle,
            form.to_skin
        );
    }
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
    /// `size` is how long it will be.
    fn new(skin: &Skin, size: f32) -> Result<Self, Box<dyn Error>> {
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
        Ok(Self { moves, rest, scale: size / long, middle })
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
