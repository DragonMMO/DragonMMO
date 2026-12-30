//! Lists the models and textures, and fails on damaged files or missing textures.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use rayon::prelude::*;
use world::model::Model;
use world::nature::Nature;
use world::texture::Packed;

pub fn check() -> io::Result<()> {
    let nature: Nature = world::read_text("assets/data/nature.ron")?;
    let objects = nature.objects.iter().map(|kind| &kind.model);
    let names: Vec<&String> = objects.chain(nature.plants.iter().map(|plant| &plant.model)).collect();
    let models: Vec<Model> =
        (names.par_iter()).map(|name| Model::load(Path::new("assets/models").join(format!("{name}.model")))).collect::<io::Result<_>>()?;
    let mut textures = BTreeSet::new();
    println!("{:<22}{:>9}{:>10}  triangles per level of the first variant", "model", "variants", "vertices");
    for (name, model) in names.iter().zip(&models) {
        let vertices: usize = model.meshes.iter().flat_map(|m| &m.parts).map(|p| p.vertices.len()).sum();
        let levels = model.variants.first().map_or(&[][..], |variant| &variant.levels);
        let triangles: Vec<String> = levels.iter().map(|l| format!("{}/{}", model.triangles(l), l.pieces.len())).collect();
        println!("{name:<22}{:>9}{vertices:>10}  {}", model.variants.len(), triangles.join(" "));
        for m in &model.materials {
            println!(
                "    {:?} tint {:.2?} rough {:.2} through {:.2} {:?} {:?} {:?} {:?}",
                m.kind,
                m.tint.to_array(),
                m.roughness,
                m.transmission,
                m.color,
                m.normal,
                m.surface,
                m.mask
            );
            textures.extend([&m.color, &m.normal, &m.surface, &m.mask].into_iter().flatten().cloned());
        }
    }
    for name in textures {
        let path = Path::new("assets/textures").join(&name).with_extension("tex");
        let packed = Packed::load(&path)?;
        println!("{name:<40}{:?} {}x{}", packed.format, packed.width, packed.height);
    }
    Ok(())
}
