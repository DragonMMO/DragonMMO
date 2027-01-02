//! Two players who fly side by side: a bite, a dodge at each possible moment, and fire.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use defs::{Definitions, NewDragon};
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{PlayerId, TICK};
use flight::Mind;
use flight::anatomy::{ADULT, HATCHLING, size_of};
use protocol::combat::Bite;
use protocol::{Command, Order, Steer};
use sim::{Land, Reflexes, Simulation};
use world::island::Island;
use world::trunks::Trunks;

const BITES: PlayerId = PlayerId(1);
const DODGES: PlayerId = PlayerId(2);

fn two(mass: f32) -> (Simulation, DVec3) {
    static LAND: OnceLock<Land> = OnceLock::new();
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let land = LAND.get_or_init(|| {
        let island = Arc::new(Island::load(&assets.join("island")).unwrap());
        let nature = world::nature::Nature::read(&assets.join("data")).unwrap();
        Land { trunks: Arc::new(Trunks::new(&island, &nature)), island }
    });
    let numbers = Definitions::read(&assets.join("data")).unwrap();
    let new_dragon = NewDragon { new_mass: mass, appears_at: "meadow".into() };
    let mind = Arc::new(Mind::load(assets.join("data/flight.mind")).unwrap());
    let at = land.island.place("meadow").unwrap() + DVec3::Y * 200.0;
    (Simulation::new(land.clone(), Reflexes(mind), Definitions { new_dragon, regions: Vec::new(), ..numbers }).alone(), at)
}

const fn order(player: PlayerId, command: Command) -> Order {
    Order { player, command }
}

/// Both fly the same way. The second one is `off` sizes to the right of the first one, above it and behind it. Gives back
/// the way they fly, too.
fn along(mass: f32, off: Vec3) -> (Simulation, Vec3) {
    let (mut sim, at) = two(mass);
    let both = |first: Command, second: Command| [order(BITES, first), order(DODGES, second)];
    sim.step(&both(Command::Join, Command::Join));
    sim.step(&both(Command::Move(at), Command::Move(at)));
    let ahead = sim.snapshot().of(BITES).unwrap().pose.ahead().with_y(0.0).normalize();
    sim.step(&both(glide(ahead), glide(ahead)));
    let there = at + (turned(ahead, off) * size_of(mass)).as_dvec3();
    sim.step(&both(Command::Move(at), Command::Move(there)));
    for _ in 0..30 {
        sim.step(&[]);
    }
    (sim, ahead)
}

fn glide(aim: Vec3) -> Command {
    Command::Steer(Steer { aim, ahead: 1.0, ..Default::default() })
}

/// A way that is given as if the dragons flew north.
fn turned(ahead: Vec3, way: Vec3) -> Vec3 {
    ahead.cross(Vec3::Y) * way.x + Vec3::Y * way.y - ahead * way.z
}

/// The first one bites the other one, which dodges to a side so many seconds later. Whether the bite landed.
fn bite(mass: f32, off: Vec3, dodge: Option<(f64, Vec3)>) -> bool {
    let (mut sim, ahead) = along(mass, off);
    let mut began = None;
    for tick in 0..90 {
        let now = sim.snapshot();
        let (one, other) = (now.of(BITES).unwrap(), now.of(DODGES).unwrap());
        if other.fight.blow.is_some() {
            return true;
        }
        if one.fight.bite == Bite::Winds && began.is_none() {
            began = Some(tick);
        }
        let to = (other.pose.position - one.pose.position).as_vec3().normalize();
        let mut all = vec![order(BITES, Command::Bite(tick == 0)), order(BITES, glide(to))];
        if let Some((when, way)) = dodge
            && began.is_some_and(|from| tick - from == (when / TICK).round() as i32)
        {
            all.push(order(DODGES, Command::Snap(turned(ahead, way))));
        }
        sim.step(&all);
    }
    false
}

/// Whoever dodges when the jaws are about to shut gets away, to whichever side. Whoever does so at once is still bitten
/// more often than not, because the jaws follow.
#[test]
fn a_dodge_at_the_right_moment_beats_a_bite() {
    for mass in [ADULT, HATCHLING] {
        // The jaws of an adult shut after 0.6 s, and those of a hatchling after 0.4 s.
        let slow = f64::from(size_of(mass) / size_of(ADULT)).sqrt();
        let mut early = 0;
        for off in [Vec3::new(0.0, 0.0, -4.0), Vec3::new(2.5, 0.0, -2.0), Vec3::new(0.0, 1.5, -4.0), Vec3::new(0.0, -2.0, -3.5)] {
            assert!(bite(mass, off, None), "{mass:.0} kg misses somebody at {off} who does nothing");
            for way in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
                let hits = [0.12, 0.20, 0.32, 0.40, 0.50].map(|when| bite(mass, off, Some((when * slow, way))));
                println!("{mass:.0} kg, {off}, dodges to {way}: {hits:?}");
                assert!(hits[2..] == [false; 3], "{mass:.0} kg, {off}, {way}: a good dodge is bitten");
                early += u32::from(hits[0]);
            }
        }
        assert!(early >= 8, "{mass:.0} kg: an early dodge beats everything, only {early} of 16 are bitten");
    }
}

/// Fire hurts from farther away than jaws, and whom it touched burns on for a while. It never hurts who breathes it.
#[test]
fn fire_hurts_and_goes_on_burning() {
    for mass in [ADULT, HATCHLING] {
        let (mut sim, _) = along(mass, Vec3::new(0.0, 0.0, -9.0));
        let mut breathe = |on: bool, seconds: f64| {
            for _ in 0..(seconds / TICK) as u32 {
                let now = sim.snapshot();
                let [me, foe] = [BITES, DODGES].map(|who| now.of(who).unwrap());
                let to = (foe.pose.position - me.pose.position).as_vec3().normalize();
                sim.step(&[order(BITES, Command::Breathe(on)), order(BITES, glide(to))]);
            }
            let now = sim.snapshot();
            assert_eq!(now.of(BITES).unwrap().fight.life, 1.0);
            (now.of(DODGES).unwrap().fight.clone(), !now.of(DODGES).unwrap().effects.is_empty())
        };
        let (hot, burns) = breathe(true, 3.0);
        let (later, _) = breathe(false, 2.0);
        let (cold, still) = breathe(false, 5.0);
        println!("{mass:.0} kg: {:.2} after 3 s of fire, {:.2} after 2 s more, {:.2} in the end", hot.life, later.life, cold.life);
        assert!(burns && hot.life < 0.92 && hot.life > 0.7, "{hot:?}");
        assert!(later.life < hot.life - 0.03 && later.blow.is_none());
        assert!(!still && cold.life <= later.life && cold.foe.is_some());
    }
}

/// Whoever looks a little past an opponent that is right in front of it bites that one all the same.
#[test]
fn jaws_find_whoever_is_right_in_front() {
    let hits = |off: Vec3, look: Vec3| {
        let (mut sim, ahead) = along(ADULT, off);
        // The way that the player looks turns the dragon as well, so this is over soon.
        for tick in 0..50 {
            sim.step(&[order(BITES, glide(turned(ahead, look))), order(BITES, Command::Bite(tick == 0))]);
        }
        sim.snapshot().of(DODGES).unwrap().fight.blow.is_some()
    };
    let [up, aside] = [Vec3::new(0.0, 0.26, -0.97), Vec3::new(0.26, 0.0, -0.97)];
    assert!(hits(Vec3::new(0.0, 0.0, -5.0), up) && hits(Vec3::new(0.0, 0.0, -5.0), aside));
    assert!(!hits(Vec3::new(0.0, 0.0, -14.0), Vec3::NEG_Z), "too far away");
    assert!(!hits(Vec3::new(0.0, 0.0, 9.0), Vec3::NEG_Z), "behind it");
}

/// Claws hurt whoever is close in front, less than jaws do, and each swipe costs a little strength. They miss whoever is
/// farther away than a paw, and whoever is behind.
#[test]
fn claws_hurt_whoever_is_close() {
    for mass in [ADULT, HATCHLING] {
        let swipes = |off: Vec3| {
            let (mut sim, ahead) = along(mass, off);
            for tick in 0..60 {
                sim.step(&[order(BITES, glide(ahead)), order(BITES, Command::Swipe(tick == 0))]);
            }
            let now = sim.snapshot();
            let (one, other) = (now.of(BITES).unwrap(), now.of(DODGES).unwrap());
            assert!(other.fight.blow.is_none_or(|blow| blow.scratch.is_some_and(|scratch| !scratch.both)));
            assert!(one.fight.life == 1.0 && one.reserve < 0.99, "{} of its strength is left", one.reserve);
            1.0 - other.fight.life
        };
        let near = [Vec3::new(0.0, 0.0, -3.6), Vec3::new(1.4, 0.0, -2.6), Vec3::new(-1.4, 0.0, -2.6)].map(swipes);
        println!("{mass:.0} kg: {near:.2?}");
        assert!(near.into_iter().all(|harm| harm > 0.03 && harm < 0.12), "{near:?}");
        assert_eq!([Vec3::new(0.0, 0.0, -13.0), Vec3::new(0.0, 0.0, 9.0)].map(swipes), [0.0; 2]);
    }
}
