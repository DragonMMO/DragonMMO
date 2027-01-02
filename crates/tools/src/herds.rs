//! Shows where each creature can live: a map for each, and for each region how much of it has good places for a herd or a
//! shoal.
//!
//! The game chooses those places by luck when a world begins. This looks at many worlds, and fails if a herd or a shoal
//! somewhere doesn't find a good one.

use std::collections::BTreeSet;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use defs::{Area, Definitions};
use glam::{DVec2, Vec3};
use rayon::prelude::*;
use sim::Land;
use sim::pasture::{Pasture, all, fit, shoals, swims};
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
/// A region has to have room to choose from, and not only a corner that happens to fit. Most of the land beside a river is
/// no water, so there is less for a shoal.
const ROOM: [f32; 2] = [0.03, 0.01];

/// Herds of one creature or shoals of one fish in a region.
struct Homes<'a> {
    name: &'a str,
    fish: bool,
    /// The places of the region and of the creature there in their lists.
    at: [usize; 2],
    count: u32,
    roams: f64,
    /// How good a place is.
    likes: Box<dyn Fn(DVec2) -> f32 + Sync + 'a>,
}

fn homes<'a>(numbers: &'a Definitions, land: &'a Land) -> Vec<Homes<'a>> {
    let mut all = Vec::new();
    for (region, own) in numbers.regions.iter().enumerate() {
        all.extend(own.residents.iter().enumerate().map(|(place, one)| {
            let (creature, roams) = (&numbers.creatures[one.creature as usize], one.roam_metres);
            let habitat = &numbers.habitats[creature.habitat as usize];
            let likes = Box::new(move |at| fit(land, habitat, at, roams));
            Homes { name: &creature.name, fish: false, at: [region, place], count: one.herds, roams, likes }
        }));
        all.extend(own.shoals.iter().enumerate().map(|(place, one)| {
            let (fish, roams) = (&numbers.fish[one.fish as usize], one.shoal_roam);
            let water = &numbers.fish_waters[fish.likes_water as usize];
            let likes = Box::new(move |at| swims(&land.island, water, at, roams));
            Homes { name: &fish.name, fish: true, at: [region, place], count: one.shoals, roams, likes }
        }));
    }
    all
}

pub fn show(assets: &Path, folder: &Path) -> Result<(), Box<dyn Error>> {
    let numbers = Definitions::read(&assets.join("data"))?;
    let island = Arc::new(Island::load(&assets.join("island"))?);
    let trunks = Arc::new(Trunks::new(&island, &world::nature::Nature::new(&numbers)));
    let land = Land { island, trunks };
    let worlds: Vec<[Vec<Pasture>; 2]> =
        (0..WORLDS).into_par_iter().map(|luck| [all(&land, &numbers, luck), shoals(&land, &numbers, luck)]).collect();
    let least = numbers.wildlife.good_ground;
    let homes = homes(&numbers, &land);
    let own = |home: &Homes, world: &[Vec<Pasture>; 2]| -> Vec<DVec2> {
        let here = |one: &&Pasture| [one.region as usize, one.resident as usize] == home.at;
        world[usize::from(home.fish)].iter().filter(here).map(|one| one.at).collect()
    };

    let mut problems = Vec::new();
    println!("{:<10} {:<12} {:>6} {:>12} {:>11}", "region", "creature", "herds", "good places", "worst herd");
    for home in &homes {
        // Points spread evenly over all pieces of the region, in the order of a sunflower.
        let spread = |area: &Area| {
            let (middle, wide) = (DVec2::new(area.east, area.south), (area.radius - home.roams).max(0.0));
            (0..600).map(move |i| {
                let (far, side) = (((f64::from(i) + 0.5) / 600.0).sqrt(), f64::from(i) * 2.399_963);
                middle + DVec2::from_angle(side) * far * wide
            })
        };
        let points: Vec<DVec2> = numbers.regions[home.at[0]].areas.iter().flat_map(spread).collect();
        let room = points.par_iter().filter(|at| (home.likes)(**at) >= least).count() as f32 / points.len() as f32;
        let places: Vec<Vec<DVec2>> = worlds.iter().map(|world| own(home, world)).collect();
        let worst = places.iter().flatten().map(|at| (home.likes)(*at)).fold(1.0, f32::min);
        let there = places.iter().map(Vec::len).min().unwrap_or(0);
        println!("{:<10} {:<12} {:>6} {:>11.1}% {:>10.0}%", home.at[0], home.name, home.count, room * 100.0, worst * 100.0);
        let what = format!("{} in region {}", home.name, home.at[0]);
        if room < ROOM[usize::from(home.fish)] {
            problems.push(format!("{what}: only {:.1}% of its places are good", room * 100.0));
        }
        if there < home.count as usize || worst < least {
            problems.push(format!("{what}: in some world there is no good place for one"));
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
            for area in &numbers.regions[home.at[0]].areas {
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
