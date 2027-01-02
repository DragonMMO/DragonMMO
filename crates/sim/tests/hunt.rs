//! Dragons that catch, toast and eat sheep on the real island, with players who only look and press keys.

mod pastures;

use std::path::Path;
use std::sync::{Arc, OnceLock};

use defs::{Creature, Definitions, Diet, FormName, NewDragon};
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, PlayerId};
use flight::Mind;
use flight::anatomy::{ADULT, HATCHLING, size_of};
use protocol::animal::Doing;
use protocol::{Animal, Command, Dragon, Limb, Mode, Order, Snapshot, Steer};
use sim::{Land, Reflexes, Save, Simulation};
use world::island::Island;
use world::trunks::Trunks;

use crate::pastures::{HERDS, Herd, regions};

const ME: PlayerId = PlayerId(1);
/// Their numbers never change, see `ontology/creature-numbers.txt`.
const SHEEP: u32 = 0;
const DEER: u32 = 1;
/// Dragons of all ages, as shares of the weight of an adult.
const SHARES: [f32; 4] = [HATCHLING / ADULT, 0.25, 0.5, 1.0];

fn assets() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
}

/// What the animals of the game are like.
fn creatures() -> &'static [Creature] {
    static ALL: OnceLock<Vec<Creature>> = OnceLock::new();
    ALL.get_or_init(|| Definitions::read(&assets().join("data")).unwrap().creatures)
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

/// A player with a dragon, near one of the herds.
struct Play {
    sim: Simulation,
    now: Snapshot,
    size: f64,
    steer: Steer,
    /// The player looks at this sheep, or flies over it.
    watches: Option<EntityId>,
    /// They fly past it, to come back for another try.
    past: bool,
    seconds: f64,
}

impl Play {
    /// `away` is how many metres south of the herd it begins, and how high above the ground.
    fn new(mass: f32, herd: usize, away: f64, high: f64) -> Self {
        Self::with(mass, away, high, |herds| vec![herds[herd]])
    }

    fn with(mass: f32, away: f64, high: f64, herds: impl Fn(&[Herd]) -> Vec<Herd>) -> Self {
        let mind = Mind::load(assets().join("data/flight.mind")).unwrap();
        let numbers = Definitions::read(&assets().join("data")).unwrap();
        let new_dragon = NewDragon { new_mass: mass, appears_at: "meadow".into() };
        let herds = herds(&HERDS);
        let (at, regions) = (herds[0].at, regions(&numbers, &herds));
        // Hungry enough for a whole sheep.
        let diet = Diet { begins_fed: 0.3, ..numbers.diet };
        let mut sim = Simulation::new(land(), Reflexes(Arc::new(mind)), Definitions { diet, new_dragon, regions, ..numbers });
        let island = land().island;
        let at = DVec3::new(at[0], 0.0, at[1] + away);
        let at = at.with_y(f64::from(island.height(at.x, at.z)) + high);
        sim.step(&[Order { player: ME, command: Command::Join }, Order { player: ME, command: Command::Move(at) }]);
        let now = sim.snapshot();
        let steer = Steer { aim: Vec3::NEG_Z, ..Default::default() };
        Self { sim, now, size: size_of(mass).into(), steer, watches: None, past: false, seconds: 0.0 }
    }

    fn me(&self) -> &Dragon {
        self.now.of(ME).unwrap()
    }

    fn sheep(&self, id: EntityId) -> Option<&Animal> {
        self.now.animals.iter().find(|sheep| sheep.id == id)
    }

    fn held(&self) -> Option<(&Animal, Limb)> {
        self.now.animals.iter().find_map(|sheep| Some((sheep, sheep.loose?.held?.1)))
    }

    fn step(&mut self, command: Option<Command>) {
        if let Some(sheep) = self.watches.and_then(|id| self.sheep(id)) {
            let me = self.me();
            let to = (sheep.middle(creatures()) - me.pose.position).as_vec3();
            let way = me.velocity.with_y(0.0).normalize_or(me.pose.ahead().with_y(0.0));
            if me.pose.mode == Mode::Air && self.steer.ahead > 0.0 {
                // Nobody can turn to something close beside or behind them. They fly on for a bit, and turn around then.
                let (far, off) = (to.length() / self.size as f32, way.angle_between(to.with_y(0.0)));
                self.past = if self.past { far < 60.0 && off > 0.3 } else { off > 0.6 && far < 35.0 };
            } else {
                self.past = false;
            }
            self.steer.aim = if self.past { way.with_y(0.1) } else { to }.normalize();
        }
        let steer = Command::Steer(self.steer);
        let orders: Vec<_> = [Some(steer), command].into_iter().flatten().map(|command| Order { player: ME, command }).collect();
        self.sim.step(&orders);
        self.seconds += 1.0 / 60.0;
        let before = std::mem::replace(&mut self.now, self.sim.snapshot());
        // Nothing jumps, whatever happens to it.
        for sheep in &self.now.animals {
            let Some(old) = before.animals.iter().find(|old| old.id == sheep.id) else { continue };
            let speed = self.me().velocity.length().max(sheep.loose.map_or(0.0, |loose| loose.velocity.length()));
            let moved = (sheep.middle(creatures()) - old.middle(creatures())).as_vec3().length() * 60.0;
            assert!(moved < speed + 6.0 * self.size as f32 + 12.0, "a sheep jumps with {moved:.0} m/s at {:.2} s", self.seconds);
            let turned = sheep.turned().angle_between(old.turned()) * 60.0;
            assert!(turned < 16.0, "a sheep turns with {turned:.0} rad/s at {:.2} s", self.seconds);
        }
    }

    /// Goes on until something happens, and says how many seconds that took.
    fn until(&mut self, seconds: f64, what: &str, done: impl Fn(&Self) -> bool) -> f64 {
        let from = self.seconds;
        while !done(self) {
            self.step(None);
            assert!(self.seconds < from + seconds * self.size.sqrt().max(1.0), "{:.0} kg: {what} takes too long", self.me().mass);
        }
        self.seconds - from
    }

    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * 60.0) as usize {
            self.step(None);
        }
    }

    /// Looks at the sheep that the dragon could catch, as a player does.
    fn watch(&mut self) -> EntityId {
        let me = self.me().pose.position;
        let near = self.now.animals.iter().min_by(|a, b| a.position.distance(me).total_cmp(&b.position.distance(me))).unwrap();
        self.watches = Some(near.id);
        near.id
    }
}

/// Runs a test for all sizes at the same time.
fn each(test: impl Fn(f32) + Sync) {
    std::thread::scope(|s| {
        for share in SHARES {
            let test = &test;
            s.spawn(move || test(share * ADULT));
        }
    });
}

#[test]
fn one_key_snatches_a_sheep_out_of_a_real_herd_and_eats_it_in_flight() {
    each(|mass| {
        for herd in [0, 2, 3] {
            let mut play = Play::new(mass, herd, 170.0, 60.0);
            let count = play.now.animals.len();
            play.steer.ahead = 1.0;
            play.wait(0.5);
            play.watch();
            play.step(Some(Command::Hunt(true)));
            let caught = play.until(60.0, "a catch", |play| play.held().is_some());
            let (sheep, limb) = play.held().map(|(sheep, limb)| (sheep.id, limb)).unwrap();
            // Between trees and hills it sometimes has to land for it.
            let flies = limb != Limb::Jaws;
            assert!(flies || herd != 2);
            // The player looks ahead again and over the trees, and still holds the key.
            play.watches = None;
            play.steer.aim = play.me().velocity.with_y(0.0).normalize().with_y(0.25).normalize();
            let fed = play.me().fed;
            let ate = play.until(12.0, "a meal", |play| play.sheep(sheep).is_none());
            let high = play.me().pose.position.y - f64::from(land().island.height(play.me().pose.position.x, play.me().pose.position.z));
            println!(
                "{mass:.0} kg, herd {herd}: caught after {caught:.1} s, eaten {ate:.1} s later, {high:.0} m high, fed {fed:.2} to {:.2}",
                play.me().fed
            );
            assert!((play.me().pose.mode == Mode::Air || !flies) && play.me().fed > fed);
            assert_eq!(play.now.animals.len(), count - 1);
            // The same press doesn't go for the next one.
            assert!(!play.me().hunts);
        }
    });
}

#[test]
fn deer_are_caught_like_sheep_and_fill_more() {
    let catch = |play: &mut Play| {
        play.watch();
        play.step(Some(Command::Hunt(true)));
        let caught = play.until(40.0, "a catch", |play| play.held().is_some());
        let (deer, limb) = play.held().map(|(deer, limb)| (deer.clone(), limb)).unwrap();
        assert_eq!(deer.creature, DEER);
        play.watches = None;
        play.steer.aim = play.steer.aim.with_y(0.0).normalize().with_y(0.25).normalize();
        let fed = play.me().fed;
        play.until(12.0, "a meal", |play| play.sheep(deer.id).is_none());
        println!("{:.0} kg: caught after {caught:.1} s with {limb:?}, fills {:.2}", play.me().mass, play.me().fed - fed);
        (limb, play.me().fed - fed)
    };
    each(|mass| {
        // From the air above an open meadow, because these players don't look out for trees.
        let mut play = Play::with(mass, 170.0, 60.0, |herds| vec![Herd { creature: "deer", males: 5, females: 0, young: 0, ..herds[2] }]);
        play.steer.ahead = 1.0;
        play.wait(0.5);
        let (limb, fills) = catch(&mut play);
        assert_ne!(limb, Limb::Jaws);
        // More than the heaviest sheep, for whoever has room for it.
        let numbers = Definitions::read(&assets().join("data")).unwrap();
        let ram = defs::body_of(creatures(), SHEEP, FormName::Male).weighs * numbers.diet.raw_is_worth / (numbers.diet.belly_holds * mass);
        assert!(fills > (1.1 * ram).min(0.6), "a ram fills {ram:.2}");
        // On foot, wherever a herd lives.
        for herd in (0..HERDS.len()).filter(|&i| HERDS[i].creature == "deer") {
            assert_eq!(catch(&mut Play::new(mass, herd, 24.0, 0.5)).0, Limb::Jaws);
        }
    });
}

/// Three of the places where luck puts them on the mountain, which are as steep as any.
#[test]
fn goats_on_their_slopes_are_caught_from_the_air() {
    each(|mass| {
        let caught = |at: &[f64; 2]| {
            let herd = Herd { creature: "goat", at: *at, roam_metres: 45.0, males: 1, females: 6, young: 3 };
            let mut play = Play::with(mass, 150.0, 90.0, |_| vec![herd]);
            play.steer.ahead = 1.0;
            play.watch();
            play.step(Some(Command::Hunt(true)));
            while play.held().is_none() && play.seconds < 60.0 {
                play.step(None);
            }
            play.held().is_some()
        };
        let count = [[-88.0, -237.0], [100.0, -1904.0], [-952.0, -1381.0]].iter().filter(|at| caught(at)).count();
        println!("{mass:.0} kg: {count} of 3");
        assert!(count >= 2);
    });
}

#[test]
fn whoever_lets_go_of_the_key_carries_it_and_eats_later() {
    each(|mass| {
        let mut play = Play::new(mass, 2, 170.0, 60.0);
        play.steer.ahead = 1.0;
        play.watch();
        play.step(Some(Command::Hunt(true)));
        play.until(60.0, "a catch", |play| play.held().is_some());
        play.watches = None;
        play.steer = Steer { aim: Vec3::new(0.3, 0.15, -1.0).normalize(), ahead: 1.0, ..Default::default() };
        play.step(Some(Command::Hunt(false)));
        play.wait(6.0);
        let (sheep, limb) = play.held().expect("it still has it");
        assert!(limb != Limb::Jaws && !sheep.loose.unwrap().alive);
        let id = sheep.id;
        // It hangs close to its paw.
        let me = play.me();
        let anatomy = flight::Anatomy::new(mass);
        let paw = me.pose.position + me.pose.hold(&anatomy, limb).0.as_dvec3();
        assert!(paw.distance(sheep.middle(creatures())) < 0.5, "{}", paw.distance(sheep.middle(creatures())));
        // A short press is enough.
        play.step(Some(Command::Hunt(true)));
        play.step(Some(Command::Hunt(false)));
        play.until(12.0, "a meal", |play| play.sheep(id).is_none());
    });
}

#[test]
fn whoever_flies_onto_the_ground_with_its_catch_keeps_it() {
    each(|mass| {
        let mut play = Play::new(mass, 2, 170.0, 60.0);
        play.steer.ahead = 1.0;
        play.watch();
        play.step(Some(Command::Hunt(true)));
        play.until(60.0, "a catch", |play| play.held().is_some());
        let id = play.held().unwrap().0.id;
        play.watches = None;
        // Up and away with it, and down again at full speed.
        play.steer.aim = play.steer.aim.with_y(0.25).normalize();
        play.step(Some(Command::Hunt(false)));
        play.wait(2.0);
        let paw = play.held().unwrap().1;
        play.steer.aim = play.steer.aim.with_y(-0.2).normalize();
        play.until(30.0, "a landing", |play| {
            let me = play.me();
            let how = (me.tumbles, me.hit, me.velocity, me.pose.position);
            assert!(play.held().is_some_and(|(sheep, _)| sheep.id == id), "{mass:.0} kg: it loses its catch, {how:?}");
            me.pose.mode == Mode::Ground
        });
        println!("{mass:.0} kg: from {paw:?} to {:?}", play.held().unwrap().1);
        assert_eq!(play.held().unwrap().1, Limb::Jaws);
        // It walks on with it.
        play.wait(1.0);
        assert_eq!(play.held().unwrap().1, Limb::Jaws);
    });
}

#[test]
fn a_crash_takes_its_prey_away() {
    each(|mass| {
        let mut play = Play::new(mass, 2, 170.0, 60.0);
        play.steer.ahead = 1.0;
        play.watch();
        play.step(Some(Command::Hunt(true)));
        play.until(60.0, "a catch", |play| play.held().is_some());
        let id = play.held().unwrap().0.id;
        play.watches = None;
        // Up with it, and then steeply into the meadow.
        play.steer = Steer { aim: Vec3::new(0.3, 0.8, -1.0).normalize(), ahead: 1.0, ..Default::default() };
        play.step(Some(Command::Hunt(false)));
        play.wait(4.0);
        assert!(play.held().is_some(), "{mass}: it still has it");
        play.steer.aim = Vec3::new(0.3, -1.6, -1.0).normalize();
        play.until(20.0, "a crash", |play| play.me().tumbles);
        play.wait(0.1);
        assert!(play.held().is_none(), "{mass}: a limp dragon holds on to it");
        let sheep = play.sheep(id).expect("it is still there");
        assert!(sheep.loose.is_some_and(|loose| loose.held.is_none()));
        play.wait(4.0);
        assert!(!play.me().tumbles && play.sheep(id).is_some());
    });
}

#[test]
fn it_strikes_on_foot_tosses_and_catches_again() {
    each(|mass| {
        let mut play = Play::new(mass, 2, 24.0, 0.5);
        play.watch();
        play.step(Some(Command::Hunt(true)));
        let caught = play.until(40.0, "a strike", |play| play.held().is_some());
        let (sheep, limb) = play.held().map(|(sheep, limb)| (sheep.id, limb)).unwrap();
        assert_eq!(limb, Limb::Jaws);
        play.step(Some(Command::Hunt(false)));
        play.wait(1.5);
        assert!(play.held().is_some());
        play.step(Some(Command::Drop));
        play.until(3.0, "a toss", |play| play.held().is_none());
        let from = play.sheep(sheep).unwrap().middle(creatures()).y;
        play.watches = Some(sheep);
        let up = play.sheep(sheep).unwrap().loose.unwrap().velocity.y;
        println!("{mass:.0} kg: caught on foot after {caught:.1} s, tossed with {up:.1} m/s from {from:.1}");
        assert!(up > 5.0);
        // On the ground it takes it from there, wherever it fell.
        play.step(Some(Command::Hunt(true)));
        play.until(25.0, "another catch", |play| play.held().is_some());
        play.until(12.0, "a meal", |play| play.sheep(sheep).is_none());
    });
}

#[test]
fn it_toasts_what_it_carries_tosses_it_and_snaps_it_out_of_the_air() {
    each(|mass| {
        let mut play = Play::new(mass, 2, 170.0, 60.0);
        play.steer.ahead = 1.0;
        play.wait(0.5);
        play.watch();
        play.step(Some(Command::Hunt(true)));
        play.until(60.0, "a catch", |play| play.held().is_some());
        play.step(Some(Command::Hunt(false)));
        let sheep = play.held().unwrap().0.id;
        play.watches = None;
        let ahead = play.me().velocity.with_y(0.0).normalize();
        play.steer = Steer { aim: ahead.with_y(0.35).normalize(), ahead: 1.0, ..Default::default() };
        // For fire, the paw hands it to the jaws.
        play.step(Some(Command::Breathe(true)));
        play.until(6.0, "a full mouth", |play| play.held().is_some_and(|(_, limb)| limb == Limb::Jaws));
        play.wait(2.5);
        play.step(Some(Command::Breathe(false)));
        play.wait(1.0);
        let toasted = play.sheep(sheep).unwrap().toasted;
        // Whoever flies steadily gets it back.
        play.steer.aim = ahead;
        play.wait(2.0);
        play.step(Some(Command::Drop));
        // At once, while its head still swings up.
        play.wait(0.1);
        play.step(Some(Command::Hunt(true)));
        play.until(3.0, "a toss", |play| play.held().is_none());
        let flies = play.until(5.0, "a snap", |play| play.held().is_some());
        assert_eq!(play.held().map(|(held, limb)| (held.id, limb)), Some((sheep, Limb::Jaws)));
        play.until(12.0, "a meal", |play| play.sheep(sheep).is_none());
        println!("{mass:.0} kg: toasted {toasted:.2}, back in its jaws after {flies:.1} s in the air");
        assert!(play.me().pose.mode == Mode::Air && toasted > 0.3);
    });
}

#[test]
fn the_key_opens_the_claws_and_the_player_flies() {
    let begin = || {
        let mut play = Play::new(ADULT, 2, 230.0, 22.0);
        play.steer.ahead = 1.0;
        play
    };
    let (mut open, mut other) = (begin(), begin());
    open.step(Some(Command::Hunt(true)));
    other.step(None);
    let near = 45.0 * open.size;
    let mut offered = 0;
    for _ in 0..60 * 11 {
        // Level towards the nearest sheep, and over all of them.
        let id = open.watch();
        open.watches = None;
        let to = (open.sheep(id).unwrap().position - open.me().pose.position).as_vec3().with_y(0.0);
        if to.length() > 60.0 {
            (open.steer.aim, other.steer.aim) = (to.normalize(), to.normalize());
        }
        open.step(None);
        other.step(None);
        let me = open.me();
        assert!(me.hunts && !other.me().hunts);
        // High above the herd, the key changes nothing about the way that the dragon flies.
        assert_eq!((me.pose.position, me.velocity), (other.me().pose.position, other.me().velocity));
        assert_eq!(me.prey, other.me().prey);
        let far = me.prey.map(|id| open.sheep(id).unwrap().position.distance(me.pose.position));
        offered += usize::from(far.is_some());
        assert!(far.is_none_or(|far| far < near + 3.0), "offers one {far:?} m away");
    }
    assert!(offered > 30 && open.held().is_none(), "{offered} {:?}", open.held());
    assert!(open.me().pose.grip.iter().all(|grip| *grip < -0.9) && other.me().pose.grip == [0.0; 2]);
    open.step(Some(Command::Hunt(false)));
    open.wait(3.0);
    assert!(!open.me().hunts && open.me().pose.grip.iter().all(|grip| grip.abs() < 0.1));
}

#[test]
fn on_foot_only_the_player_ends_a_hunt() {
    let mut play = Play::new(ADULT, 0, 60.0, 0.5);
    play.watch();
    play.wait(0.2);
    assert!(play.me().prey.is_some() && !play.me().hunts);
    play.step(Some(Command::Hunt(true)));
    play.wait(0.5);
    assert!(play.me().hunts && play.me().pose.mode == Mode::Ground);
    // Whoever looks away doesn't want it any more.
    play.watches = None;
    play.steer.aim = Vec3::new(1.0, 0.1, 0.6).normalize();
    play.wait(0.2);
    assert!(!play.me().hunts && play.me().prey.is_none());
}

#[test]
fn fire_toasts_a_sheep_and_that_fills_more() {
    let begin = || {
        let mut play = Play::new(ADULT, 2, 40.0, 0.5);
        play.watch();
        play
    };
    // Raw.
    let mut raw = begin();
    raw.step(Some(Command::Hunt(true)));
    let fed = |play: &mut Play| {
        let id = play.held().map(|(sheep, _)| sheep.id).unwrap();
        let before = play.me().fed;
        play.until(12.0, "a meal", |play| play.sheep(id).is_none());
        play.me().fed - before
    };
    raw.until(30.0, "a strike", |play| play.held().is_some());
    let raw = fed(&mut raw);

    // In its jaws.
    let mut play = begin();
    play.step(Some(Command::Hunt(true)));
    play.until(30.0, "a strike", |play| play.held().is_some());
    play.step(Some(Command::Hunt(false)));
    play.step(Some(Command::Breathe(true)));
    let took = play.until(8.0, "toasting", |play| play.held().unwrap().0.toasted > 1.0);
    play.step(Some(Command::Breathe(false)));
    play.step(Some(Command::Hunt(true)));
    let done = fed(&mut play);
    println!("a raw one fills {raw:.2}, and one that was in the fire for {took:.1} s fills {done:.2}");
    assert!(done > 1.3 * raw && raw > 0.05);

    // On the meadow. It falls over, and stays for whoever wants it.
    let mut play = begin();
    let id = play.watch();
    play.until(20.0, "a close look", |play| play.sheep(id).unwrap().position.distance(play.me().pose.position) < 45.0);
    play.step(Some(Command::Breathe(true)));
    play.steer = Steer { ahead: 1.0, burst: true, ..play.steer };
    for _ in 0..600 {
        play.steer.walk = play.steer.aim.with_y(0.0).normalize();
        play.step(None);
        if play.now.animals.iter().any(|sheep| sheep.loose.is_some_and(|loose| !loose.alive)) {
            break;
        }
    }
    play.step(Some(Command::Breathe(false)));
    play.steer = Steer { aim: play.steer.aim, ..Default::default() };
    let down = play.now.animals.iter().find(|sheep| sheep.loose.is_some()).expect("fire reaches one").id;
    play.wait(3.0);
    let sheep = play.sheep(down).unwrap();
    let floor = land().island.floor(sheep.middle(creatures()) + DVec3::Y);
    assert!(
        sheep.toasted > 0.3 && (sheep.middle(creatures()).y - floor - 0.25).abs() < 0.2,
        "it lies {:.2} m high",
        sheep.middle(creatures()).y - floor
    );
}

#[test]
fn a_sheep_that_is_let_go_low_runs_and_from_high_up_it_dies() {
    for (high, lives) in [(1.0, true), (60.0, false)] {
        let mut play = Play::new(ADULT, 2, 24.0, 0.5);
        let id = play.watch();
        play.step(Some(Command::Hunt(true)));
        play.until(30.0, "a strike", |play| play.held().is_some());
        let id = play.held().map_or(id, |(sheep, _)| sheep.id);
        play.step(Some(Command::Hunt(false)));
        if !lives {
            // Takes it up into the air first.
            play.watches = None;
            play.steer = Steer { aim: Vec3::new(0.0, 0.4, -1.0).normalize(), ahead: 1.0, up: 1.0, burst: true, ..Default::default() };
            play.until(40.0, "a climb", |play| {
                let p = play.me().pose.position;
                p.y > f64::from(land().island.height(p.x, p.z)) + high
            });
        }
        play.step(Some(Command::Drop));
        play.until(4.0, "a toss", |play| play.held().is_none());
        play.until(30.0, "a landing", |play| {
            play.sheep(id).is_none_or(|sheep| sheep.loose.is_none_or(|loose| loose.velocity.length() < 0.3))
        });
        let sheep = play.sheep(id).unwrap();
        println!("from {high} m: {:?}, toasted {}", sheep.loose, sheep.toasted);
        if lives {
            assert!(sheep.loose.is_none_or(|loose| !loose.alive) || sheep.doing == Doing::Flee);
        } else {
            assert!(!sheep.loose.unwrap().alive);
        }
    }
}

#[test]
fn a_save_in_the_middle_of_a_hunt_continues_exactly() {
    let mut play = Play::new(0.5 * ADULT, 0, 170.0, 60.0);
    play.steer.ahead = 1.0;
    play.watch();
    play.step(Some(Command::Hunt(true)));
    let saves = |play: &mut Play| {
        let bytes = play.sim.save().to_bytes();
        let mut other = Play::new(ADULT, 0, 100.0, 60.0);
        other.sim.load(&Save::from_bytes(&bytes).unwrap());
        for _ in 0..240 {
            play.sim.step(&[]);
            other.sim.step(&[]);
        }
        play.now = play.sim.snapshot();
        assert_eq!(play.now, other.sim.snapshot());
    };
    play.wait(1.0);
    saves(&mut play);
    play.until(60.0, "a catch", |play| play.held().is_some());
    play.wait(0.3);
    saves(&mut play);
}

#[test]
fn it_toasts_a_sheep_from_the_air_and_then_snatches_it() {
    each(|mass| {
        let mut play = Play::new(mass, 2, 230.0, 45.0);
        play.steer.ahead = 1.0;
        play.watch();
        // The player looks at a sheep and breathes when it is close enough.
        let reach = 50.0 * play.size;
        play.until(40.0, "the way there", |play| {
            play.watches.and_then(|id| play.sheep(id)).is_some_and(|sheep| sheep.position.distance(play.me().pose.position) < reach)
        });
        play.step(Some(Command::Breathe(true)));
        let fire = play.until(6.0, "toasting", |play| play.now.animals.iter().any(|sheep| sheep.toasted > 0.5));
        play.step(Some(Command::Breathe(false)));
        let id = play.now.animals.iter().max_by(|a, b| a.toasted.total_cmp(&b.toasted)).unwrap().id;
        // It only looks where the sheep is, and holds one key.
        play.watches = Some(id);
        play.step(Some(Command::Hunt(true)));
        let caught = play.until(60.0, "a catch", |play| play.held().is_some());
        let held = play.held().map(|(sheep, _)| (sheep.id, sheep.toasted)).unwrap();
        let before = play.me().fed;
        play.until(12.0, "a meal", |play| play.sheep(held.0).is_none());
        println!(
            "{mass:.0} kg: {fire:.1} s of fire, caught {caught:.1} s later, toasted {:.2}, fed {before:.2} to {:.2}",
            held.1,
            play.me().fed
        );
        assert!(play.me().fed > before);
    });
}

#[test]
fn burning_grass_frightens_sheep_and_toasts_what_lies_in_it() {
    let mut play = Play::new(ADULT, 2, 36.0, 0.5);
    // Dragons themselves don't frighten these.
    let numbers = Definitions::read(&assets().join("data")).unwrap();
    let mut numbers = numbers;
    numbers.regions = regions(&numbers, &HERDS[2..3]);
    numbers.temperaments.iter_mut().for_each(|life| life.fears.flee_metres = 0.5);
    play.sim.tune(numbers);
    let id = play.watch();
    play.until(30.0, "peace", |play| play.now.animals.iter().all(|sheep| sheep.doing != Doing::Flee));
    let burns = |play: &Play, sheep: &Animal| play.sim.burns().burning(sheep.middle(creatures()), 0.8, play.now.tick);
    // They ran from its arrival, so it goes after them.
    let at = play.sheep(id).unwrap().position + DVec3::new(0.0, 0.0, 22.0);
    play.step(Some(Command::Move(at.with_y(f64::from(land().island.height(at.x, at.z)) + 0.5))));
    play.wait(1.0);
    play.step(Some(Command::Breathe(true)));
    play.until(6.0, "fire", |play| play.now.animals.iter().any(|sheep| sheep.loose.is_some()));
    let id = play.now.animals.iter().find(|sheep| sheep.loose.is_some()).unwrap().id;
    let fled = play.now.animals.iter().filter(|sheep| sheep.doing == Doing::Flee).count();
    let before = play.sheep(id).unwrap().clone();
    play.step(Some(Command::Breathe(false)));
    play.wait(3.0);
    let after = play.sheep(id).unwrap().clone();
    println!("{fled} flee, burning {}, toasted {:.2} to {:.2}", burns(&play, &after), before.toasted, after.toasted);
    assert!(fled > 0 && burns(&play, &after) && before.toasted < 0.6);
    // Well done, and not burnt.
    assert!((0.9..1.3).contains(&after.toasted));
}

#[test]
fn hunger_comes_slowly_and_herds_grow_back() {
    let mut play = Play::with(ADULT, 170.0, 60.0, |herds| vec![Herd { females: 4, males: 1, young: 0, ..herds[0] }]);
    play.steer.ahead = 1.0;
    play.watch();
    play.step(Some(Command::Hunt(true)));
    play.until(60.0, "a catch", |play| play.held().is_some());
    play.watches = None;
    // Up, before it gets to the forest.
    play.steer.aim = play.me().velocity.with_y(0.0).normalize().with_y(0.5).normalize();
    play.until(12.0, "a meal", |play| play.now.animals.len() == 4);
    let fed = play.me().fed;
    let far = land().island.place("nest").unwrap() + DVec3::Y * 200.0;
    play.step(Some(Command::Move(far)));
    for _ in 0..200 * 60 {
        play.sim.step(&[]);
    }
    play.now = play.sim.snapshot();
    println!("fed {fed:.3}, and {:.3} after 200 s", play.me().fed);
    assert!(play.me().fed < fed - 0.05 && play.me().fed > fed - 0.4);
    assert_eq!(play.now.animals.len(), 5);
}
