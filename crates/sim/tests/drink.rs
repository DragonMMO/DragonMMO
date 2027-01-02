//! Dragons that drink from the lake and the rivers of the real island, with players who only look and press keys.

mod pastures;

use std::path::Path;
use std::sync::{Arc, OnceLock};

use defs::{Definitions, Diet, NewDragon};
use dragon_core::PlayerId;
use dragon_core::glam::{DVec3, Vec3};
use flight::anatomy::{ADULT, HATCHLING};
use flight::{Anatomy, Mind};
use protocol::combat::Bite;
use protocol::{Command, Dragon, Mode, Order, Snapshot, Steer};
use sim::pasture::Homes;
use sim::{Land, Reflexes, Save, Simulation};
use world::island::Island;
use world::trunks::Trunks;

use crate::pastures::{HERDS, Herd, herds};

const ME: PlayerId = PlayerId(1);
/// Dragons of all ages, as shares of the weight of an adult.
const SHARES: [f32; 4] = [HATCHLING / ADULT, 0.25, 0.5, 1.0];
const TICK: f64 = 1.0 / 60.0;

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

struct Play {
    sim: Simulation,
    now: Snapshot,
    steer: Steer,
    anatomy: Anatomy,
    seconds: f64,
}

impl Play {
    /// Stands somewhere, looks one way and has so much water. There may be a herd.
    fn new(share: f32, at: DVec3, aim: Vec3, water: f32, herd: Option<DVec3>) -> Self {
        let mind = Reflexes(Arc::new(Mind::load(assets().join("data/flight.mind")).unwrap()));
        let numbers = Definitions::read(&assets().join("data")).unwrap();
        let one = |p: DVec3| Herd { at: [p.x, p.z], ..HERDS[0] };
        let homes = Homes { herds: herds(&numbers, &herd.map(one).into_iter().collect::<Vec<_>>()), ..Default::default() };
        let diet = Diet { begins_watered: water, ..numbers.diet };
        let new_dragon = NewDragon { new_mass: share * ADULT, appears_at: "meadow".into() };
        let mut sim = Simulation::with_homes(land(), mind, Definitions { new_dragon, diet, ..numbers }, homes);
        let at = at.with_y(f64::from(land().island.height(at.x, at.z)) + 0.2);
        let steer = Steer { aim, ..Default::default() };
        sim.step(&[Order { player: ME, command: Command::Join }, Order { player: ME, command: Command::Move(at) }]);
        let mut play = Self { now: sim.snapshot(), sim, steer, anatomy: Anatomy::new(share * ADULT), seconds: 0.0 };
        play.wait(1.5);
        play
    }

    fn me(&self) -> &Dragon {
        self.now.of(ME).unwrap()
    }

    fn step(&mut self, command: Option<Command>) {
        let orders = [Some(Command::Steer(self.steer)), command].into_iter().flatten().map(|command| Order { player: ME, command });
        self.sim.step(&orders.collect::<Vec<_>>());
        self.now = self.sim.snapshot();
        self.seconds += TICK;
        let me = self.me();
        assert!(me.pool.is_some() || !me.drinks);
        assert!(!me.hunts || me.pool.is_none(), "it can't do both");
    }

    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds / TICK) as usize {
            self.step(None);
        }
    }

    fn until(&mut self, seconds: f64, what: &str, done: impl Fn(&Dragon) -> bool) -> f64 {
        let from = self.seconds;
        while !done(self.me()) {
            self.step(None);
            assert!(self.seconds < from + seconds, "{:.0} kg: {what} takes too long, {:?}", self.anatomy.mass, self.me().pool);
        }
        self.seconds - from
    }
}

/// Runs a test for all sizes at the same time.
fn each(test: impl Fn(f32) + Sync) {
    std::thread::scope(|s| {
        for share in SHARES {
            let test = &test;
            s.spawn(move || test(share));
        }
    });
}

/// Places all around the lake, some metres away from it, and the way to the water.
fn shores(away: f64) -> Vec<(DVec3, Vec3)> {
    let island = land().island;
    let [x, z] = island.info.lake.middle.map(f64::from);
    let middle = DVec3::new(x, 0.0, z);
    let edge = |i: u32| {
        let out = DVec3::new(f64::from(i).sin(), 0.0, f64::from(i).cos());
        let wet = |p: &DVec3| island.water(p.x, p.z).is_some();
        let edge = (0..4000).map(|k| middle + out * (0.25 * f64::from(k))).find(|p| !wet(p))?;
        let at = edge + out * away;
        // Where one can stand: no cliff, no trunk, and no other water.
        let high = |p: DVec3| f64::from(island.height(p.x, p.z));
        let even = (0..=8).all(|k| (high(edge + out * f64::from(k)) - high(edge)).abs() < 0.35 * f64::from(k) + 0.3);
        let free = land().trunks.top(at, 6.0).is_none() && !wet(&at);
        (even && free).then_some((at, -out.as_vec3()))
    };
    (0..24).filter_map(edge).collect()
}

#[test]
fn it_drinks_at_the_shore_until_it_is_full() {
    let shores = shores(5.0);
    assert!(shores.len() >= 6, "{}", shores.len());
    each(|share| {
        let (mut offered, mut slowest) = (0, 0.0f64);
        for &(at, aim) in &shores {
            let mut play = Play::new(share, at, aim, 0.3, None);
            if play.me().pool.is_none() {
                continue;
            }
            offered += 1;
            play.step(Some(Command::Hunt(true)));
            let pool = play.me().pool.unwrap();
            let first = play.until(15.0, "the way to the water", |me| me.pose.gulps[1] > 0.5);
            let full = play.until(40.0, "a full drink", |me| me.water >= 1.0);
            slowest = slowest.max(first);
            assert!(full > 4.0);
            // It lifts its head again, although the key is still down, and stands there.
            play.wait(4.0);
            let me = play.me();
            assert!(!me.drinks && me.pool.is_none() && me.pose.mode == Mode::Ground);
            assert!(me.pose.gulps[1] < 0.05, "{:?}", me.pose.gulps);
            let lips = me.pose.position.y + f64::from(me.pose.lips(&play.anatomy).y);
            assert!(lips > pool.y + 0.25 * f64::from(play.anatomy.size), "{share}: the head stays down, {:.2}", lips - pool.y);
        }
        println!("{share:.2}: {offered} of {} shores, first gulp after {slowest:.1} s at most", shores.len());
        assert!(offered * 4 >= shores.len() * 3, "{share}: only {offered} of {}", shores.len());
    });
}

#[test]
fn a_short_press_is_one_dip_and_walking_ends_it() {
    let (at, aim) = shores(4.0)[0];
    each(|share| {
        let mut play = Play::new(share, at, aim, 0.2, None);
        play.step(Some(Command::Hunt(true)));
        play.step(Some(Command::Hunt(false)));
        play.until(12.0, "a gulp", |me| me.pose.gulps[1] > 0.5);
        play.until(6.0, "the end of a dip", |me| !me.drinks);
        let one = play.me().water;
        assert!((0.25..0.75).contains(&one), "{share}: {one}");
        play.wait(3.0);
        assert!(!play.me().drinks && play.me().water <= one + 0.02);
        // Whoever walks off is on the way at once.
        play.step(Some(Command::Hunt(true)));
        play.until(12.0, "a gulp", |me| me.pose.gulps[1] > 0.5);
        let from = play.me().pose.position;
        play.steer.walk = -aim;
        play.step(None);
        assert!(!play.me().drinks);
        play.wait(2.0);
        assert!(play.me().pose.position.distance(from) > f64::from(play.anatomy.size));
        assert!(play.me().pose.gulps[1] < 0.05);
        // Still with the key down, it goes on when the player stops at the water.
        play.steer.walk = Vec3::ZERO;
        play.wait(1.0);
        assert!(play.me().pool.is_none() || play.me().water < 1.0);
    });
}

#[test]
fn it_drinks_from_a_river_and_while_it_swims_but_not_from_the_sea() {
    let island = land().island;
    // Banks of all rivers.
    let mut banks = Vec::new();
    for x in (-900..900).step_by(9) {
        for z in (-900..900).step_by(9) {
            let at = DVec3::new(f64::from(x), 0.0, f64::from(z));
            let near = at + DVec3::X * 4.0;
            let level = island.fresh(near.x, near.z).filter(|level| (level - island.info.lake.level).abs() > 1.5);
            let dry = island.water(at.x, at.z).is_none() && land().trunks.top(at, 6.0).is_none();
            let even = level.is_some_and(|level| (0.0..1.2).contains(&(island.height(at.x, at.z) - level)));
            if dry && even {
                banks.push(at);
            }
        }
    }
    println!("{} banks", banks.len());
    each(|share| {
        let mut drank = 0;
        for at in banks.iter().step_by((banks.len() / 8).max(1)) {
            let mut play = Play::new(share, *at, Vec3::X, 0.4, None);
            if play.me().pool.is_none() {
                continue;
            }
            play.step(Some(Command::Hunt(true)));
            play.until(15.0, "the way to the river", |me| me.pose.gulps[1] > 0.5 || !me.drinks);
            drank += usize::from(play.me().drinks);
        }
        println!("{share:.2}: drinks at {drank} rivers");
        assert!(drank >= 3);

        // In the middle of the lake.
        let [x, z] = island.info.lake.middle.map(f64::from);
        let mut play = Play::new(share, DVec3::new(x, 0.0, z), Vec3::X, 0.4, None);
        play.until(20.0, "to swim", |me| me.pose.mode == Mode::Water && me.pool.is_some());
        let before = play.me().water;
        play.wait(3.0);
        assert!(play.me().water < before, "swimming alone fills nobody");
        play.step(Some(Command::Hunt(true)));
        play.until(40.0, "a full drink", |me| me.water >= 1.0);
        assert_eq!(play.me().pose.mode, Mode::Water);

        // Salt water is no drink.
        let mut play = Play::new(share, DVec3::new(-2900.0, 0.0, -2900.0), Vec3::X, 0.4, None);
        play.step(Some(Command::Hunt(true)));
        for _ in 0..600 {
            play.step(None);
            assert!(play.me().pool.is_none() && play.me().water < 0.4);
        }
    });
}

#[test]
fn one_key_goes_for_what_is_closer() {
    let (at, aim) = shores(4.0)[0];
    each(|share| {
        // A herd right behind the shore, and a player who looks at the water.
        let mut play = Play::new(share, at, aim, 0.3, Some(at - aim.as_dvec3() * 16.0));
        assert!(play.me().pool.is_some() && play.me().prey.is_none());
        play.step(Some(Command::Hunt(true)));
        play.until(12.0, "a gulp", |me| me.pose.gulps[1] > 0.5);
        play.until(40.0, "a full drink", |me| me.water >= 1.0);
        // The same press doesn't go for a sheep after that.
        play.steer.aim = -aim;
        for _ in 0..180 {
            play.step(None);
            assert!(!play.me().hunts);
        }
        // Now it does, with the water still near.
        play.step(Some(Command::Hunt(false)));
        let from = play.now.animals.len();
        let me = play.me().pose.position;
        let near = play.now.animals.iter().min_by(|a, b| a.position.distance(me).total_cmp(&b.position.distance(me))).unwrap();
        play.steer.aim = (near.middle(&Definitions::read(&assets().join("data")).unwrap().creatures) - me).as_vec3().normalize();
        play.wait(0.5);
        assert!(play.me().prey.is_some(), "{share}: {from} sheep");
        play.step(Some(Command::Hunt(true)));
        play.wait(0.1);
        assert!(play.me().hunts && !play.me().drinks);
    });
}

#[test]
fn whoever_bites_or_gets_bitten_stops_drinking() {
    let (at, aim) = shores(4.0)[0];
    each(|share| {
        let mut play = Play::new(share, at, aim, 0.1, None);
        play.step(Some(Command::Hunt(true)));
        play.until(20.0, "the first gulp", |me| me.water > 0.12);
        play.step(Some(Command::Bite(true)));
        play.step(Some(Command::Bite(false)));
        play.until(0.1, "to lift the head", |me| !me.drinks);
        assert!(play.me().fight.bite != Bite::Rest);
        // The same press doesn't go on with it.
        play.wait(3.0);
        assert!(play.me().fight.bite == Bite::Rest && !play.me().drinks && play.me().pool.is_some());
    });

    let mut play = Play::new(1.0, at, aim, 0.0, None);
    play.step(Some(Command::Duel(Some(ADULT))));
    let (mut hits, mut drank) = (0, 0);
    for i in 0..60 * 90 {
        let (drinks, blows) = (play.me().drinks, play.me().fight.blow.map_or(0, |blow| blow.count));
        play.step(match i % 60 {
            0 if !drinks => Some(Command::Hunt(false)),
            1 if !drinks => Some(Command::Hunt(true)),
            _ => None,
        });
        if play.me().fight.blow.map_or(0, |blow| blow.count) > blows {
            hits += 1;
            drank += usize::from(drinks);
            play.step(None);
            assert!(!play.me().drinks, "it drinks on after a bite");
        }
    }
    println!("{hits} bites, {drank} of them while it drank");
    assert!(drank > 0);
}

#[test]
fn a_save_in_the_middle_of_a_gulp_continues_exactly() {
    let (at, aim) = shores(4.0)[0];
    let mut play = Play::new(0.5, at, aim, 0.3, None);
    play.step(Some(Command::Hunt(true)));
    play.until(12.0, "a gulp", |me| me.pose.gulps[1] > 0.5);
    let save = Save::from_bytes(&play.sim.save().to_bytes()).unwrap();
    let mut other = Play::new(0.5, at, aim, 0.3, None);
    other.sim.load(&save);
    for _ in 0..300 {
        play.step(None);
        other.step(None);
        assert_eq!(play.now, other.now);
    }
}

/// How long the search for a place takes for a whole crowd of thirsty dragons at the shore.
#[test]
#[ignore = "measures time"]
fn a_crowd_at_the_shore_costs_little() {
    let shores = shores(6.0);
    let mind = Reflexes(Arc::new(Mind::load(assets().join("data/flight.mind")).unwrap()));
    for water in [1.0, 0.3] {
        let numbers = Definitions::read(&assets().join("data")).unwrap();
        let diet = Diet { begins_watered: water, ..numbers.diet };
        let mut sim = Simulation::new(land(), mind.clone(), Definitions { diet, ..numbers });
        for i in 0..128 {
            let (at, aim) = shores[i % shores.len()];
            let at = at.with_y(f64::from(land().island.height(at.x, at.z)) + 0.2);
            let player = PlayerId(i as u32 + 1);
            let steer = Steer { aim, ..Default::default() };
            sim.step(&[Command::Join, Command::Move(at), Command::Steer(steer)].map(|command| Order { player, command }));
        }
        let start = std::time::Instant::now();
        for _ in 0..300 {
            sim.step(&[]);
        }
        println!("water {water}: {:.3} ms for each tick", start.elapsed().as_secs_f64() * 1000.0 / 300.0);
    }
}
