//! The simulation without a window, on the real island.

use std::f32::consts::TAU;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use defs::{Definitions, NewDragon};
use dragon_core::PlayerId;
use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::Mind;
use flight::anatomy::{ADULT, HATCHLING, size_of};
use protocol::{Command, Mode, Order, Steer};
use sim::{Land, Reflexes, Save, SaveError, Simulation};
use world::island::Island;
use world::nature::{Nature, Sort};
use world::trunks::Trunks;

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
    let land = LAND.get_or_init(|| {
        let island = Arc::new(Island::load(&assets().join("island")).expect("make it with `tools island`"));
        Land { trunks: Arc::new(Trunks::new(&island, &nature())), island }
    });
    land.clone()
}

fn nature() -> Nature {
    world::nature::Nature::read(&assets().join("data")).unwrap()
}

/// A new dragon hatches in the nest.
fn simulation() -> Simulation {
    begin(NewDragon { new_mass: HATCHLING, appears_at: "nest".into() })
}

fn begin(new_dragon: NewDragon) -> Simulation {
    static MIND: OnceLock<Reflexes> = OnceLock::new();
    let read = || Mind::read(&std::fs::read(assets().join("data/flight.mind")).unwrap()).expect("make it with `trainer learn`");
    let reflexes = MIND.get_or_init(|| Reflexes(Arc::new(read()))).clone();
    let mut numbers = Definitions::read(&assets().join("data")).unwrap();
    numbers.new_dragon = new_dragon;
    Simulation::new(land(), reflexes, numbers)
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
/// a dragon or a drop of fire, shows only here: a save with one more number in it is longer.
#[test]
fn a_save_is_as_long_as_its_version_was() {
    let mut numbers = Definitions::read(&assets().join("data")).unwrap();
    numbers.flocks = vec![defs::Flock { rams: 0, ewes: 1, lambs: 0, ..numbers.flocks[0] }];
    let mind = Reflexes(Arc::new(Mind::load(assets().join("data/flight.mind")).unwrap()));
    let mut sim = Simulation::new(land(), mind, numbers);
    sim.step(&[order(1, Command::Join), order(1, Command::Move(DVec3::new(0.0, 900.0, 0.0))), order(1, Command::Breathe(true))]);
    (0..5).for_each(|_| sim.step(&[]));
    let length = sim.save().to_bytes().len();
    let why = "If what a save holds has changed, raise saveVersion in ontology/data/world.jsonld, and then write both numbers here";
    assert_eq!((Save::VERSION, length), (14, 1521), "{why}");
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
    newer[0] = 13;
    let error = Save::from_bytes(&newer).unwrap_err().to_string();
    assert!(error.contains("has version 13") && error.contains("reads 14"), "{error}");
}

#[test]
fn swimming_in_the_lake_refills_water_but_the_sea_and_flight_do_not() {
    let mut sim = simulation();
    sim.step(&[order(1, Command::Join)]);
    let start = sim.snapshot().of(PlayerId(1)).unwrap().water;
    let mut visit = |at| {
        sim.step(&[order(1, Command::Move(at)), order(1, Command::Steer(Steer::default()))]);
        for _ in 0..180 {
            sim.step(&[]);
        }
        let shown = sim.snapshot();
        let me = shown.of(PlayerId(1)).unwrap();
        (me.pose.mode, me.water)
    };
    let island = land().island;
    let lake = &island.info.lake;
    let surface = DVec3::new(lake.middle[0].into(), lake.level.into(), lake.middle[1].into());
    let (mode, air) = visit(surface + DVec3::Y * 100.0);
    assert_eq!(mode, Mode::Air);
    assert!(air < start);
    let (mode, sea) = visit(DVec3::new(-2900.0, 0.0, -2900.0));
    assert_eq!(mode, Mode::Water);
    assert!(sea < air);
    let (mode, fresh) = visit(surface);
    assert_eq!(mode, Mode::Water);
    assert_eq!(fresh, 1.0);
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
        for _ in 0..240 {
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
    let mut giants: Vec<_> = island.objects.iter().filter(|object| kind(object.kind).sort == Sort::Grand).collect();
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

#[test]
fn a_dive_at_the_sea_ends_above_it() {
    let island = land().island;
    // Where the sea is deep, the ground below it is no help.
    let (x, z) = (0.0, 3900.0);
    let level = f64::from(island.water(x, z).expect("the sea"));
    assert!(level - f64::from(island.height(x, z)) > 20.0);
    for mass in [HATCHLING, YOUNG, ADULT] {
        let unit = (9.81 * size_of(mass)).sqrt();
        let mut sim = simulation();
        sim.step(&[order(1, Command::Join)]);
        sim.step(&[order(1, Command::SetMass(mass)), order(1, Command::Move(DVec3::new(x, level + 250.0 * far(mass), z)))]);
        let ahead = sim.snapshot().of(PlayerId(1)).unwrap().pose.turn * Vec3::NEG_Z;
        let down = order(1, Command::Steer(Steer { aim: ahead.with_y(-1.5), ahead: 1.0, ..Default::default() }));
        let (mut fastest, mut last) = (0.0f32, Vec3::ZERO);
        for _ in 0..60 * 60 {
            sim.step(std::slice::from_ref(&down));
            let snapshot = sim.snapshot();
            let dragon = snapshot.of(PlayerId(1)).unwrap();
            if dragon.pose.mode != Mode::Air {
                break;
            }
            last = dragon.velocity;
            fastest = fastest.max(-last.y);
        }
        println!("{mass} kg sank at {fastest:.0} m/s and met the water at {:.1} m/s", -last.y);
        assert!(fastest > 5.0 * unit, "{mass} kg did not dive");
        assert!(-last.y < 2.0 * unit, "{mass} kg fell into the sea at {} m/s", -last.y);
    }
}

/// Whoever only holds keys and never looks where it flies still gets over hills and past cliffs.
#[test]
fn it_looks_after_itself_on_its_way() {
    let island = land().island;
    let crashes = |up: f32, i: usize| {
        let part = |x: f64| (i as f64 * x + 0.21).fract();
        let mass = [HATCHLING, 0.2 * ADULT, 0.5 * ADULT, ADULT][i % 4];
        let (x, z) = ((part(0.732) - 0.5) * 5000.0, (part(0.549) - 0.5) * 5000.0);
        let at = DVec3::new(x, f64::from(island.height(x, z).max(0.0)) + 40.0 * far(mass), z);
        let mut sim = simulation();
        sim.step(&[order(1, Command::Join)]);
        sim.step(&[order(1, Command::SetMass(mass)), order(1, Command::Move(at))]);
        let aim = Quat::from_rotation_y(part(0.618) as f32 * TAU) * Vec3::NEG_Z;
        let mut hit = 0.0f32;
        for tick in 0..60 * 16 {
            // The first moments belong to the place that it was put in.
            let up = if tick < 240 { 0.0 } else { up };
            sim.step(&[order(1, Command::Steer(Steer { aim, ahead: 1.0, up, ..Default::default() }))]);
            hit = if tick < 240 { 0.0 } else { hit.max(sim.snapshot().of(PlayerId(1)).unwrap().hit) };
        }
        hit > 4.0 * (9.81 * size_of(mass)).sqrt()
    };
    for (name, up) in [("flies on", 0.0), ("goes down", -1.0)] {
        let failed: usize = std::thread::scope(|s| {
            let crashes = &crashes;
            let threads = [0, 1, 2, 3].map(|k| s.spawn(move || (0..12).filter(|i| crashes(up, 4 * i + k)).count()));
            threads.into_iter().map(|thread| thread.join().unwrap()).sum()
        });
        println!("{failed} of 48 crash while it {name}");
        assert!(failed <= 2, "{failed} of 48 crash while it {name}");
    }
}

#[test]
fn dives_all_over_the_island_end_well() {
    let island = land().island;
    let (mut dives, mut crashes, mut fastest) = (0, 0, 0.0f32);
    for i in 0..48 {
        let part = |x: f32| (i as f32 * x + 0.1).fract();
        let mass = [HATCHLING, 0.2 * ADULT, 0.5 * ADULT, ADULT][i % 4];
        let unit = (9.81 * size_of(mass)).sqrt();
        let at = |x: f64, z: f64| f64::from(island.height(x, z).max(island.water(x, z).unwrap_or(f32::MIN)));
        let (x, z) = (f64::from(part(0.732) - 0.5) * 5000.0, f64::from(part(0.549) - 0.5) * 5000.0);
        // High above everything near, so that each dive has a beginning.
        let around = (0..16).map(|k| (f64::from(k % 4) - 1.5, f64::from(k / 4) - 1.5));
        let top = around.map(|(a, b)| at(x + a * 60.0, z + b * 60.0)).fold(f64::MIN, f64::max);
        let mut sim = simulation();
        sim.step(&[order(1, Command::Join)]);
        sim.step(&[order(1, Command::SetMass(mass)), order(1, Command::Move(DVec3::new(x, top + 150.0 * far(mass), z)))]);
        let (yaw, steep) = (part(0.618) * TAU, 0.5 + 0.8 * part(0.414));
        let way = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
        let (down, level) = (way * steep.cos() - Vec3::Y * steep.sin(), way);
        // Every second player never looks up again.
        let looks_up = if i % 2 == 0 { u32::MAX } else { (60.0 * (3.0 + 3.0 * part(0.255)) * size_of(mass).sqrt()) as u32 };
        let mut hit = 0.0f32;
        for tick in 0..600 {
            let aim = if tick < looks_up { down } else { level };
            sim.step(&[order(1, Command::Steer(Steer { aim, ahead: 1.0, ..Default::default() }))]);
            let snapshot = sim.snapshot();
            let dragon = snapshot.of(PlayerId(1)).unwrap();
            fastest = fastest.max(dragon.velocity.length() / unit);
            hit = hit.max(dragon.hit / unit);
        }
        dives += 1;
        if hit > 3.0 {
            println!("{mass:.0} kg from {x:.0} {z:.0}, {:.0}° down, hits something with {hit:.1} units", steep.to_degrees());
            crashes += 1;
        }
    }
    println!("{crashes} of {dives} dives crash, the fastest had {fastest:.1} units");
    assert!(fastest > 18.0, "nobody dived");
    assert!(crashes <= 4, "{crashes} of {dives} dives crash");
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
            // Straight ahead and level, and then it stands in the air.
            let still = Steer { aim: ahead, ..Default::default() };
            let (along, aside, up) = go(Steer { ahead: 1.0, ..still }, 6);
            println!("{place}: {mass} kg flies {along:.0} m ahead, {aside:.1} m aside and {up:.1} m up");
            assert!(along > 100.0 && aside.abs() < 0.03 * along && up.abs() < 0.03 * along, "{place}: {mass} kg drifts away");
            go(still, 8);
            let (along, aside, up) = go(still, 8);
            let far = along.hypot(aside).hypot(up);
            assert!(f64::from(far) < 1.5 * self::far(mass), "{place}: {mass} kg drifts {far:.1} m while it stands in the air");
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
