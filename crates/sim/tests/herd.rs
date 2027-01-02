//! Herds of animals without a window, on the real island.

mod pastures;

use std::path::Path;
use std::sync::{Arc, OnceLock};

use defs::{Definitions, FormName, NewDragon};
use dragon_core::PlayerId;
use dragon_core::glam::{DVec2, DVec3, Vec3Swizzles};
use flight::Mind;
use flight::anatomy::ADULT;
use protocol::animal::Doing;
use protocol::{Animal, Command, Order};
use sim::pasture::{Homes, Pasture};
use sim::{Land, Reflexes, Save, Simulation};
use world::island::Island;
use world::trunks::Trunks;

use crate::pastures::{HERDS, Herd, herds};

/// Its number never changes, see `ontology/creature-numbers.txt`.
const DEER: u32 = 1;

fn assets() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
}

fn land() -> Land {
    static LAND: OnceLock<Land> = OnceLock::new();
    let land = LAND.get_or_init(|| {
        let island = Arc::new(Island::load(&assets().join("island")).expect("make it with `tools island`"));
        Land { trunks: Arc::new(Trunks::new(&island, &world::nature::Nature::read(&assets().join("data")).unwrap())), island }
    });
    land.clone()
}

fn defs() -> Definitions {
    Definitions::read(&assets().join("data")).unwrap()
}

fn pasture(herd: &Herd) -> DVec2 {
    DVec2::from(herd.at)
}

/// Only with one of the herds.
fn begin(number: usize) -> Simulation {
    let mind = Mind::read(&std::fs::read(assets().join("data/flight.mind")).unwrap()).expect("make it with `trainer learn`");
    let new_dragon = NewDragon { new_mass: ADULT, appears_at: "nest".into() };
    let mut numbers = Definitions::read(&assets().join("data")).unwrap();
    numbers.new_dragon = new_dragon;
    let homes = Homes { herds: herds(&numbers, &HERDS[number..=number]), ..Default::default() };
    Simulation::with_homes(land(), Reflexes(Arc::new(mind)), numbers, homes)
}

fn order(command: Command) -> Order {
    Order { player: PlayerId(1), command }
}

fn middle(all: &[Animal]) -> DVec2 {
    all.iter().map(|sheep| sheep.position.xz()).sum::<DVec2>() / all.len() as f64
}

/// Runs a test on every herd at the same time.
fn each(test: impl Fn(usize) + Sync) {
    std::thread::scope(|s| {
        (0..HERDS.len()).for_each(|number| {
            _ = s.spawn({
                let test = &test;
                move || test(number)
            })
        })
    });
}

/// On dry ground and beside all trunks.
fn stands_well(all: &[Animal], who: usize) {
    let Land { island, trunks } = land();
    for sheep in all {
        let p = sheep.position;
        assert!((p.y - island.floor(p + DVec3::Y)).abs() < 0.01, "herd {who}: {p} is not on the ground");
        let deep = island.water(p.x, p.z).map_or(0.0, |level| f64::from(level) - p.y);
        assert!(deep < 0.2, "herd {who}: {p} is {deep:.1} m under water");
        assert!(trunks.near(p + DVec3::Y * 0.5).is_none_or(|(far, _)| far > 0.0), "herd {who}: {p} is in a tree");
    }
}

/// How many sheep are partly inside another one.
fn overlap(all: &[Animal]) -> usize {
    let near = |a: &Animal| all.iter().any(|b| a.id != b.id && a.position.distance(b.position) < 0.4);
    all.iter().filter(|sheep| near(sheep)).count()
}

#[test]
fn a_herd_grazes_in_peace_and_stays_on_its_pasture() {
    each(|number| {
        let mut sim = begin(number);
        let herd = &HERDS[number];
        let first = sim.snapshot().animals;
        let creature = defs().creature(herd.creature).unwrap();
        let count = |form| first.iter().filter(|animal| animal.creature == creature && animal.form == form).count() as u32;
        assert_eq!(FormName::ALL.map(count), [herd.males, herd.females, herd.young]);
        let (mut grazing, mut seen) = (0, 0);
        for tick in 0..6 * 60 * 60 {
            sim.step(&[]);
            if tick % 60 == 0 {
                let now = sim.snapshot().animals;
                stands_well(&now, number);
                assert_eq!(overlap(&now), 0, "herd {number}");
                for sheep in &now {
                    let away = sheep.position.xz().distance(pasture(herd));
                    assert!(away < herd.roam_metres + 6.0, "herd {number}: one is {away:.0} m away");
                    assert!(sheep.pace < 3.0 && sheep.doing != Doing::Flee);
                    grazing += u32::from(sheep.doing == Doing::Graze);
                    seen += 1;
                }
            }
        }
        let last = sim.snapshot().animals;
        let moved = first.iter().zip(&last).filter(|(a, b)| a.position.distance(b.position) > 4.0).count();
        let share = f64::from(grazing) / f64::from(seen);
        println!("herd {number}: grazes {:.0} % of the time, {moved} of {} are elsewhere", share * 100.0, last.len());
        assert!((0.5..0.95).contains(&share) && moved * 2 > last.len());
    });
}

#[test]
fn a_herd_looks_up_at_a_dragon_runs_from_it_and_comes_back() {
    each(|number| {
        let mut sim = begin(number);
        let at = middle(&sim.snapshot().animals);
        // First it sits at a distance.
        let there = |far: f64| {
            let ways = (0..24).map(|i| at + DVec2::from_angle(f64::from(i) * 0.26) * far);
            let dry = |p: &DVec2| land().island.water(p.x, p.y).is_none();
            let p = ways.into_iter().find(dry).expect("dry ground");
            DVec3::new(p.x, f64::from(land().island.height(p.x, p.y)) + 1.0, p.y)
        };
        sim.step(&[order(Command::Join)]);
        sim.step(&[order(Command::Move(there(170.0)))]);
        let mut looked = 0;
        for _ in 0..12 * 60 {
            sim.step(&[]);
            let now = sim.snapshot().animals;
            looked = looked.max(now.iter().filter(|sheep| sheep.doing == Doing::Watch && sheep.gaze.length() > 0.9).count());
            assert!(now.iter().all(|sheep| sheep.doing != Doing::Flee), "herd {number} runs from a dragon that only sits there");
        }
        let count = sim.snapshot().animals.len();
        assert!(looked * 2 > count, "herd {number}: only {looked} of {count} looked up");

        // Then it lands beside them.
        let near = there(45.0);
        let away = |all: &[Animal]| all.iter().map(|sheep| sheep.position.distance(near)).fold(f64::MAX, f64::min);
        sim.step(&[order(Command::Move(near))]);
        for _ in 0..2 * 60 {
            sim.step(&[]);
        }
        let now = sim.snapshot().animals;
        assert!(now.iter().all(|sheep| sheep.doing == Doing::Flee), "herd {number}: some don't care");
        for _ in 0..13 * 60 {
            sim.step(&[]);
            stands_well(&sim.snapshot().animals, number);
        }
        let now = sim.snapshot().animals;
        let wide = now.iter().map(|sheep| sheep.position.xz().distance(middle(&now))).fold(0.0, f64::max);
        println!("herd {number}: after 15 s the nearest is {:.0} m away, and they are {wide:.0} m around their middle", away(&now));
        assert!(away(&now) > 55.0, "herd {number}: one is still {:.0} m from the dragon", away(&now));

        // And it leaves.
        sim.step(&[order(Command::Leave)]);
        let (home, roam) = (pasture(&HERDS[number]), HERDS[number].roam_metres);
        let mut minutes = 0;
        loop {
            (0..60 * 60).for_each(|_| sim.step(&[]));
            minutes += 1;
            let now = sim.snapshot().animals;
            stands_well(&now, number);
            let back = now.iter().filter(|sheep| sheep.position.xz().distance(home) < roam + 6.0).count();
            if back == now.len() {
                break;
            }
            let lost: Vec<_> = now.iter().filter(|sheep| sheep.position.xz().distance(home) >= roam + 6.0).map(|s| s.position).collect();
            assert!(minutes < 12, "herd {number}: only {back} of {} are back, lost: {lost:.0?}", now.len());
        }
        println!("herd {number}: all are back after {minutes} minutes");
    });
}

#[test]
fn a_chased_herd_stays_on_dry_ground() {
    each(|number| {
        let mut sim = begin(number);
        sim.step(&[order(Command::Join)]);
        let (mut fastest, mut inside, mut seen) = (0.0f32, 0, 0);
        for tick in 0..90 * 60 {
            let all = sim.snapshot().animals;
            if tick % 180 == 0 {
                // Always from another side.
                let p = middle(&all) + DVec2::from_angle(f64::from(tick / 180) * 2.4) * 30.0;
                let at = DVec3::new(p.x, f64::from(land().island.height(p.x, p.y).max(0.0)) + 25.0, p.y);
                sim.step(&[order(Command::Move(at))]);
            } else {
                sim.step(&[]);
            }
            if tick % 10 == 0 {
                stands_well(&all, number);
                inside += overlap(&all);
                seen += all.len();
            }
            fastest = all.iter().map(|sheep| sheep.pace).fold(fastest, f32::max);
        }
        println!("herd {number}: the fastest ran {fastest:.1} m/s, and {inside} of {seen} times two were in the same place");
        assert!(inside * 50 < seen);
        assert!(fastest > 8.0 && fastest <= defs().temperaments[0].moves.run_speed + 0.01);
    });
}

#[test]
fn a_save_from_before_there_were_deer_gets_them() {
    let mut all = defs();
    all.wildlife.return_seconds = 2.0;
    let mut old = all.clone();
    old.regions.iter_mut().for_each(|region| region.residents.retain(|one| one.creature != DEER));
    let begin = |numbers: &Definitions| {
        let mind = Mind::read(&std::fs::read(assets().join("data/flight.mind")).unwrap()).unwrap();
        Simulation::new(land(), Reflexes(Arc::new(mind)), numbers.clone())
    };
    let mut before = begin(&old);
    before.step(&[]);
    let save = Save::from_bytes(&before.save().to_bytes()).unwrap();
    let mut after = begin(&all);
    after.load(&save);
    let sheep = before.snapshot().animals;
    assert_eq!(after.snapshot().animals, sheep);
    // A herd first looks for a place, and then gets one after the other.
    (0..60 * 60).for_each(|_| after.step(&[]));
    let deer: u32 = after.herds().iter().filter(|herd| herd.creature == DEER).map(Pasture::count).sum();
    let now = after.snapshot().animals;
    let count = now.iter().filter(|sheep| sheep.creature == DEER).count();
    assert!(deer > 0);
    assert_eq!((count, now.len()), (deer as usize, sheep.len() + deer as usize));
    stands_well(&now, 0);
}

#[test]
fn a_save_in_the_middle_of_a_flight_continues_exactly() {
    let mut sim = begin(0);
    let at = middle(&sim.snapshot().animals);
    sim.step(&[order(Command::Join)]);
    let high = f64::from(land().island.height(at.x, at.y)) + 20.0;
    sim.step(&[order(Command::Move(DVec3::new(at.x + 20.0, high, at.y)))]);
    (0..100).for_each(|_| sim.step(&[]));
    assert!(sim.snapshot().animals.iter().any(|sheep| sheep.doing == Doing::Flee));
    let bytes = sim.save().to_bytes();
    // Another world forgets its own herd.
    let mut other = begin(0);
    (0..500).for_each(|_| other.step(&[]));
    other.load(&Save::from_bytes(&bytes).unwrap());
    for _ in 0..1200 {
        sim.step(&[]);
        other.step(&[]);
        assert_eq!(sim.snapshot().animals, other.snapshot().animals);
    }
}
