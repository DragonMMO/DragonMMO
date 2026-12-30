//! Makes the island. The same code always gives the same files.

mod cover;
mod design;
mod erosion;
mod grid;
mod lookout;
mod needles;
mod solid;
mod water;

use std::io;
use std::path::Path;
use std::time::Instant;

use dragon_core::{lerp, smoothstep};
use glam::{DVec2, DVec3, Vec3};
use rayon::prelude::*;
use world::cave::{Cave, Room};
use world::island::{GROUND_SIDE, HALF, Info, Island, LEVEL_SIDE, Lake, Place, SIDE, TILES, Warm};
use world::nature::Nature;
use world::noise::{layered, noise, ridged};
use world::tile::{DRY, GROUNDS, HEIGHTS, LEVELS, TILE, Tile};

use cover::Land;
use design::SEED;
use erosion::Rivers;
use grid::Grid;
use needles::Needles;

/// Writes the island to `out`, and pictures of it to `pictures`.
pub fn make(out: &Path, pictures: Option<&Path>) -> io::Result<()> {
    let clock = Instant::now();
    let said = |what: &str| println!("{:5.1} s  {what}", clock.elapsed().as_secs_f32());
    let nature: Nature = world::read_text("assets/data/nature.ron")?;

    let coarse = erode();
    said("hills and valleys");
    let sea: Vec<bool> = sea(coarse.step);
    let mut filled = coarse.clone();
    let flow = erosion::flow(&mut filled, &sea, 1);

    let needles = Needles::find(&coarse, &flow);
    said(&format!("{} needles", needles.all.len()));
    let mut land = Grid::new(2.0, |p| shape(p, coarse.smooth(p), &needles));
    let hard = Grid::new(2.0, |p| {
        let steep = coarse.rise(p, 6.0).length();
        smoothstep(0.55, 1.1, steep).max(smoothstep(40.0, 5.0, design::coast(p))).max(needles.near(p))
    });
    erosion::rain(&mut land, 0.20, &hard, SEED + 7);
    said("coast and gullies");

    let rivers = water::Rivers::find(&coarse, &flow, &land);
    said(&format!("{} streams", rivers.lines.len()));

    let mut ground = Grid::new(1.0, |p| {
        let h = detail(p, &land);
        water::dig(p, h, rivers.near(p))
    });
    // Ribs in rock fold the ground, and what is left between two folds can be thin as a leaf.
    ground = ground.without_combs(3, 0.6);
    let view = lookout::plan(&ground);
    ground = Grid::new(1.0, |p| view.level(p, ground.linear(p)));
    let cave = find_cave(&ground);
    ground = Grid::new(1.0, |p| ledge(&cave, p, ground.linear(p)));
    assert_eq!(ground.side, SIDE);
    said("ground at 1 m");

    let water = Grid::new(2.0, |p| {
        let lake = design::lake(p);
        if let Some(river) = rivers.near(p)
            && river.away < river.width / 2.0 + 1.6
        {
            return if lake < 1.02 { river.level.max(design::LAKE_LEVEL) } else { river.level };
        }
        if lake < 1.08 {
            design::LAKE_LEVEL
        } else if design::coast(p) < 60.0 {
            0.0
        } else {
            DRY
        }
    });
    assert_eq!(water.side, LEVEL_SIDE);

    let broad = ground.resample(4.0).blur(3);
    let land =
        Land { ground: &ground, broad: &broad, rivers: &rivers, cave: DVec2::new(cave.mouth.x, cave.mouth.z), den: &cave, view: &view };
    let materials = land.materials();
    said("materials");
    let mut objects = land.objects(&nature);
    objects.extend(view.trees(&nature, &ground));
    said(&format!("{} trees and rocks", objects.len()));
    let rocks = solid::rocks(&objects, &nature, &ground, &cave)?;
    said("rocks to stand on");

    let top = ground.v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(i, _)| i);
    let summit = ground.at(top);
    let on = |p: DVec2| [p.x as f32, ground.linear(p), p.y as f32];
    let nest = cave.mouth - cave.out.as_dvec3() * 17.0 + DVec3::Y * 3.0;
    let places = [
        ("nest", DVec3::new(nest.x, cave.floor(nest), nest.z).as_vec3().to_array()),
        ("cliffs", (cave.mouth + cave.out.as_dvec3() * 140.0 + DVec3::Y * 25.0).as_vec3().to_array()),
        ("summit", on(summit)),
        ("beach", on(beach(&ground))),
        ("lake", on(design::LAKE - DVec2::X * (design::LAKE_SIZE.x + 25.0))),
        ("meadow", on(DVec2::new(980.0, 860.0))),
        ("lookout", view.lookout().eye.as_vec3().to_array()),
        // Level ground without trees, 40 m from the rim of the tableland. An adult has room to leap here.
        ("plateau", on(DVec2::new(-1200.0, 1560.0))),
    ];
    let info = Info {
        name: "The first island".into(),
        seed: SEED,
        cave,
        crags: view.crags(),
        lookout: view.lookout(),
        lake: Lake {
            middle: design::LAKE.as_vec2().to_array(),
            size: (design::LAKE_SIZE * 1.35).as_vec2().to_array(),
            level: design::LAKE_LEVEL,
        },
        rivers: rivers.save(),
        warm: vec![Warm { middle: design::TABLE.as_vec2().to_array(), size: [1900.0, 1500.0] }],
        places: places.map(|(name, at)| Place { name: name.into(), at }).to_vec(),
    };
    println!("         summit {:.0} m at {summit:.0}", ground.v[top]);
    for place in &info.places {
        println!("         {:8} {:.0?}", place.name, place.at);
    }

    let mut held: Vec<Vec<_>> = vec![Vec::new(); TILES * TILES];
    for object in objects {
        let at = |x: f32| (((x + HALF) as usize) / TILE).min(TILES - 1);
        held[at(object.position[2]) * TILES + at(object.position[0])].push(object);
    }
    let tiles: Vec<Tile> = (held.into_par_iter().enumerate())
        .map(|(i, objects)| {
            let (x, z) = (i % TILES, i / TILES);
            let piece = |v: &[f32], row: usize, side: usize| -> Vec<f32> {
                let from = |j: usize| (z * (side - 1) + j) * row + x * (side - 1);
                (0..side).flat_map(|j| v[from(j)..from(j) + side].to_vec()).collect()
            };
            Tile {
                heights: piece(&ground.v, SIDE, HEIGHTS),
                rocks: piece(&rocks, SIDE, HEIGHTS),
                ground: (0..GROUNDS)
                    .flat_map(|j| {
                        let from = (z * GROUNDS + j) * GROUND_SIDE + x * GROUNDS;
                        materials[from..from + GROUNDS].to_vec()
                    })
                    .collect(),
                water: piece(&water.v, LEVEL_SIDE, LEVELS),
                objects,
            }
        })
        .collect();
    std::fs::create_dir_all(out.join("tiles"))?;
    (tiles.par_iter().enumerate()).try_for_each(|(i, tile)| tile.save(&Tile::path(&out.join("tiles"), i % TILES, i / TILES)))?;
    let text = ron::ser::to_string_pretty(&info, ron::ser::PrettyConfig::new().depth_limit(3));
    std::fs::write(out.join("island.ron"), text.map_err(io::Error::other)?)?;
    said("tiles written");
    if let Some(folder) = pictures {
        let island = Island::join(info, &tiles);
        picture(&island, DVec2::ZERO, f64::from(2.0 * HALF) / 1280.0, &folder.join("island.png"))?;
        let eye = view.lookout().eye;
        picture(&island, DVec2::new(eye.x, eye.z), 0.5, &folder.join("lookout.png"))?;
        said("pictures");
    }
    Ok(())
}

fn sea(step: f32) -> Vec<bool> {
    // Behind cliffs the hills once reached farther out, before the waves took them.
    Grid::new(step, |p| design::coast(p) + 480.0 * design::cliffs(p) + 260.0 * design::table(p)).v.iter().map(|&away| away < 0.0).collect()
}

/// Raises the land and lets rivers cut it, first coarsely and then finer.
fn erode() -> Grid {
    // The rivers work on land that is only a part as high as it will be. They reach every slope that
    // way, or most hills would be plain cones at the steepest that their rock can stand.
    const LOW: f32 = 0.36;
    let hold = |p: DVec2, height: f32| design::hold(p, height / LOW) * LOW;
    let mut land = Grid::new(16.0, design::start);
    for (step, years, rounds) in [(16.0, 0.12, 160), (8.0, 0.08, 40), (4.0, 0.05, 12)] {
        if land.step != step {
            land = land.resample(step);
        }
        let uplift = Grid::new(step, |p| 560.0 * LOW * design::uplift(p));
        let soft = Grid::new(step, design::soft);
        let sea = sea(step);
        for (height, &sea) in land.v.iter_mut().zip(&sea) {
            if sea {
                *height = 0.0;
            }
        }
        let lake = Grid::new(step, design::lake);
        let fixed: Vec<Option<f32>> = (lake.v.iter()).map(|&r| (r < 1.0).then_some(design::LAKE_LEVEL)).collect();
        let with = Rivers { uplift: &uplift, soft: &soft, fixed: &fixed, sea: &sea, hold: &hold };
        erosion::rivers(&mut land, &with, years, rounds);
    }
    // The tableland gets its own height below.
    let top = (0..land.v.len()).filter(|&i| design::table(land.at(i)) == 0.0).map(|i| land.v[i]).fold(0.0, f32::max);
    let from = design::LAKE_LEVEL + 8.0;
    let stretch = (design::PEAK - from) / (top - from);
    for height in &mut land.v {
        *height += (*height - from).max(0.0) * (stretch - 1.0);
    }
    Grid::new(land.step, |p| design::flatten(p, land.linear(p)))
}

/// Lets the sea take its share of the coast, and puts up the needles.
fn shape(p: DVec2, hills: f32, needles: &Needles) -> f32 {
    let (coast, cliffs) = (design::coast(p), design::cliffs(p));
    let shore = design::shore(p, coast, cliffs);
    let land = if coast < 0.0 { shore } else { hills.max(coast.min(60.0) * 0.02).min(shore) };
    // Slopes are never even: shoulders, hollows and old slides, which also lead the rain.
    let inland = smoothstep(20.0, 160.0, coast) * smoothstep(1.02, 1.5, design::lake(p));
    let bumps = layered(p / 125.0, 5, SEED + 57) * 15.0 + ridged(p / 46.0, 4, SEED + 58) * 5.5 - 2.4;
    let much = smoothstep(45.0, 230.0, land) * (1.0 - design::plain(p)) * (1.0 - 0.6 * design::table(p));
    let rolling = layered(p / 75.0, 3, SEED + 59) * 2.2 * design::plain(p);
    needles.raise(p, land + (bumps * much + rolling) * inland)
}

/// Everything smaller than the hills: ribs and ledges in rock, and bumps in meadows.
fn detail(p: DVec2, land: &Grid) -> f32 {
    let steep = land.rise(p, 5.0).length();
    let rock = smoothstep(0.75, 1.5, steep);
    // Ribs and gullies. They move the wall back and forth, so none of them becomes a spike.
    let side = |seed: u32| layered(p / 21.0, 3, SEED + seed) * 6.5 + (0.45 - ridged(p / 9.0, 3, SEED + seed + 3)) * 2.6;
    let moved = DVec2::new(side(51).into(), side(52).into()) * f64::from(rock);
    let h = land.smooth(p + moved);
    let high = smoothstep(420.0, 800.0, h);
    // Harder layers stand out as ledges, wide enough for a dragon where the wall leans back.
    let warp = 9.0 * layered(p / 95.0, 3, SEED + 53);
    let thick = 21.0;
    let t = (h + warp + 0.05 * p.x as f32 - 0.03 * p.y as f32) / thick;
    let f = t - t.floor();
    let ledge = (smoothstep(0.32, 0.92, f) - f) * thick;
    let much = rock * smoothstep(-0.25, 0.20, noise(p / 85.0, SEED + 54)) * 0.85;
    let bumps = layered(p / 19.0, 4, SEED + 55);
    let small = layered(p / 6.0, 3, SEED + 56);
    let calm = smoothstep(2.0, 9.0, h.abs()).max(0.12);
    h + ledge * much + bumps * lerp(0.55, 1.1, rock.max(high)) * calm + small * 0.55 * (0.5 * rock + 0.6 * high)
}

/// Looks along the western cliffs for the best place for the nest.
fn find_cave(ground: &Grid) -> Cave {
    const HEIGHT: f32 = 84.0;
    let mut best = (f32::MIN, DVec2::ZERO, DVec2::NEG_X);
    for z in -1300..=1000 {
        let z = f64::from(z);
        // The first place on the way in from the sea that is as high as the cave.
        let Some(x) = (0..1500).map(|i| -3060.0 + f64::from(i)).find(|&x| ground.linear(DVec2::new(x, z)) > HEIGHT) else {
            continue;
        };
        let p = DVec2::new(x, z);
        let rise = ground.rise(p, 7.0).as_dvec2();
        let out = -rise.normalize_or_zero();
        let inside = |far: f64, side: f64| ground.linear(p - out * far + out.perp() * side) - HEIGHT;
        let roof = [(11.0, 0.0), (18.0, -9.0), (18.0, 9.0), (30.0, 0.0), (30.0, -13.0), (30.0, 13.0)];
        let roof = roof.into_iter().map(|(far, side)| inside(far, side)).fold(f32::MAX, f32::min);
        let drop = -inside(-16.0, 0.0);
        let faces = -out.x as f32;
        let score = roof.min(30.0) + drop.min(34.0) * 0.7 + 12.0 * faces - (z.abs() / 260.0) as f32;
        if score > best.0 && faces > 0.55 {
            best = (score, p, out);
        }
    }
    let (_, p, out) = best;
    let room = |middle: [f32; 3], size: [f32; 3]| Room { middle: middle.into(), size: size.into() };
    Cave {
        mouth: DVec3::new(p.x, f64::from(HEIGHT), p.y),
        out: Vec3::new(out.x as f32, 0.0, out.y as f32),
        seed: SEED + 77,
        rooms: vec![
            room([-3.0, 3.6, 0.0], [9.0, 5.0, 6.6]),
            room([6.0, 3.6, -0.6], [8.0, 4.7, 5.4]),
            room([17.0, 3.9, 1.2], [11.0, 6.8, 9.2]),
            room([25.0, 2.6, 7.0], [6.0, 4.0, 5.5]),
        ],
    }
}

/// A shelf of rock in front of the cave, wide enough to land on.
fn ledge(cave: &Cave, p: DVec2, h: f32) -> f32 {
    let at = cave.inside(DVec3::new(p.x, cave.mouth.y, p.y));
    if at.length() > 40.0 {
        return h;
    }
    let out = ((at.x + 2.0) / 9.0).min(0.0);
    let round = (out * out + (at.z / 9.5).powi(2)).sqrt() + 0.10 * layered(p / 5.0, 2, SEED + 79);
    let shelf = cave.mouth.y as f32 - 0.35 - (round - 0.92).max(0.0) * 34.0;
    if at.x < 3.0 { h.max(shelf) } else { h }
}

/// The middle of the widest beach.
fn beach(ground: &Grid) -> DVec2 {
    let far = |a: f64| {
        let way = DVec2::from_angle(a);
        (600..3700).rev().map(|r| way * f64::from(r)).find(|&p| ground.linear(p) > 1.6)
    };
    let all = (0..240).filter_map(|i| far(f64::from(i) / 240.0 * std::f64::consts::TAU));
    all.min_by(|a, b| a.distance(design::BAY).total_cmp(&b.distance(design::BAY))).unwrap_or_default()
}

/// A map of the land as seen from above, with `step` metres to a pixel.
fn picture(island: &Island, middle: DVec2, step: f64, path: &Path) -> io::Result<()> {
    const SIDE: usize = 1280;
    let colors =
        [[92, 112, 52], [84, 104, 46], [94, 74, 46], [84, 70, 52], [128, 122, 114], [206, 188, 146], [132, 126, 120], [138, 116, 84]]
            .map(|c| Vec3::from(c.map(|v| v as f32 / 255.0)));
    let mut pixels = vec![0u8; SIDE * SIDE * 3];
    pixels.par_chunks_mut(SIDE * 3).enumerate().for_each(|(row, line)| {
        for x in 0..SIDE {
            let p = middle + (DVec2::new(x as f64, row as f64) - SIDE as f64 / 2.0) * step;
            let ground = island.ground(p.x, p.y);
            let h = island.height(p.x, p.y);
            let e = step.max(1.0);
            let rise = |a: DVec2, b: DVec2| (island.height(a.x, a.y) - island.height(b.x, b.y)) / (2.0 * e as f32);
            let n = Vec3::new(rise(p - DVec2::X * e, p + DVec2::X * e), 1.0, rise(p - DVec2::Y * e, p + DVec2::Y * e)).normalize();
            let light = 0.25 + 1.25 * n.dot(Vec3::new(-0.5, 0.65, -0.55).normalize()).max(0.0);
            let mut c: Vec3 = (0..8).map(|i| colors[i] * f32::from(ground[i]) / 255.0).sum::<Vec3>() * light;
            if let Some(level) = island.water(p.x, p.y) {
                c = c.lerp(Vec3::new(0.05, 0.20, 0.30), 1.0 - (-(level - h) * 0.35 - 0.5).exp());
            }
            line[x * 3..x * 3 + 3].copy_from_slice(&(c.clamp(Vec3::ZERO, Vec3::ONE) * 255.0).to_array().map(|v| v as u8));
        }
    });
    for object in &island.objects {
        let at = (DVec2::new(object.position[0].into(), object.position[2].into()) - middle) / step + SIDE as f64 / 2.0;
        if at.min_element() < 1.0 || at.max_element() > SIDE as f64 - 2.0 {
            continue;
        }
        let c: [u8; 3] = match object.kind {
            0..=1 => [24, 60, 34],
            2..=5 => [38, 78, 42],
            6..=10 => [66, 102, 38],
            11..=15 => [92, 128, 52],
            16..=18 => [120, 108, 96],
            29..=31 => [150, 140, 128],
            _ => [168, 162, 154],
        };
        let i = (at.y as usize * SIDE + at.x as usize) * 3;
        pixels[i..i + 3].copy_from_slice(&c);
    }
    crate::picture::write(path, SIDE, SIDE, 3, &pixels)
}
