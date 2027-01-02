//! Shows where each creature can live: a map for each, and for each region how much of it has
//! good places for a herd.
//!
//! The game chooses a place for each herd by luck when a world begins. This looks at many worlds, and fails if a herd
//! somewhere doesn't find a good one.

use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use defs::Definitions;
use glam::{DVec2, Vec3};
use rayon::prelude::*;
use sim::Land;
use sim::pasture::{Pasture, all, fit};
use world::island::Island;
use world::trunks::Trunks;

use crate::picture;

/// Pixels on each side of a map, and metres on each side of a pixel.
const SIDE: usize = 1024;
const STEP: f64 = 8.0;
/// Pixels on each side of a piece that is good or not.
const BLOCK: usize = 4;
/// So many worlds are looked at.
const WORLDS: u64 = 50;
/// A region has to have room to choose from, and not only a corner that happens to fit.
const ROOM: f32 = 0.03;

pub fn show(assets: &Path, folder: &Path) -> Result<(), Box<dyn Error>> {
    let numbers = Definitions::read(&assets.join("data"))?;
    let island = Arc::new(Island::load(&assets.join("island"))?);
    let trunks = Arc::new(Trunks::new(&island, &world::nature::Nature::new(&numbers)));
    let land = Land { island, trunks };
    let worlds: Vec<Vec<Pasture>> = (0..WORLDS).into_par_iter().map(|luck| all(&land, &numbers, luck)).collect();

    let mut problems = Vec::new();
    println!("{:<10} {:<12} {:>6} {:>12} {:>11}", "region", "creature", "herds", "good places", "worst herd");
    for (number, region) in numbers.regions.iter().enumerate() {
        for (place, resident) in region.residents.iter().enumerate() {
            let creature = &numbers.creatures[resident.creature as usize];
            let habitat = &numbers.habitats[creature.habitat as usize];
            // Points spread evenly over all pieces of the region, in the order of a sunflower.
            let points: Vec<DVec2> = region
                .areas
                .iter()
                .flat_map(|area| {
                    (0..600).map(|i| {
                        let (far, side) = (((f64::from(i) + 0.5) / 600.0).sqrt(), f64::from(i) * 2.399_963);
                        let wide = (area.radius - resident.roam_metres).max(0.0);
                        DVec2::new(area.east, area.south) + DVec2::from_angle(side) * far * wide
                    })
                })
                .collect();
            let good = |at: &&DVec2| fit(&land, habitat, **at, resident.roam_metres) >= numbers.wildlife.good_ground;
            let room = points.par_iter().filter(good).count() as f32 / points.len() as f32;
            let own = |pasture: &&Pasture| (pasture.region, pasture.resident) == (number as u32, place as u32);
            let fits = worlds.iter().flatten().filter(own).map(|own| fit(&land, habitat, own.at, resident.roam_metres));
            let worst = fits.fold(1.0, f32::min);
            let there = worlds.iter().map(|world| world.iter().filter(own).count()).min().unwrap_or(0);
            println!("{number:<10} {:<12} {:>6} {:>11.0}% {:>10.0}%", creature.name, resident.herds, room * 100.0, worst * 100.0);
            let what = format!("{} in region {number}", creature.name);
            if room < ROOM {
                problems.push(format!("{what}: only {:.0}% of its places are good for a herd", room * 100.0));
            }
            if there < resident.herds as usize || worst < numbers.wildlife.good_ground {
                problems.push(format!("{what}: in some world a herd finds no good place"));
            }
        }
    }

    for (number, creature) in numbers.creatures.iter().enumerate() {
        let habitat = &numbers.habitats[creature.habitat as usize];
        let all = || numbers.regions.iter().flat_map(|region| &region.residents).filter(|one| one.creature == number as u32);
        let roams = all().map(|one| one.roam_metres).sum::<f64>() / all().count().max(1) as f64;
        let at = |x: usize, y: usize| (DVec2::new(x as f64, y as f64) + 0.5 - 0.5 * SIDE as f64) * STEP;
        // Coarser than the picture, because a whole pasture counts for each.
        let good: Vec<bool> = (0..(SIDE / BLOCK).pow(2))
            .into_par_iter()
            .map(|i| {
                let p = at(i % (SIDE / BLOCK) * BLOCK + BLOCK / 2, i / (SIDE / BLOCK) * BLOCK + BLOCK / 2);
                fit(&land, habitat, p, roams) >= numbers.wildlife.good_ground
            })
            .collect();
        let mut pixels: Vec<Vec3> = (0..SIDE * SIDE)
            .into_par_iter()
            .map(|i| {
                let p = at(i % SIDE, i / SIDE);
                let (high, water) = land.island.height_and_water(p.x, p.y);
                if water.is_some() {
                    return Vec3::new(0.16, 0.27, 0.36);
                }
                let light = land.island.normal(p.x, p.y).dot(Vec3::new(-0.5, 0.75, -0.43)).clamp(0.2, 1.0);
                let ground = Vec3::splat(0.35 + 0.0006 * high.clamp(0.0, 600.0)) * light;
                if good[i / SIDE / BLOCK * (SIDE / BLOCK) + i % SIDE / BLOCK] {
                    ground.lerp(Vec3::new(0.35, 0.8, 0.25), 0.55)
                } else {
                    ground
                }
            })
            .collect();
        let mut dot = |p: DVec2, wide: i32, color: Vec3| {
            let middle = p / STEP + 0.5 * SIDE as f64;
            for (x, y) in (-wide..=wide).flat_map(|x| (-wide..=wide).map(move |y| (x, y))) {
                let (x, y) = (middle.x as i32 + x, middle.y as i32 + y);
                if (0..SIDE as i32).contains(&x) && (0..SIDE as i32).contains(&y) {
                    pixels[y as usize * SIDE + x as usize] = color;
                }
            }
        };
        let homes = numbers.regions.iter().filter(|region| region.residents.iter().any(|one| one.creature == number as u32));
        for area in homes.flat_map(|region| &region.areas) {
            let edge = (0..2000).map(|i| DVec2::from_angle(f64::from(i) * std::f64::consts::TAU / 2000.0) * area.radius);
            edge.for_each(|off| dot(DVec2::new(area.east, area.south) + off, 0, Vec3::new(1.0, 0.75, 0.2)));
        }
        for own in worlds.iter().flatten() {
            if own.resident(&numbers.regions).is_some_and(|one| one.creature == number as u32) {
                dot(own.at, 1, Vec3::new(1.0, 0.2, 0.15));
            }
        }
        let bytes: Vec<u8> = pixels.iter().flat_map(|color| color.to_array().map(|part| (part * 255.0) as u8)).collect();
        let file = folder.join(&creature.name).with_extension("png");
        picture::write(&file, SIDE, SIDE, 3, &bytes)?;
        println!("{}", file.display());
    }
    println!("Places of the first world, as `tools shots` shows it, in metres to the east and to the south:");
    for (own, one) in worlds[0].iter().filter_map(|own| Some((own, own.resident(&numbers.regions)?))) {
        println!("{:<12} {:>6.0} {:>6.0}", numbers.creatures[one.creature as usize].name, own.at.x, own.at.y);
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n").into()) }
}
