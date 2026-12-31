//! Every dragon looks like no other, and stays that way.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use dragon_core::PlayerId;
use flight::Mind;
use flight::anatomy::ADULT;
use looks::{Look, Trait};
use protocol::{Command, Order};
use sim::{Flocks, Land, Numbers, Reflexes, Save, Simulation};
use world::island::Island;
use world::trunks::Trunks;

fn assets() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
}

/// A world with its own luck and many dragons in it, each with an opponent that no player controls.
fn world(seed: u64) -> Simulation {
    static LAND: OnceLock<Land> = OnceLock::new();
    let land = LAND.get_or_init(|| {
        let island = Arc::new(Island::load(&assets().join("island")).expect("make it with `tools island`"));
        let nature = world::read_text(assets().join("data/nature.ron")).unwrap();
        Land { trunks: Arc::new(Trunks::new(&island, &nature)), island }
    });
    let mind = Reflexes(Arc::new(Mind::load(assets().join("data/flight.mind")).unwrap()));
    let numbers = Numbers::read(&assets().join("data")).unwrap();
    let flocks = Flocks { flocks: Vec::new(), ..numbers.flocks.clone() };
    let mut sim = Simulation::new(land.clone(), mind, Numbers { flocks, ..numbers });
    sim.seed(seed);
    let say = |player: u32, command: Command| Order { player: PlayerId(player), command };
    sim.step(&(1..=20).map(|player| say(player, Command::Join)).collect::<Vec<_>>());
    sim.step(&(1..=20).map(|player| say(player, Command::Duel(Some(ADULT)))).collect::<Vec<_>>());
    sim
}

fn looks(sim: &mut Simulation) -> Vec<Look> {
    sim.snapshot().dragons.iter().map(|dragon| dragon.look).collect()
}

#[test]
fn chance_makes_every_dragon_and_the_seed_of_the_world_decides() {
    let all = looks(&mut world(7));
    assert!(all.len() > 20, "opponents are dragons too");
    assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len(), "two of them look the same");
    assert!(!all.contains(&Look::default()));
    assert_eq!(all, looks(&mut world(7)));
    assert!(looks(&mut world(8)).iter().all(|look| !all.contains(look)), "another world has the same dragons");
}

#[test]
fn a_look_stays_with_age_and_in_saves_and_only_changes_on_demand() {
    let mut sim = world(9);
    let first = looks(&mut sim);
    let me = |command: Command| [Order { player: PlayerId(1), command }];
    sim.step(&me(Command::SetMass(900.0)));
    (0..60).for_each(|_| sim.step(&[]));
    assert_eq!(looks(&mut sim), first);

    let save = Save::from_bytes(&sim.save().to_bytes()).unwrap();
    let mut other = world(1);
    other.load(&save);
    assert_eq!(looks(&mut other), first);
    // Even dragons that come later are the same in both.
    let late = [Order { player: PlayerId(99), command: Command::Join }];
    sim.step(&late);
    other.step(&late);
    assert_eq!(looks(&mut sim), looks(&mut other));

    sim.step(&me(Command::SetLook(None)));
    let look = |sim: &mut Simulation| sim.snapshot().of(PlayerId(1)).unwrap().look;
    let another = look(&mut sim);
    assert!(!first.contains(&another));
    let mut wanted = Look::default();
    wanted.set(Trait::WingLength, 255);
    sim.step(&me(Command::SetLook(Some(wanted))));
    assert_eq!(look(&mut sim), wanted);
}
