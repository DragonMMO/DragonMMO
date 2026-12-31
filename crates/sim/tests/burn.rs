//! Checks what fire does to the land and to trees, on the real island.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use dragon_core::PlayerId;
use dragon_core::glam::{DVec3, Vec3};
use flight::Mind;
use flight::anatomy::{ADULT, HATCHLING};
use protocol::{Command, Order, Steer};
use sim::{Land, Reflexes, Save, Simulation, Spray, Start};
use world::burns::{Burns, SQUARE, Square};
use world::island::Island;
use world::nature::Nature;
use world::trunks::Trunks;

const ME: PlayerId = PlayerId(1);

fn assets() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
}

fn land() -> Land {
    static LAND: OnceLock<Land> = OnceLock::new();
    let read = || {
        let island = Arc::new(Island::load(&assets().join("island")).expect("make it with `tools island`"));
        let nature: Nature = world::read_text(assets().join("data/nature.ron")).unwrap();
        Land { trunks: Arc::new(Trunks::new(&island, &nature)), island }
    };
    LAND.get_or_init(read).clone()
}

fn order(command: Command) -> Order {
    Order { player: ME, command }
}

/// A dragon that stands somewhere.
fn simulation(mass: f32, x: f64, z: f64) -> Simulation {
    let data = assets().join("data");
    let mind = Reflexes(Arc::new(Mind::load(data.join("flight.mind")).unwrap()));
    let read = |name: &str| data.join(name);
    let spray: Spray = world::read_text(read("breath.ron")).unwrap();
    let start = Start { mass, place: "meadow".into() };
    let (poses, weather) = (world::read_text(read("poses.ron")).unwrap(), world::read_text(read("weather.ron")).unwrap());
    let mut sim = Simulation::new(land(), weather, mind, poses, start, spray, Default::default());
    let y = f64::from(land().island.height(x, z)) + 4.0;
    sim.step(&[order(Command::Join), order(Command::Move(DVec3::new(x, y, z)))]);
    sim
}

/// Breathes for some seconds and then lets time pass, while a client follows. Gives what it knows.
fn breathe(sim: &mut Simulation, aim: Vec3, seconds: f32, then: f32, client: &mut Burns) {
    for i in 0..((seconds + then) * 60.0) as usize {
        let on = i < (seconds * 60.0) as usize;
        sim.step(&[order(Command::Steer(Steer { aim, ..Default::default() })), order(Command::Breathe(on))]);
        let snapshot = protocol::through_bytes(&sim.snapshot()).unwrap();
        client.follow(&snapshot.lit, snapshot.tick);
    }
}

/// The middles of all squares that burned.
fn burned(burns: &Burns) -> Vec<[f64; 2]> {
    let mut all = Vec::new();
    for (number, page) in burns.pages() {
        let side = world::burns::PAGE as u32;
        let (px, pz) = (u32::from(number) % world::burns::PAGES as u32 * side, u32::from(number) / world::burns::PAGES as u32 * side);
        for (i, _) in page.marks.iter().enumerate().filter(|(_, mark)| mark.burned()) {
            let i = i as u32;
            all.push(Square((pz + i / side) * world::burns::ROW as u32 + px + i % side).middle());
        }
    }
    all
}

#[test]
fn grass_burns_where_the_breath_goes_and_a_little_farther() {
    let place = land().island.place("meadow").unwrap();
    for (mass, most) in [(ADULT, 75.0), (HATCHLING, 25.0)] {
        let mut sim = simulation(mass, place.x, place.z);
        let mut client = Burns::default();
        // It turns there first, or its breath would sweep over a quarter of a circle.
        let aim = Vec3::new(0.0, -0.35, -1.0);
        breathe(&mut sim, aim, 0.0, 4.0, &mut client);
        assert!(client.is_empty());
        breathe(&mut sim, aim, 2.0, 12.0, &mut client);
        assert_eq!(&client, sim.burns(), "a client doesn't know the same");
        let all = burned(sim.burns());
        let area = all.len() as f32 * SQUARE * SQUARE;
        let side =
            |i: usize| all.iter().map(|at| at[i] - [place.x, place.z][i]).fold([1e9f64, -1e9], |[low, high], x| [low.min(x), high.max(x)]);
        println!("{mass} kg: {area} m², x {:?} z {:?}", side(0), side(1));
        assert!(area > if mass == ADULT { 60.0 } else { 2.0 } && area < 500.0, "{area} m²");
        for [x, z] in all {
            assert!(z < place.z + 8.0 && (x - place.x).hypot(z - place.z) < most, "{x} {z} is not where it breathed");
        }
        // It is out after a while.
        let before = burned(sim.burns()).len();
        breathe(&mut sim, Vec3::NEG_Z, 0.0, 10.0, &mut client);
        assert!(burned(sim.burns()).len() < before + before / 50, "it still creeps on");
    }
}

#[test]
fn water_and_sand_do_not_carry_fire() {
    let island = land().island;
    let place = island.place("beach").unwrap();
    // The way to the sea.
    let ways = (0..16).map(|i| (f64::from(i) * std::f64::consts::TAU / 16.0).sin_cos());
    let (x, z) = ways
        .min_by(|a, b| {
            island.height(place.x + a.0 * 40.0, place.z + a.1 * 40.0).total_cmp(&island.height(place.x + b.0 * 40.0, place.z + b.1 * 40.0))
        })
        .unwrap();
    let mut sim = simulation(ADULT, place.x, place.z);
    let mut client = Burns::default();
    let aim = Vec3::new(x as f32, -0.25, z as f32);
    breathe(&mut sim, aim, 4.0, 2.0, &mut client);
    for [x, z] in burned(sim.burns()) {
        assert!(island.water(x, z).is_none_or(|level| level <= island.height(x, z)), "the sea burns at {x} {z}");
    }
}

#[test]
fn a_tree_in_the_fire_burns() {
    let land = land();
    let near = land.island.place("beach").unwrap() + DVec3::new(60.0, 0.0, -60.0);
    let mut crowns: Vec<_> = land.trunks.crowns(near).copied().collect();
    for i in 0..400 {
        let turn = f64::from(i) * 2.4;
        crowns.extend(land.trunks.crowns(near + DVec3::new(turn.cos(), 0.0, turn.sin()) * f64::from(i) * 0.8));
    }
    let crown = crowns.into_iter().find(|crown| (14.0..24.0).contains(&crown.height)).expect("a tree of the usual size");
    // The dragon stands beside it and looks up into the leaves.
    let from = [0.0f64, 1.6, 3.1, 4.7].map(|turn| crown.foot.as_dvec3() + DVec3::new(turn.sin(), 0.0, turn.cos()) * 24.0);
    let lit = from.into_iter().any(|from| {
        let mut sim = simulation(ADULT, from.x, from.z);
        let mouth = sim.snapshot().of(ME).unwrap().pose.position;
        let aim = (crown.foot.as_dvec3() + DVec3::Y * f64::from(crown.height) * 0.6 - mouth).as_vec3().normalize();
        // First it turns there.
        let mut client = Burns::default();
        breathe(&mut sim, aim, 0.0, 3.0, &mut client);
        breathe(&mut sim, aim, 3.0, 1.0, &mut client);
        let bytes = sim.save().to_bytes();
        let mut other = simulation(ADULT, from.x, from.z);
        other.load(&Save::from_bytes(&bytes).unwrap());
        assert_eq!(sim.burns(), other.burns());
        for _ in 0..60 {
            sim.step(&[]);
            other.step(&[]);
        }
        assert_eq!(sim.burns(), other.burns(), "it burns in another way after a save");
        sim.burns().tree(crown.tree).is_some_and(|tree| tree.at.y > 2.0 && tree.reach > 5.0)
    });
    assert!(lit, "no side of the tree catches fire");
}
