//! The simulation without a window, on the real island.

mod pastures;

use std::f32::consts::TAU;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use defs::{Definitions, NewDragon};
use dragon_core::PlayerId;
use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::Mind;
use flight::anatomy::{ADULT, HATCHLING, size_of};
use protocol::{Command, Mode, Order, Steer};
use sim::pasture::Homes;
use sim::{Land, Reflexes, Save, SaveError, Simulation};
use world::island::Island;
use world::nature::{Nature, Sort};
use world::trunks::Trunks;

use crate::pastures::{HERDS, Herd, Pool, SHOALS, herds, waters};

/// Kilograms of one that is two thirds as long as an adult.
const YOUNG: f32 = 0.3 * ADULT;

/// Distances for a dragon that is longer than the model have to be longer too.
fn far(mass: f32) -> f64 {
    f64::from(size_of(mass).max(1.0))
}

fn assets() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
}

fn land() -> Land {
    static LAND: OnceLock<Land> = OnceLock::new();
    LAND.get_or_init(fresh_land).clone()
}

/// The land with nothing of it in memory yet.
fn fresh_land() -> Land {
    let island = Arc::new(Island::load(&assets().join("island")).expect("make it with `tools island`"));
    Land { trunks: Arc::new(Trunks::new(&island, &nature())), island }
}

fn nature() -> Nature {
    world::nature::Nature::read(&assets().join("data")).unwrap()
}

/// A new dragon hatches in the nest.
fn simulation() -> Simulation {
    begin(NewDragon { new_mass: HATCHLING, appears_at: "nest".into() })
}

fn begin(new_dragon: NewDragon) -> Simulation {
    Simulation::new(land(), reflexes(), with(new_dragon))
}

fn with(new_dragon: NewDragon) -> Definitions {
    Definitions { new_dragon, ..Definitions::read(&assets().join("data")).unwrap() }
}

fn reflexes() -> Reflexes {
    static MIND: OnceLock<Reflexes> = OnceLock::new();
    let read = || Mind::read(&std::fs::read(assets().join("data/flight.mind")).unwrap()).expect("make it with `trainer learn`");
    MIND.get_or_init(|| Reflexes(Arc::new(read()))).clone()
}

fn order(player: u32, command: Command) -> Order {
    Order { player: PlayerId(player), command }
}

/// Beats its wings, or runs, in a direction.
fn steer(player: u32, aim: Vec3) -> Order {
    order(player, Command::Steer(Steer { aim, walk: aim, ahead: 1.0, up: 0.0, burst: true }))
}

#[test]
fn two_players_move_their_own_dragons() {
    let mut sim = simulation();
    sim.step(&[order(1, Command::Join), order(2, Command::Join)]);
    let high = DVec3::new(-2300.0, 400.0, 0.0);
    sim.step(&[order(1, Command::Move(high)), order(2, Command::Move(high))]);
    let from = sim.snapshot().of(PlayerId(1)).unwrap().pose.position;
    for _ in 0..600 {
        sim.step(&[steer(1, Vec3::NEG_Z), steer(2, Vec3::Z)]);
    }
    let after = sim.snapshot();
    let (one, two) = (after.of(PlayerId(1)).unwrap(), after.of(PlayerId(2)).unwrap());
    assert!(one.pose.position.z < from.z - 40.0 && two.pose.position.z > from.z + 40.0, "{:?} {:?}", one.pose.position, two.pose.position);
    assert_ne!(one.id, two.id);

    sim.step(&[order(1, Command::Leave)]);
    assert!(sim.snapshot().of(PlayerId(1)).is_none());
    assert_eq!(sim.snapshot().of(PlayerId(2)).unwrap().id, two.id);
}

#[test]
fn the_same_commands_give_the_same_world() {
    let run = || {
        let mut sim = simulation();
        sim.step(&[order(1, Command::Join), order(2, Command::Join)]);
        for i in 0..600 {
            let t = i as f32 * 0.02;
            sim.step(&[steer(1, Vec3::new(-1.0, 0.3 * t.sin(), t.cos())), steer(2, Vec3::new(-0.8, 0.5, 0.1))]);
        }
        sim.snapshot()
    };
    assert_eq!(run(), run());
}

/// The build sees when a component changes that it has made. What is inside a type that is written by hand, such as the body of
/// a dragon, shows only here: a save with one more number in it is longer. What a calm world doesn't have is in `save.rs`.
#[test]
fn a_save_is_as_long_as_its_version_was() {
    let numbers = Definitions::read(&assets().join("data")).unwrap();
    let herds = herds(&numbers, &[Herd { males: 0, females: 1, young: 0, ..HERDS[0] }]);
    let shoals = waters(&numbers, &[Pool { count: 1, ..SHOALS[0] }]);
    let mind = Reflexes(Arc::new(Mind::load(assets().join("data/flight.mind")).unwrap()));
    let mut sim = Simulation::with_homes(land(), mind, numbers, Homes { herds, shoals });
    sim.step(&[order(1, Command::Join), order(1, Command::Move(DVec3::new(0.0, 900.0, 0.0))), order(1, Command::Duel(Some(ADULT)))]);
    let length = sim.save().to_bytes().len();
    let why = "If what a save holds has changed, raise saveVersion in ontology/data/world.jsonld, and then write both numbers here";
    assert_eq!((Save::VERSION, length), (35, 4718), "{why}");
}

#[test]
fn a_jump_across_the_world_waits_for_its_land() {
    let run = |land: Land, ahead: bool| {
        // Without herds, because their land is there from the beginning.
        let new_dragon = NewDragon { new_mass: YOUNG, appears_at: "nest".into() };
        let mut sim = Simulation::with_homes(land.clone(), reflexes(), with(new_dragon), Homes::default());
        sim.step(&[order(1, Command::Join)]);
        // From the west to woods in the east, right above the ground, and then into it.
        let (x, z) = (1300.0, 700.0);
        if ahead {
            land.island.tiles.expect(x, z, 600.0);
        }
        let loaded = land.island.tiles.count().2;
        sim.step(&[order(1, Command::Move(DVec3::new(x, f64::from(land.island.height(x, z)) + 12.0, z)))]);
        for _ in 0..240 {
            sim.step(&[steer(1, Vec3::new(0.8, -0.5, 0.3))]);
        }
        (sim.snapshot(), land.island.tiles.count().2 - loaded)
    };
    let ((late, loaded), (early, _)) = (run(fresh_land(), false), run(fresh_land(), true));
    assert!(loaded > 0, "that land was there already");
    let place = late.of(PlayerId(1)).unwrap().pose.position;
    assert!(place.y > land().island.floor(place + DVec3::Y * 3.0) - 1.0, "it fell through the ground: {place}");
    assert_eq!(late, early);
}

#[test]
fn a_save_continues_exactly() {
    let mut sim = simulation();
    sim.step(&[order(1, Command::Join)]);
    for _ in 0..200 {
        sim.step(&[steer(1, Vec3::new(-1.0, 0.2, 0.0))]);
    }
    let bytes = sim.save().to_bytes();
    let mut other = simulation();
    other.load(&Save::from_bytes(&bytes).unwrap());
    for _ in 0..200 {
        sim.step(&[]);
        other.step(&[]);
    }
    assert_eq!(sim.snapshot(), other.snapshot());
    assert!(matches!(Save::from_bytes(&bytes[..9]), Err(SaveError::Damaged)));
    let mut newer = bytes;
    newer[0] = 99;
    assert!(matches!(Save::from_bytes(&newer), Err(SaveError::Version(99))));
    // The last one from before the ontology.
    newer[0] = 18;
    let error = Save::from_bytes(&newer).unwrap_err().to_string();
    assert!(error.contains("has version 18") && error.contains(&format!("reads {}", Save::VERSION)), "{error}");
}

/// Everything that a dragon stands on, or could.
fn below(island: &Island, p: DVec3) -> f64 {
    island.floor(p + DVec3::Y * 0.5)
}

#[test]
fn nobody_falls_through_the_world() {
    let island = land().island;
    // Young and old, it circles down to the ground, a rock or the water, whatever is there.
    let places = ["summit", "beach", "lake", "meadow", "lookout"];
    std::thread::scope(|s| {
        for (name, mass) in places.iter().flat_map(|name| [(name, HATCHLING), (name, ADULT)]) {
            let island = &island;
            s.spawn(move || {
                let mut sim = simulation();
                let at = island.place(name).unwrap() + DVec3::Y * 30.0 * far(mass);
                sim.step(&[order(1, Command::Join)]);
                sim.step(&[order(1, Command::SetMass(mass)), order(1, Command::Move(at))]);
                let mut still = 0;
                let mut p = at;
                for _ in 0..18000 {
                    let aim = (at - p).as_vec3().with_y(0.0);
                    sim.step(&[order(1, Command::Steer(Steer { aim, up: -1.0, ..Default::default() }))]);
                    let dragon = sim.snapshot().of(PlayerId(1)).unwrap().clone();
                    p = dragon.pose.position;
                    assert!(p.y > f64::from(island.height(p.x, p.z)) - 0.1, "{name} {mass}: {p}");
                    still = if dragon.pose.mode != Mode::Air && dragon.velocity.length() < 3.0 { still + 1 } else { 0 };
                    if still == 180 {
                        return;
                    }
                }
                let last = sim.snapshot().of(PlayerId(1)).unwrap().clone();
                panic!("{mass} kg never comes to rest at the {name}: {:?} {}", last.pose.mode, last.velocity);
            });
        }
    });
}

/// Whoever holds C comes down and stays there, also on steep slopes, at edges and between trees.
#[test]
fn it_lands_everywhere() {
    let island = land().island;
    let from = 0;
    let lands = |i: usize| {
        let part = |x: f64| (i as f64 * x + 0.37).fract();
        let mass = [HATCHLING, 0.2 * ADULT, 0.5 * ADULT, ADULT][i % 4];
        let (x, z) = ((part(0.732) - 0.5) * 6000.0, (part(0.549) - 0.5) * 6000.0);
        let at = DVec3::new(x, f64::from(island.height(x, z).max(0.0)) + 45.0 * far(mass), z);
        let mut sim = simulation();
        sim.step(&[order(1, Command::Join)]);
        sim.step(&[order(1, Command::SetMass(mass)), order(1, Command::Move(at))]);
        let aim = Quat::from_rotation_y(part(0.618) as f32 * TAU) * Vec3::NEG_Z;
        // Half of them fly there, and the others begin from where they stand in the air.
        let ahead = f32::from(i % 8 < 4);
        for tick in 0..240 {
            let ahead = if ahead == 0.0 && tick < 120 { -1.0 } else { ahead };
            sim.step(&[order(1, Command::Steer(Steer { aim, ahead, ..Default::default() }))]);
        }
        let mut rests = 0;
        for _ in 0..60 * 45 {
            sim.step(&[order(1, Command::Steer(Steer { aim, up: -1.0, ..Default::default() }))]);
            rests = if sim.snapshot().of(PlayerId(1)).unwrap().pose.mode == Mode::Air { 0 } else { rests + 1 };
            if rests == 90 {
                return true;
            }
        }
        println!("{mass:.0} kg never comes to rest near {x:.0} {z:.0}");
        false
    };
    let failed: usize = std::thread::scope(|s| {
        let lands = &lands;
        let threads = [0, 1, 2, 3].map(|k| s.spawn(move || (0..24).filter(|i| !lands(from + 4 * i + k)).count()));
        threads.into_iter().map(|thread| thread.join().unwrap()).sum()
    });
    assert_eq!(failed, 0);
}

#[test]
fn nobody_flies_into_rock() {
    let island = land().island;
    // Straight at the face of the sea cliffs, beside the nest, and at the tallest rock.
    let crag = island.info.crags.iter().max_by(|a, b| a.bounds()[1].y.total_cmp(&b.bounds()[1].y)).unwrap();
    let [low, high] = crag.bounds();
    let rock = low.lerp(high, 0.5);
    let cliff = island.place("nest").unwrap() + DVec3::new(0.0, 15.0, 40.0);
    for (to, from) in [(rock, DVec3::new(-60.0, 0.0, 0.0)), (rock, DVec3::new(0.0, 1.0, 60.0)), (cliff, DVec3::new(-120.0, 0.0, 0.0))] {
        for mass in [HATCHLING, ADULT] {
            let mut sim = simulation();
            sim.step(&[order(1, Command::Join)]);
            sim.step(&[order(1, Command::SetMass(mass)), order(1, Command::Move(to + from * far(mass)))]);
            let mut nearest = f64::MAX;
            // It looks the wrong way at first, and large ones take long to turn around.
            for _ in 0..900 * far(mass) as u32 {
                let p = sim.snapshot().of(PlayerId(1)).unwrap().pose.position;
                let aim = (to - p).as_vec3();
                let walk = aim.with_y(0.0).normalize_or_zero();
                sim.step(&[order(1, Command::Steer(Steer { aim, walk, ahead: 1.0, up: 0.0, burst: true }))]);
                let p = sim.snapshot().of(PlayerId(1)).unwrap().pose.position;
                assert!(p.is_finite() && p.y > f64::from(island.height(p.x, p.z)) - 0.3, "{mass} kg at {p} is in the ground");
                assert!(crag.rock(p) > -0.3, "{mass} kg at {p} is in the rock");
                nearest = nearest.min(p.distance(to));
            }
            // A fast adult turns away from a cliff in time by itself.
            assert!(nearest < 50.0 * far(mass), "{mass} kg never got there: {nearest:.0} m");
        }
    }
}

#[test]
fn nobody_flies_through_a_trunk() {
    let (island, nature) = (land().island, nature());
    // Straight at the thickest giants.
    let kind = |i: u16| &nature.objects[usize::from(i)];
    let mut giants: Vec<_> = island.objects().map(|(_, object)| object).filter(|object| kind(object.kind).sort == Sort::Grand).collect();
    giants.sort_by(|a, b| b.scale.total_cmp(&a.scale));
    assert!(giants.len() >= 9);
    let mut touched = Vec::new();
    for (giant, mass) in giants[..9].iter().zip([HATCHLING, YOUNG, ADULT].into_iter().cycle()) {
        let kind = kind(giant.kind);
        let (root, height) = (Vec3::from(giant.position).as_dvec3(), f64::from(kind.height * giant.scale));
        let lean = Vec3::new(giant.lean[0], 0.0, giant.lean[1]).as_dvec3();
        let mut sim = simulation();
        sim.step(&[order(1, Command::Join)]);
        // The trunk is right ahead. Whoever is fast flies around it, so it is slow.
        let ahead = (sim.snapshot().of(PlayerId(1)).unwrap().pose.turn * Vec3::NEG_Z).with_y(0.0).normalize().as_dvec3();
        let start = root + (lean + DVec3::Y) * (height * 0.7) - ahead * (70.0 * far(mass).min(2.0));
        sim.step(&[order(1, Command::SetMass(mass)), order(1, Command::Move(start))]);
        let mut nearest = f64::MAX;
        for _ in 0..900 {
            let p = sim.snapshot().of(PlayerId(1)).unwrap().pose.position;
            let up = (p.y - root.y).clamp(0.0, height);
            let away = p - root - lean * up;
            if away.y < height * 0.85 {
                let bark = f64::from(kind.radius * giant.scale) * (1.0 - up / height);
                nearest = nearest.min(away.with_y(0.0).length() - bark);
            }
            sim.step(&[order(1, Command::Steer(Steer { aim: -away.with_y(0.0).as_vec3(), ahead: 0.7, ..Default::default() }))]);
        }
        println!("the hips of {mass} kg got to {nearest:.2} m from the bark");
        assert!(nearest > -0.3, "{mass} kg flew into a trunk");
        // From the hips to the nose it is this long, and on key poses it stops where its nose touches.
        if nearest < 6.0 * far(mass) {
            touched.push(mass);
        }
    }
    // An adult is as high as a young tree, and passes above the trunks.
    assert!(touched.contains(&HATCHLING) && touched.contains(&YOUNG), "nobody got to a trunk: {touched:?}");
}

#[test]
fn everyone_comes_down() {
    let island = land().island;
    // Gentle ground, and the last two look out over a cliff.
    let spots = [(-1350.0, 1000.0), (1025.0, 638.0), (2413.0, -1071.0), (844.0, 476.0), (-2593.0, 2540.0), (-1619.0, 2511.0)];
    for (x, z) in spots {
        for mass in [HATCHLING, YOUNG, ADULT] {
            let mut sim = simulation();
            sim.step(&[order(1, Command::Join)]);
            let start = DVec3::new(x, f64::from(island.height(x, z)) + 20.0 * far(mass), z);
            sim.step(&[order(1, Command::SetMass(mass)), order(1, Command::Move(start))]);
            let ahead = sim.snapshot().of(PlayerId(1)).unwrap().pose.turn * Vec3::NEG_Z;
            let down = order(1, Command::Steer(Steer { aim: ahead.with_y(0.0), up: -1.0, ..Default::default() }));
            let mut ticks = 0;
            while sim.snapshot().of(PlayerId(1)).unwrap().pose.mode == Mode::Air {
                sim.step(std::slice::from_ref(&down));
                ticks += 1;
                assert!(ticks < 90 * 60, "{mass} kg still flies at {x} {z}");
            }
            println!("{mass} kg came down at {x} {z} after {} s", ticks / 60);
        }
    }
}

/// Nothing pulls a dragon out of a dive but its player. The sea takes it up, and hurts it less than the land.
#[test]
fn a_dive_into_the_sea_ends_in_it() {
    let island = land().island;
    let (x, z) = (0.0, 3900.0);
    let level = f64::from(island.water(x, z).expect("the sea"));
    assert!(level - f64::from(island.height(x, z)) > 20.0);
    for mass in [HATCHLING, YOUNG, ADULT] {
        let unit = (9.81 * size_of(mass)).sqrt();
        let mut sim = simulation();
        sim.step(&[order(1, Command::Join)]);
        sim.step(&[order(1, Command::SetMass(mass)), order(1, Command::Move(DVec3::new(x, level + 150.0 * far(mass), z)))]);
        let ahead = sim.snapshot().of(PlayerId(1)).unwrap().pose.turn * Vec3::NEG_Z;
        let down = order(1, Command::Steer(Steer { aim: ahead.with_y(-1.5), ahead: 1.0, ..Default::default() }));
        let still = order(1, Command::Steer(Steer { aim: ahead.with_y(0.0), ..Default::default() }));
        let (mut splash, mut deepest, mut wet) = (0.0f32, 0.0f64, 0);
        for _ in 0..60 * 40 {
            sim.step(std::slice::from_ref(if wet > 0 { &still } else { &down }));
            let snapshot = sim.snapshot();
            let dragon = snapshot.of(PlayerId(1)).unwrap();
            if dragon.pose.mode == Mode::Water {
                splash = splash.max(dragon.hit / unit);
                deepest = deepest.max(level - dragon.pose.position.y);
                wet += 1;
                if wet > 60 * 12 {
                    break;
                }
            }
        }
        let snapshot = sim.snapshot();
        let dragon = snapshot.of(PlayerId(1)).unwrap();
        let (life, up) = (dragon.fight.life, (dragon.pose.position.y - level) as f32 / size_of(mass));
        println!("{mass} kg falls in with {splash:.1} units, {deepest:.1} m deep, floats {up:.1} sizes high with {life:.2} health");
        assert!(splash > 12.0 && deepest < 30.0, "{mass} kg: {splash} units, {deepest} m");
        assert!(dragon.pose.mode == Mode::Water && dragon.velocity.length() < 0.6 * unit && up.abs() < 1.5, "{mass} kg doesn't float");
        assert!((0.7..0.99).contains(&life), "{mass} kg has {life} left");
    }
}

/// Dragons fly into the island everywhere, at all angles, and into all that stands on it. They come out of that.
#[test]
fn crashes_all_over_the_island_end_well() {
    let island = land().island;
    let one = |i: usize| {
        let part = |x: f32| (i as f32 * x + 0.1).fract();
        let mass = [HATCHLING, 0.2 * ADULT, 0.5 * ADULT, ADULT][i % 4];
        let (size, unit) = (size_of(mass), (9.81 * size_of(mass)).sqrt());
        let at = |x: f64, z: f64| f64::from(island.height(x, z).max(island.water(x, z).unwrap_or(f32::MIN)));
        let (x, z) = (f64::from(part(0.732) - 0.5) * 5000.0, f64::from(part(0.549) - 0.5) * 5000.0);
        // Dives from high up, and flights low over the land.
        let (high, steep) = if i.is_multiple_of(3) { (30.0, 0.05) } else { (110.0, 0.3 + 1.1 * part(0.414)) };
        let mut sim = simulation();
        sim.step(&[order(1, Command::Join)]);
        sim.step(&[order(1, Command::SetMass(mass)), order(1, Command::Move(DVec3::new(x, at(x, z) + high * far(mass), z)))]);
        let way = Quat::from_rotation_y(part(0.618) * TAU) * Vec3::NEG_Z;
        let down = way * steep.cos() - Vec3::Y * steep.sin();
        let (mut hit, mut limp, mut hardest, mut deepest, mut after) = (0.0f32, 0, 0.0f32, 0.0f64, 0);
        for _ in 0..60 * 24 {
            // After a crash the player wants up and back.
            let aim = if after > 0 { (Vec3::Y - way).normalize() } else { down };
            sim.step(&[order(
                1,
                Command::Steer(Steer { aim, ahead: 1.0, walk: -way, up: if after > 60 { 1.0 } else { 0.0 }, ..Default::default() }),
            )]);
            let snapshot = sim.snapshot();
            let dragon = snapshot.of(PlayerId(1)).unwrap();
            assert!(dragon.pose.position.is_finite() && dragon.velocity.is_finite() && dragon.fight.life >= 0.09, "{i}: {dragon:?}");
            hit = hit.max(dragon.hit / unit);
            limp += u32::from(dragon.tumbles);
            hardest = hardest.max(1.0 - dragon.fight.life);
            after += u32::from(after > 0 || hit > 3.0);
            let p = dragon.pose.position;
            deepest = deepest.max((island.floor(p + DVec3::Y * 3.0) - p.y) / f64::from(size));
        }
        let snapshot = sim.snapshot();
        let dragon = snapshot.of(PlayerId(1)).unwrap();
        let high = (dragon.pose.position.y - at(dragon.pose.position.x, dragon.pose.position.z)) as f32 / size;
        let free = dragon.pose.mode == Mode::Air && !dragon.tumbles && dragon.velocity.y > 0.0 && high > 5.0;
        (hit, limp as f32 / 60.0 / size.sqrt(), hardest, deepest, free || after == 0, high)
    };
    let all: Vec<_> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..12)
            .map(|k| {
                s.spawn({
                    let one = &one;
                    move || (0..8).map(|i| (12 * i + k, one(12 * i + k))).collect::<Vec<_>>()
                })
            })
            .collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
    });
    let crashes = all.iter().filter(|(_, one)| one.1 > 0.0).count();
    let worst = all.iter().map(|(_, one)| one.2).fold(0.0, f32::max);
    println!("{crashes} of {} crash, the worst takes {worst:.2} of its health", all.len());
    assert!(crashes > all.len() / 3 && (0.2..=0.91).contains(&worst));
    for (i, (hit, limp, _, deepest, free, high)) in all {
        assert!(limp < 6.0 && deepest < 0.6, "{i}: limp for {limp:.1} s, {deepest:.2} sizes deep");
        assert!(free, "{i} hits something with {hit:.1} and never gets away, {high:.1} sizes high");
    }
}

/// A graze hurts nobody, a dive into the ground does a lot, and even one after the other never beats a dragon.
#[test]
fn crashes_hurt_and_never_beat_anybody() {
    let island = land().island;
    let meadow = island.place("meadow").unwrap();
    for mass in [HATCHLING, ADULT] {
        let mut sim = begin(NewDragon { new_mass: mass, appears_at: "meadow".into() });
        sim.step(&[order(1, Command::Join)]);
        let mut fall = |high: f64, aim: Vec3| {
            sim.step(&[order(1, Command::Move(meadow + DVec3::Y * high * far(mass)))]);
            let before = sim.snapshot().of(PlayerId(1)).unwrap().fight.life;
            let mut touched = 0;
            while touched < 60 {
                sim.step(&[order(1, Command::Steer(Steer { aim, ahead: 1.0, ..Default::default() }))]);
                let snapshot = sim.snapshot();
                touched += u32::from(touched > 0 || snapshot.of(PlayerId(1)).unwrap().hit > 0.1);
            }
            let life = sim.snapshot().of(PlayerId(1)).unwrap().fight.life;
            (before - life, life)
        };
        let (graze, _) = fall(14.0, Vec3::new(0.0, -0.08, -1.0));
        let (dive, _) = fall(120.0, Vec3::new(0.0, -1.0, -0.5));
        println!("{mass} kg: a graze takes {graze:.3}, a dive {dive:.2}");
        assert!(graze <= 0.0 && (0.2..0.6).contains(&dive), "{graze} {dive}");
        for _ in 0..5 {
            let (_, life) = fall(120.0, Vec3::new(0.0, -1.0, -0.5));
            assert!(life >= 0.09, "{life} left");
        }
        assert!(!sim.snapshot().of(PlayerId(1)).unwrap().fight.beaten);
    }
}

#[test]
fn nonsense_from_a_client_changes_nothing() {
    let mut sim = simulation();
    sim.step(&[order(1, Command::Join)]);
    sim.step(&[
        steer(1, Vec3::NAN),
        steer(1, Vec3::X * 1e9),
        order(1, Command::Steer(Steer { ahead: f32::INFINITY, up: f32::NAN, ..Default::default() })),
        order(1, Command::SetMass(f32::NAN)),
        order(1, Command::Move(DVec3::INFINITY)),
        order(1, Command::SetHour(f32::NAN)),
        order(9, Command::Leave),
    ]);
    let dragon = sim.snapshot().of(PlayerId(1)).unwrap().clone();
    assert!(dragon.pose.position.is_finite() && dragon.velocity.length() < 100.0 && dragon.mass == HATCHLING);
    assert!(sim.snapshot().hour.is_finite());
}

#[test]
fn nobody_gets_out_of_the_world_and_back_without_numbers() {
    for to in
        [DVec3::new(0.0, -1e40, -5000.0), DVec3::new(0.0, 1e40, -5000.0), DVec3::new(-1e300, 0.0, 1e300), DVec3::new(1.7e7, 50.0, 0.0)]
    {
        for (mass, aim) in [(HATCHLING, Vec3::ZERO), (ADULT, Vec3::ZERO), (ADULT, Vec3::NEG_Z)] {
            for (up, ahead) in [(-1.0, 0.0), (-1.0, 1.0), (1.0, 0.0), (0.0, 0.0)] {
                let mut sim = simulation();
                sim.step(&[order(1, Command::Join), order(1, Command::SetMass(mass))]);
                sim.step(&[order(1, Command::Move(to)), order(1, Command::Steer(Steer { aim, up, ahead, ..Default::default() }))]);
                for _ in 0..120 {
                    sim.step(&[]);
                    let now = sim.snapshot();
                    let me = now.of(PlayerId(1)).unwrap();
                    let fine = me.pose.position.is_finite() && me.velocity.is_finite() && me.pose.position.abs().max_element() < 1e4;
                    assert!(fine, "{to}, {mass} kg, {aim} {up} {ahead}: {:?} {:?}", me.pose.position, me.velocity);
                }
            }
        }
    }
}

#[test]
fn no_wind_carries_a_dragon() {
    let island = land().island;
    // In front of the sea cliffs, over warm rock at noon, and high up.
    for (place, high) in [("cliffs", 60.0), ("plateau", 120.0), ("summit", 400.0)] {
        for mass in [HATCHLING, YOUNG, ADULT] {
            let mut sim = simulation();
            sim.step(&[order(1, Command::Join), order(1, Command::SetHour(13.0))]);
            let start = island.place(place).unwrap() + DVec3::Y * high * far(mass);
            sim.step(&[order(1, Command::SetMass(mass)), order(1, Command::Move(start))]);
            let ahead = (sim.snapshot().of(PlayerId(1)).unwrap().pose.turn * Vec3::NEG_Z).with_y(0.0).normalize();
            let mut go = |steer: Steer, seconds: usize| {
                let from = sim.snapshot().of(PlayerId(1)).unwrap().pose.position;
                for _ in 0..seconds * 60 {
                    sim.step(&[order(1, Command::Steer(steer))]);
                }
                let moved = (sim.snapshot().of(PlayerId(1)).unwrap().pose.position - from).as_vec3();
                (moved.dot(ahead), moved.dot(ahead.cross(Vec3::Y)), moved.y)
            };
            // Straight ahead and level, and then it brakes and stands in the air.
            let still = Steer { aim: ahead, ..Default::default() };
            let (along, aside, up) = go(Steer { ahead: 1.0, ..still }, 6);
            println!("{place}: {mass} kg flies {along:.0} m ahead, {aside:.1} m aside and {up:.1} m up");
            assert!(along > 100.0 && aside.abs() < 0.03 * along && up.abs() < 0.03 * along, "{place}: {mass} kg drifts away");
            go(Steer { ahead: -1.0, ..still }, 2);
            go(still, 6);
            let (along, aside, up) = go(still, 8);
            let far = along.hypot(aside);
            assert!(f64::from(far) < 1.5 * self::far(mass), "{place}: {mass} kg drifts {far:.1} m while it stands in the air");
            // It sinks there by itself, and just as fast everywhere.
            let sinks = -up / 8.0 / (9.81 * size_of(mass)).sqrt();
            assert!((0.4..0.6).contains(&sinks), "{place}: {mass} kg sinks with {sinks:.2} units while it stands in the air");
        }
    }
}

#[test]
fn whoever_appears_in_the_nest_stands_in_the_cave() {
    let island = land().island;
    for mass in [HATCHLING, 0.15 * ADULT, YOUNG] {
        let mut sim = simulation();
        sim.step(&[order(1, Command::Join)]);
        sim.step(&[order(1, Command::SetMass(mass))]);
        for _ in 0..300 {
            sim.step(&[]);
        }
        let resting = sim.snapshot().of(PlayerId(1)).unwrap().clone();
        let p = resting.pose.position;
        assert!(resting.pose.mode == Mode::Ground && island.in_cave(p) && resting.velocity.length() < 0.1, "{resting:?}");
        assert!(f64::from(island.height(p.x, p.z)) > p.y + 5.0, "the rock is above it");
        // Walls and roof hold, even if it runs and jumps against them.
        for i in 0..600 {
            let aim = -island.info.cave.out;
            let up = if i % 90 < 40 { 1.0 } else { 0.0 };
            sim.step(&[order(1, Command::Steer(Steer { aim, walk: aim, ahead: 1.0, up, burst: true }))]);
            let p = sim.snapshot().of(PlayerId(1)).unwrap().pose.position;
            assert!(island.in_cave(p) || p.y > below(&island, p) - 0.1, "{mass} kg, {p}");
        }
    }
}

#[test]
fn whoever_outgrows_the_nest_is_in_front_of_it() {
    let island = land().island;
    let nest = island.place("nest").unwrap() + DVec3::Y;
    for mass in [0.9 * ADULT, ADULT] {
        let mut sim = simulation();
        sim.step(&[order(1, Command::Join)]);
        assert!(island.in_cave(sim.snapshot().of(PlayerId(1)).unwrap().pose.position));
        // It grows in there, and later it asks for the way back.
        for command in [Command::SetMass(mass), Command::Move(nest)] {
            sim.step(&[order(1, command)]);
            for _ in 0..300 {
                sim.step(&[]);
                let dragon = sim.snapshot().of(PlayerId(1)).unwrap().clone();
                let p = dragon.pose.position;
                assert!(dragon.pose.mode == Mode::Air && !island.in_cave(p), "{mass} kg: {:?} at {p}", dragon.pose.mode);
                assert!(p.y > below(&island, p), "{mass} kg is in the rock at {p}");
            }
        }
    }
}

/// What the game begins with, from `NewDragon` in the ontology.
#[test]
fn the_game_starts_on_solid_ground_from_where_one_can_fly() {
    let island = land().island;
    let start = Definitions::read(&assets().join("data")).unwrap().new_dragon;
    let place = island.place(&start.appears_at).expect("a place of the island");
    // Towards the sea, and half to the left and to the right of it. Inland there are trees and a slope.
    for turn in [-1.0, 0.0, 1.0] {
        let mut sim = begin(start.clone());
        sim.step(&[order(1, Command::Join)]);
        for _ in 0..600 {
            sim.step(&[]);
        }
        let rests = sim.snapshot().of(PlayerId(1)).unwrap().clone();
        assert!(rests.mass == start.new_mass && rests.pose.mode == Mode::Ground && rests.velocity.length() < 0.1, "{rests:?}");
        assert!(rests.pose.position.distance(place) < 10.0, "it slid to {}", rests.pose.position);
        // Run, leap and beat the wings.
        let aim = Quat::from_rotation_y(turn * TAU / 8.0) * island.info.cave.out;
        for i in 0..900 {
            let up = if i < 120 { 0.0 } else { 1.0 };
            sim.step(&[order(1, Command::Steer(Steer { aim, walk: aim, ahead: 1.0, up, burst: true }))]);
        }
        let flies = sim.snapshot().of(PlayerId(1)).unwrap().clone();
        let above = flies.pose.position.y - below(&island, flies.pose.position);
        assert!(flies.pose.mode == Mode::Air && above > 5.0, "towards {aim} it is {:?}, {above:.0} m up", flies.pose.mode);
    }
}

/// The first minute of a hatchling: out of the nest, and down to the beach on its own wings.
#[test]
fn a_hatchling_leaps_from_the_nest_and_flies() {
    let island = land().island;
    let out = island.info.cave.out;
    let mut sim = simulation();
    sim.step(&[order(1, Command::Join)]);
    let start = sim.snapshot().of(PlayerId(1)).unwrap().pose.position;
    let (mut flew, mut far) = (0, 0.0f64);
    for i in 0..1500 {
        let up = if i > 240 && i < 330 { 1.0 } else { 0.0 };
        sim.step(&[order(1, Command::Steer(Steer { aim: out, walk: out, ahead: 1.0, up, burst: i < 700 }))]);
        let dragon = sim.snapshot().of(PlayerId(1)).unwrap().clone();
        flew += i32::from(dragon.pose.mode == Mode::Air);
        far = far.max(dragon.pose.position.distance(start));
    }
    assert!(flew > 700 && far > 100.0, "{flew} ticks in the air, {far:.0} m away");
}
