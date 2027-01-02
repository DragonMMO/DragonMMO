//! Shows where each creature can live: a map for each, and for each region how many herds or shoals begin there, and how
//! many there would be room for, side by side.
//!
//! The game decides all that by luck when a world begins. This looks at many worlds, and fails if a creature never
//! lives in one of its regions, or has hardly any room there.

use std::collections::BTreeSet;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use defs::{Area, Definitions};
use glam::{DVec2, Vec3};
use rayon::prelude::*;
use sim::Land;
use sim::pasture::{Homes, fit, swims};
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
/// A region has to have room for so many side by side, or it would be the same place in every world.
const ROOM: usize = 4;

/// A creature or a fish in a region.
struct Resident<'a> {
    name: &'a str,
    fish: bool,
    /// The place of the region in its list.
    region: usize,
    /// The number of the creature or of the fish.
    number: u32,
    density: f32,
    roams: f64,
    /// How good a place is.
    likes: Box<dyn Fn(DVec2) -> f32 + Sync + 'a>,
}

fn residents<'a>(numbers: &'a Definitions, land: &'a Land) -> Vec<Resident<'a>> {
    let mut all = Vec::new();
    for (region, own) in numbers.regions.iter().enumerate() {
        all.extend(own.residents.iter().map(|one| {
            let creature = &numbers.creatures[one.creature as usize];
            let (roams, habitat) = (creature.roam_metres, &numbers.habitats[creature.habitat as usize]);
            let likes = Box::new(move |at| fit(land, habitat, at, roams));
            Resident { name: &creature.name, fish: false, region, number: one.creature, density: one.density, roams, likes }
        }));
        all.extend(own.fish.iter().map(|one| {
            let fish = &numbers.fish[one.fish as usize];
            let (roams, water) = (fish.roam_metres, &numbers.fish_waters[fish.likes_water as usize]);
            let likes = Box::new(move |at| swims(&land.island, water, at, roams));
            Resident { name: &fish.name, fish: true, region, number: one.fish, density: one.density, roams, likes }
        }));
    }
    all
}

pub fn show(assets: &Path, folder: &Path) -> Result<(), Box<dyn Error>> {
    let numbers = Definitions::read(&assets.join("data"))?;
    let island = Arc::new(Island::load(&assets.join("island"))?);
    let trunks = Arc::new(Trunks::new(&island, &world::nature::Nature::new(&numbers)));
    let land = Land { island, trunks };
    let worlds: Vec<Homes> = (0..WORLDS).into_par_iter().map(|luck| Homes::find(&land, &numbers, luck)).collect();
    let least = numbers.wildlife.good_ground;
    let homes = residents(&numbers, &land);
    let own = |home: &Resident, world: &Homes| -> Vec<DVec2> {
        let here = |region: Option<u32>, number: u32| (region, number) == (Some(home.region as u32), home.number);
        if home.fish {
            world.shoals.iter().filter(|one| here(one.region, one.fish)).map(|one| one.at).collect()
        } else {
            world.herds.iter().filter(|one| here(one.region, one.creature)).map(|one| one.at).collect()
        }
    };

    let mut problems = Vec::new();
    println!("{:<7} {:<12} {:<10} {:>9} {:>8} {:>9}", "region", "creature", "density", "herds", "average", "room for");
    for home in &homes {
        // Points spread evenly over all pieces of the region, in the order of a sunflower.
        let spread = |area: &Area| {
            let (middle, wide) = (DVec2::new(area.east, area.south), (area.radius - home.roams).max(0.0));
            (0..4000).map(move |i| {
                let (far, side) = (((f64::from(i) + 0.5) / 4000.0).sqrt(), f64::from(i) * 2.399_963);
                middle + DVec2::from_angle(side) * far * wide
            })
        };
        let points: Vec<DVec2> = numbers.regions[home.region].areas.iter().flat_map(spread).collect();
        let good: Vec<DVec2> = points.into_par_iter().filter(|at| (home.likes)(*at) >= least).collect();
        let mut room: Vec<DVec2> = Vec::new();
        for at in good {
            if room.iter().all(|other| other.distance(at) >= 2.0 * home.roams) {
                room.push(at);
            }
        }
        let room = room.len();
        let places: Vec<Vec<DVec2>> = worlds.iter().map(|world| own(home, world)).collect();
        let counts = || places.iter().map(Vec::len);
        let (fewest, most) = (counts().min().unwrap_or(0), counts().max().unwrap_or(0));
        println!(
            "{:<7} {:<12} {:<10} {:>9} {:>8.1} {:>9}",
            home.region,
            home.name,
            format!("{:.0}%", home.density * 100.0),
            format!("{fewest} to {most}"),
            counts().sum::<usize>() as f32 / WORLDS as f32,
            room
        );
        let what = format!("{} in region {}", home.name, home.region);
        if room < ROOM {
            problems.push(format!("{what}: there is only room for {room} side by side"));
        }
        if most == 0 && home.density > 0.0 {
            problems.push(format!("{what}: no world has any"));
        }
    }

    for name in homes.iter().map(|home| home.name).collect::<BTreeSet<_>>() {
        let own_homes = || homes.iter().filter(|home| home.name == name);
        let likes = &own_homes().next().ok_or("it lives nowhere")?.likes;
        let at = |x: usize, y: usize| (DVec2::new(x as f64, y as f64) + 0.5 - 0.5 * SIDE as f64) * STEP;
        // Coarser than the picture, because a whole pasture counts for each.
        let good: Vec<bool> = (0..(SIDE / BLOCK).pow(2))
            .into_par_iter()
            .map(|i| likes(at(i % (SIDE / BLOCK) * BLOCK + BLOCK / 2, i / (SIDE / BLOCK) * BLOCK + BLOCK / 2)) >= least)
            .collect();
        let mut pixels: Vec<Vec3> = (0..SIDE * SIDE)
            .into_par_iter()
            .map(|i| {
                let p = at(i % SIDE, i / SIDE);
                let (high, water) = land.island.height_and_water(p.x, p.y);
                let light = land.island.normal(p.x, p.y).dot(Vec3::new(-0.5, 0.75, -0.43)).clamp(0.2, 1.0);
                let ground = Vec3::splat(0.35 + 0.0006 * high.clamp(0.0, 600.0)) * light;
                let ground = if water.is_some() { Vec3::new(0.16, 0.27, 0.36) } else { ground };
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
        for home in own_homes() {
            for area in &numbers.regions[home.region].areas {
                let edge = (0..2000).map(|i| DVec2::from_angle(f64::from(i) * std::f64::consts::TAU / 2000.0) * area.radius);
                edge.for_each(|off| dot(DVec2::new(area.east, area.south) + off, 0, Vec3::new(1.0, 0.75, 0.2)));
            }
            worlds.iter().flat_map(|world| own(home, world)).for_each(|at| dot(at, 1, Vec3::new(1.0, 0.2, 0.15)));
        }
        let bytes: Vec<u8> = pixels.iter().flat_map(|color| color.to_array().map(|part| (part * 255.0) as u8)).collect();
        let file = folder.join(name).with_extension("png");
        picture::write(&file, SIDE, SIDE, 3, &bytes)?;
        println!("{}", file.display());
    }
    println!("Places of the first world, as `tools shots` shows it, in metres to the east and to the south:");
    for home in &homes {
        own(home, &worlds[0]).iter().for_each(|at| println!("{:<12} {:>6.0} {:>6.0}", home.name, at.x, at.y));
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n").into()) }
}
