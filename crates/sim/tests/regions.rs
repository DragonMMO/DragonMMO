//! Herds find their place by luck, somewhere in their region where the ground fits their creature.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use defs::{Area, Definitions, Region, Resident};
use dragon_core::PlayerId;
use dragon_core::glam::{DVec2, Vec3Swizzles};
use flight::Mind;
use protocol::{Command, Order};
use sim::pasture::{Pasture, all, fit};
use sim::{Land, Reflexes, Save, Simulation};
use world::island::Island;
use world::trunks::Trunks;

/// So many worlds are looked at.
const WORLDS: u64 = 24;

fn assets() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
}

fn land() -> Land {
    static LAND: OnceLock<Land> = OnceLock::new();
    let land = LAND.get_or_init(|| {
        let island = Arc::new(Island::load(&assets().join("island")).expect("make it with `tools island`"));
        let nature = world::nature::Nature::read(&assets().join("data")).unwrap();
        Land { trunks: Arc::new(Trunks::new(&island, &nature)), island }
    });
    land.clone()
}

fn defs() -> Definitions {
    Definitions::read(&assets().join("data")).unwrap()
}

fn begin(numbers: Definitions, luck: u64) -> Simulation {
    let mind = Mind::load(assets().join("data/flight.mind")).unwrap();
    Simulation::with_luck(land(), Reflexes(Arc::new(mind)), numbers, luck)
}

/// Looks at many worlds, all at once.
fn worlds(look: impl Fn(u64, Vec<Pasture>) + Sync) {
    let (land, defs) = (land(), defs());
    std::thread::scope(|s| {
        (0..WORLDS).for_each(|luck| {
            _ = s.spawn({
                let (land, defs, look) = (&land, &defs, &look);
                move || look(luck, all(land, defs, luck))
            })
        })
    });
}

#[test]
fn every_herd_finds_a_pasture_that_its_creature_likes() {
    let (land, defs) = (land(), defs());
    let wanted: u32 = defs.regions.iter().flat_map(|region| &region.residents).map(|resident| resident.herds).sum();
    worlds(|luck, pastures| {
        assert_eq!(pastures.len(), wanted as usize, "world {luck}");
        for (i, own) in pastures.iter().enumerate() {
            let region = &defs.regions[own.region as usize];
            let resident = own.resident(&defs.regions).unwrap();
            let creature = &defs.creatures[resident.creature as usize];
            let what = format!("world {luck}, {} of region {} at {}", creature.name, own.region, own.at);
            let inside = |area: &Area| own.at.distance(DVec2::new(area.east, area.south)) + resident.roam_metres <= area.radius + 0.01;
            assert!(region.areas.iter().any(inside), "{what} is not in its region");
            let good = fit(&land, &defs.habitats[creature.habitat as usize], own.at, resident.roam_metres);
            assert!(good >= defs.wildlife.good_ground, "{what}: only {good:.2} of the ground is as it likes it");
            for other in &pastures[..i] {
                let apart = resident.roam_metres + other.resident(&defs.regions).unwrap().roam_metres;
                assert!(other.at.distance(own.at) >= apart, "{what} grazes on the same land as another herd");
            }
        }
    });
}

#[test]
fn another_world_has_its_herds_elsewhere_and_the_same_one_does_not() {
    let (land, defs) = (land(), defs());
    let [one, again, other] = [3, 3, 4].map(|luck| all(&land, &defs, luck));
    assert_eq!(one, again);
    let same = one.iter().zip(&other).filter(|(one, other)| one.at.distance(other.at) < 1.0).count();
    assert_eq!(same, 0);
    // And what stands there are really the animals, close to where they live.
    let snapshot = begin(defs.clone(), 3).snapshot();
    assert!(!snapshot.animals.is_empty());
    for animal in &snapshot.animals {
        assert!(one.iter().any(|own| own.at.distance(animal.position.xz()) < own.resident(&defs.regions).unwrap().roam_metres));
    }
    let complete = |resident: &Resident| resident.herds * (resident.males + resident.females + resident.young);
    let count: u32 = defs.regions.iter().flat_map(|region| &region.residents).map(complete).sum();
    assert_eq!(snapshot.animals.len() as u32, count, "there is room for all of them");
}

/// The herd is eaten up to its last animal, far from everyone. The next one begins somewhere else in the region.
#[test]
fn a_herd_that_is_gone_begins_again_on_another_pasture() {
    let mut numbers = defs();
    let sheep = numbers.creature("sheep").unwrap();
    let resident = Resident { creature: sheep, herds: 1, roam_metres: 45.0, males: 0, females: 1, young: 0 };
    let area = Area { east: -1000.0, south: 1520.0, radius: 350.0 };
    numbers.regions = vec![Region { areas: vec![area], residents: vec![resident], shoals: Vec::new() }];
    numbers.wildlife.return_seconds = 2.0;
    numbers.carcass.rot_seconds = 5.0;
    let mut sim = begin(numbers.clone(), 1);
    let order = |command| Order { player: PlayerId(1), command };
    let first = sim.snapshot().animals[0].clone();
    // A dragon that hovers over it breathes fire until it is dead, and then goes far away.
    let above = first.position + dragon_core::glam::DVec3::new(0.0, 2.0, 14.0);
    sim.step(&[order(Command::Join), order(Command::Move(above)), order(Command::Breathe(true))]);
    let mut places = BTreeMap::new();
    for tick in 0..60 * 60 {
        let now = sim.snapshot();
        for animal in &now.animals {
            places.entry(animal.id).or_insert(animal.position.xz());
        }
        let Some(own) = now.animals.iter().find(|animal| animal.id == first.id) else {
            sim.step(&[order(Command::Breathe(false)), order(Command::Move(dragon_core::glam::DVec3::new(0.0, 900.0, -3000.0)))]);
            continue;
        };
        if tick % 30 == 0 && own.loose.is_none() {
            let at = own.position + dragon_core::glam::DVec3::new(0.0, 2.0, 14.0);
            sim.step(&[order(Command::Move(at)), order(Command::Breathe(true))]);
        } else {
            let aim = (own.position - now.dragons[0].pose.position).as_vec3().normalize();
            sim.step(&[order(Command::Steer(protocol::Steer { aim, ..Default::default() }))]);
        }
        if places.len() > 1 {
            break;
        }
    }
    let second = sim.snapshot().animals.iter().find(|animal| animal.id != first.id).cloned().expect("another one came");
    assert!(second.position.xz().distance(places[&first.id]) > 1.0);
    let in_region = second.position.xz().distance(DVec2::new(area.east, area.south));
    assert!(in_region <= area.radius, "{in_region:.0} m from the middle");
}

#[test]
fn a_save_keeps_the_places_and_new_herds_find_their_own() {
    let numbers = defs();
    let fewer = Definitions { regions: numbers.regions[..2].to_vec(), ..numbers.clone() };
    let mut before = begin(fewer, 7);
    before.step(&[]);
    let save = Save::from_bytes(&before.save().to_bytes()).unwrap();
    let mut after = begin(Definitions { wildlife: defs::Wildlife { return_seconds: 2.0, ..numbers.wildlife }, ..numbers }, 8);
    after.load(&save);
    let old = before.snapshot().animals;
    assert_eq!(after.snapshot().animals, old);
    (0..60 * 8).for_each(|_| after.step(&[]));
    let now = after.snapshot().animals;
    assert!(now.len() > old.len());
    assert!(old.iter().all(|old| now.iter().any(|now| now.id == old.id && now.position.distance(old.position) < 100.0)));
}
