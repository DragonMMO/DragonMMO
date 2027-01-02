//! Whoever asks about many places near each other gets the same answers as from the island itself.

use std::path::Path;
use std::sync::Arc;

use glam::{DVec3, Vec3};
use world::here::Here;
use world::island::Island;
use world::nature::Nature;
use world::noise::cell;
use world::trunks::{About, Trunks};

fn land() -> (Arc<Island>, Trunks) {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let island = Arc::new(Island::load(&assets.join("island")).expect("make it with `tools island`"));
    let nature = Nature::read(&assets.join("data")).expect("the build writes it");
    let trunks = Trunks::new(&island, &nature);
    (island, trunks)
}

/// Places along many short ways, as drops of fire go, from above the trees down into the ground. Some of them cross from
/// one tile to the next, and some are over the sea.
fn ways() -> impl Iterator<Item = Vec<DVec3>> {
    (0..600).map(|way| {
        let [x, z, turn] = cell(way, 11, 3).map(f64::from);
        let (x, z) = ((x - 0.5) * 9000.0, (z - 0.5) * 9000.0);
        let (sin, cos) = (turn * std::f64::consts::TAU).sin_cos();
        (0..60).map(|step| f64::from(step) * 1.1).map(|far| DVec3::new(x + cos * far, 70.0 - 1.4 * far, z + sin * far)).collect()
    })
}

#[test]
fn it_answers_the_same_as_the_island() {
    let (island, _) = land();
    for way in ways() {
        let here = Here::new(&island);
        for p in way {
            let (x, z) = (p.x, p.z);
            let p = p + DVec3::Y * f64::from(island.height(x, z));
            assert_eq!(here.height(x, z), island.height(x, z));
            assert_eq!(here.height_and_rise(x, z), island.height_and_rise(x, z));
            assert_eq!(here.normal(x, z), island.normal(x, z));
            assert_eq!(here.water(x, z), island.water(x, z));
            assert_eq!(here.height_and_water(x, z), island.height_and_water(x, z));
            assert_eq!(here.floor(p), island.floor(p));
        }
    }
}

#[test]
fn it_never_misses_a_trunk_or_the_ground() {
    let (island, trunks) = land();
    let (mut air, mut near) = (0, 0);
    for way in ways() {
        let here = Here::new(&island);
        let ground = |p: DVec3| f64::from(island.height(p.x, p.z));
        let close = 1.5;
        let way: Vec<_> = way.into_iter().map(|p| p + DVec3::Y * ground(p).max(0.0)).collect();
        // Some ask for a whole part of the way at once.
        let parts = way.chunks(12).flat_map(|part| {
            let box_of = |part: &[DVec3]| part.iter().fold([part[0]; 2], |[low, high], p| [low.min(*p), high.max(*p)]);
            let whole = Arc::new(trunks.nearby(&here, box_of(part), close));
            let alone = part.iter().map(|p| (*p, Arc::new(trunks.nearby(&here, [*p; 2], close))));
            alone.chain(part.iter().map(|p| (*p, whole.clone()))).collect::<Vec<_>>()
        });
        for (p, nearby) in parts {
            let ground = ground(p);
            let about = nearby.about(p, close);
            let (trunk, whole): (_, Option<(f32, Vec3)>) = (trunks.near_here(&here, p, close), trunks.near(p));
            // Only what is farther away than that may be missing.
            assert_eq!(trunk, whole.filter(|(far, _)| *far < close), "at {p}");
            assert!(trunk.is_none() || about == About::Trunks, "a trunk at {p} is missing");
            let level = f64::from(island.water(p.x, p.z).unwrap_or(f32::MIN)).max(ground);
            assert!(about != About::Air || p.y > level, "the ground at {p} is missing");
            air += u32::from(about == About::Air);
            near += u32::from(trunk.is_some());
        }
    }
    assert!(air > 10_000 && near > 50, "{air} in the air and {near} at a trunk say too little");
}
