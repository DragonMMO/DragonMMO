//! A region only says how dense the herds of a creature are. How many herds there are, how large they are and where they live is luck.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use defs::{Area, Creature, Definitions, FormName, Region, Resident};
use dragon_core::PlayerId;
use dragon_core::glam::{DVec2, Vec3Swizzles};
use flight::Mind;
use protocol::{Command, Order};
use sim::pasture::{Homes, Pasture, fit, swims};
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
fn worlds<T: Send>(defs: &Definitions, look: impl Fn(u64, Homes) -> T + Sync) -> Vec<T> {
    let land = land();
    std::thread::scope(|s| {
        let (land, look) = (&land, &look);
        let all: Vec<_> = (0..WORLDS).map(|luck| s.spawn(move || look(luck, Homes::find(land, defs, luck)))).collect();
        all.into_iter().map(|world| world.join().unwrap()).collect()
    })
}

#[test]
fn every_herd_finds_a_pasture_that_its_creature_likes() {
    let (land, defs) = (land(), defs());
    worlds(&defs, |luck, homes| {
        for (i, own) in homes.herds.iter().enumerate() {
            let (region, creature) = (own.region.unwrap(), &defs.creatures[own.creature as usize]);
            let what = format!("world {luck}, {} of region {region} at {}", creature.name, own.at);
            let inside = |area: &Area| own.at.distance(DVec2::new(area.east, area.south)) + own.roams <= area.radius + 0.01;
            assert!(defs.regions[region as usize].areas.iter().any(inside), "{what} is not in its region");
            let good = fit(&land, &defs.habitats[creature.habitat as usize], own.at, creature.roam_metres);
            assert!(good >= defs.wildlife.good_ground, "{what}: only {good:.2} of the ground is as it likes it");
            for other in &homes.herds[..i] {
                assert!(other.at.distance(own.at) >= own.roams + other.roams, "{what} grazes on the same land as another herd");
            }
            let size = |name: FormName| creature.forms.iter().find(|form| form.form == name).map_or(0..=0, |form| form.fewest..=form.most);
            let [males, females, young] = FormName::ALL.map(size);
            assert!(males.contains(&own.males) && females.contains(&own.females) && young.contains(&own.young), "{what}: {own:?}");
        }
        for own in &homes.shoals {
            let fish = &defs.fish[own.fish as usize];
            let good = swims(&land.island, &defs.fish_waters[fish.likes_water as usize], own.at, own.roams);
            assert!(good >= defs.wildlife.good_ground, "world {luck}: only {good:.2} of the water at {} is good", own.at);
            assert!((fish.fewest..=fish.most).contains(&own.count));
            assert!(fish.shortest <= own.shortest && own.shortest <= own.longest && own.longest <= fish.longest + 1e-6);
        }
    });
}

/// From nobody to no room for another one, and in between luck makes worlds that differ.
#[test]
fn denser_herds_are_more_herds() {
    let (land, sheep) = (land(), defs().creature("sheep").unwrap());
    // One region alone, so that no other one takes its land.
    let meadow = defs().regions.into_iter().find(|region| region.fish.is_empty() && region.areas.len() == 2).unwrap();
    let herds = [0.0, 0.05, 0.1, 0.2, 0.5, 1.0].map(|density| {
        let residents = vec![Resident { creature: sheep, density }];
        let numbers = Definitions { regions: vec![Region { residents, ..meadow.clone() }], ..defs() };
        let all = worlds(&numbers, |_, homes| homes.herds.len());
        let (least, most) = (*all.iter().min().unwrap(), *all.iter().max().unwrap());
        let mean = all.iter().sum::<usize>() as f32 / all.len() as f32;
        println!("{density}: {least} to {most} herds of sheep, {mean:.1} on average");
        assert!(most > least || density == 0.0, "all worlds are the same");
        if density == 1.0 {
            full(&land, &numbers);
        }
        mean
    });
    assert!(herds[0] == 0.0 && herds.is_sorted_by(|one, other| other > &(1.3 * one)), "{herds:?}");
}

/// Nobody finds another good place between herds that are as dense as they can be.
fn full(land: &Land, numbers: &Definitions) {
    let herds = Homes::find(land, numbers, 0).herds;
    let creature = &numbers.creatures[herds[0].creature as usize];
    let (roams, habitat) = (creature.roam_metres, &numbers.habitats[creature.habitat as usize]);
    let (mut good, mut free) = (0, 0);
    for area in &numbers.regions[0].areas {
        for i in 0..2000 {
            let far = (f64::from(i) / 2000.0).sqrt() * (area.radius - roams);
            let at = DVec2::new(area.east, area.south) + DVec2::from_angle(f64::from(i) * 2.4) * far;
            if fit(land, habitat, at, roams) >= numbers.wildlife.good_ground {
                good += 1;
                free += usize::from(herds.iter().all(|own| own.at.distance(at) >= 2.0 * roams));
            }
        }
    }
    println!("{free} of {good} good places are free between {} herds", herds.len());
    assert!(free * 20 < good, "there is still room");
}

/// Two creatures that like the same ground share it, whoever is first in the list.
#[test]
fn whoever_is_first_does_not_get_all_the_land() {
    let mut numbers = defs();
    let [sheep, deer] = ["sheep", "deer"].map(|name| numbers.creature(name).unwrap());
    numbers.creatures[deer as usize].habitat = numbers.creatures[sheep as usize].habitat;
    for region in &mut numbers.regions {
        region.residents = [sheep, deer].map(|creature| Resident { creature, density: 1.0 }).into();
    }
    worlds(&numbers, |luck, homes| {
        let [sheep, deer] = [sheep, deer].map(|creature| homes.herds.iter().filter(|own| own.creature == creature).count());
        assert!(deer * 2 > sheep && sheep * 2 > deer, "world {luck} has {sheep} herds of sheep and {deer} of deer");
    });
}

#[test]
fn another_world_has_its_herds_elsewhere_and_the_same_one_does_not() {
    let (land, defs) = (land(), defs());
    let [one, again, other] = [3, 3, 4].map(|luck| Homes::find(&land, &defs, luck));
    assert_eq!(one, again);
    let same = |own: &&Pasture| other.herds.iter().any(|other| other.at.distance(own.at) < 1.0);
    assert_eq!(one.herds.iter().filter(same).count(), 0);
    // And what stands there are really the animals, close to where they live.
    let snapshot = begin(defs.clone(), 3).snapshot();
    assert!(!snapshot.animals.is_empty());
    for animal in &snapshot.animals {
        assert!(one.herds.iter().any(|own| own.at.distance(animal.position.xz()) < own.roams));
    }
    let complete: u32 = one.herds.iter().map(Pasture::count).sum();
    assert_eq!(snapshot.animals.len() as u32, complete, "there is room for all of them");
}

/// The herd is eaten up to its last animal, far from everyone. The next one begins somewhere else in the region.
#[test]
fn a_herd_that_is_gone_begins_again_on_another_pasture() {
    let mut numbers = defs();
    let sheep = numbers.creature("sheep").unwrap();
    // Each herd is a single one.
    let alone = |mut own: Creature| {
        own.forms.iter_mut().for_each(|form| (form.fewest, form.most) = if form.form == FormName::Female { (1, 1) } else { (0, 0) });
        own
    };
    numbers.creatures = numbers.creatures.into_iter().map(alone).collect();
    let resident = Resident { creature: sheep, density: 0.1 };
    let area = Area { east: -1000.0, south: 1520.0, radius: 350.0 };
    numbers.regions = vec![Region { areas: vec![area], residents: vec![resident], fish: Vec::new() }];
    numbers.wildlife.return_seconds = 2.0;
    numbers.carcass.rot_seconds = 5.0;
    let land = land();
    let luck = (0..).find(|luck| Homes::find(&land, &numbers, *luck).herds.len() == 1).unwrap();
    let mut sim = begin(numbers.clone(), luck);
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
