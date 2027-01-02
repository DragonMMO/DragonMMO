//! The list of what dragons did, compared with what one sees of them in snapshots.

mod pastures;

use std::path::Path;
use std::sync::{Arc, OnceLock};

use deeds::Deed;
use defs::{DeedName, Definitions, Diet, NewDragon};
use dragon_core::PlayerId;
use dragon_core::glam::{DVec3, Vec3};
use flight::Mind;
use flight::anatomy::ADULT;
use protocol::{Command, Dragon, Mode, Order, Snapshot, Steer};
use sim::pasture::Homes;
use sim::{Land, Reflexes, Save, Simulation};
use world::island::Island;
use world::trunks::Trunks;

use crate::pastures::{HERDS, Herd};

const ME: PlayerId = PlayerId(1);
const OTHER: PlayerId = PlayerId(2);
const HITS: [DeedName; 3] = [DeedName::Bites, DeedName::Claws, DeedName::Blasts];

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

fn place(name: &str) -> DVec3 {
    land().island.place(name).unwrap()
}

/// So many metres above the ground or the water there.
fn above(at: DVec3, high: f64) -> DVec3 {
    let (height, water) = land().island.height_and_water(at.x, at.z);
    at.with_y(f64::from(water.map_or(height, |water| water.max(height))) + high)
}

struct Play {
    sim: Simulation,
    now: Snapshot,
    steer: Steer,
    /// All deeds so far.
    deeds: Vec<Deed>,
}

impl Play {
    /// An adult, and these herds.
    fn new(herds: &[Herd]) -> Self {
        let mind = Mind::load(assets().join("data/flight.mind")).unwrap();
        let numbers = Definitions::read(&assets().join("data")).unwrap();
        let homes = Homes { herds: pastures::herds(&numbers, herds), ..Default::default() };
        let new_dragon = NewDragon { new_mass: ADULT, appears_at: "meadow".into() };
        // Hungry enough for a whole sheep, and thirsty.
        let diet = Diet { begins_fed: 0.3, begins_watered: 0.3, ..numbers.diet };
        let sim = Simulation::with_homes(land(), Reflexes(Arc::new(mind)), Definitions { diet, new_dragon, ..numbers }, homes);
        let mut play = Self { sim, now: Snapshot::default(), steer: Steer::default(), deeds: Vec::new() };
        play.say(&[Command::Join]);
        play
    }

    fn say(&mut self, commands: &[Command]) {
        self.all_say(&commands.iter().map(|command| (ME, command.clone())).collect::<Vec<_>>());
    }

    fn all_say(&mut self, commands: &[(PlayerId, Command)]) {
        let all = commands.iter().cloned().chain([(ME, Command::Steer(self.steer))]);
        self.sim.step(&all.map(|(player, command)| Order { player, command }).collect::<Vec<_>>());
        self.deeds.extend_from_slice(self.sim.deeds());
        self.now = self.sim.snapshot();
    }

    fn until(&mut self, seconds: f64, what: &str, done: impl Fn(&Self) -> bool) {
        for _ in 0..(seconds * 60.0) as u32 {
            if done(self) {
                return;
            }
            self.say(&[]);
        }
        panic!("{what} takes longer than {seconds} s: {:?}", self.deeds);
    }

    fn me(&self) -> &Dragon {
        self.now.of(ME).unwrap()
    }

    fn did(&self, deed: DeedName) -> Vec<Deed> {
        self.deeds.iter().filter(|one| one.deed == deed).copied().collect()
    }

    /// Runs to the nearest animal and takes it, as a player does.
    fn hunts(&mut self, until: DeedName) {
        let (me, before) = (self.me().pose.position, self.did(until).len());
        let far = |at: DVec3| at.distance(me);
        let prey = self.now.animals.iter().min_by(|a, b| far(a.position).total_cmp(&far(b.position))).unwrap().id;
        let creatures = Definitions::read(&assets().join("data")).unwrap().creatures;
        self.say(&[Command::Hunt(true)]);
        for _ in 0..60 * 60 {
            if self.did(until).len() > before {
                break;
            }
            if let Some(animal) = self.now.animals.iter().find(|animal| animal.id == prey) {
                let held = animal.loose.is_some_and(|loose| loose.held.is_some());
                let to = (animal.middle(&creatures) - self.me().pose.position).as_vec3().normalize();
                self.steer = Steer { aim: to, ahead: if held { 0.0 } else { 1.0 }, ..Default::default() };
            }
            self.say(&[]);
        }
        self.steer = Steer::default();
        self.say(&[Command::Hunt(false)]);
        assert_eq!(self.did(until).len(), before + 1, "{until:?}: {:?}", self.deeds);
    }
}

#[test]
fn it_says_how_a_dragon_gets_around() {
    let mut play = Play::new(&[]);
    let down = Steer { aim: Vec3::NEG_Z, ahead: -1.0, up: -1.0, ..Default::default() };
    // Nobody has done what an order for testing did.
    play.say(&[Command::Move(above(DVec3::new(600.0, 0.0, 330.0), 20.0))]);
    assert_eq!(play.deeds, []);
    // The second roar comes too soon.
    play.say(&[Command::Roar]);
    play.say(&[Command::Roar]);
    play.steer = down;
    play.until(20.0, "a splash", |play| play.me().pose.mode == Mode::Water);
    play.say(&[Command::Move(above(place("meadow"), 12.0))]);
    play.until(15.0, "a landing", |play| play.me().pose.mode == Mode::Ground);
    play.steer = Steer { aim: Vec3::NEG_Z, up: 1.0, ahead: 1.0, burst: true, ..Default::default() };
    play.until(5.0, "a start", |play| play.me().pose.mode == Mode::Air);
    let me = play.me().id;
    for deed in [DeedName::Roars, DeedName::Splashes, DeedName::Lands, DeedName::TakesOff] {
        let did = play.did(deed);
        assert!(did.len() == 1 && did[0].who == Some(me) && did[0].to.is_none(), "{deed:?}: {:?}", play.deeds);
    }
    // Flat into the ground.
    play.say(&[Command::Move(above(place("meadow"), 120.0))]);
    play.steer = Steer { aim: Vec3::new(0.0, -1.0, -0.2).normalize(), ahead: 1.0, burst: true, ..Default::default() };
    play.until(15.0, "a crash", |play| play.me().tumbles);
    let crash = play.did(DeedName::Crashes)[0];
    assert!(crash.who == Some(me) && crash.much > 5.0 && crash.at.distance(play.me().pose.position) < 20.0, "{crash:?}");
}

#[test]
fn it_says_which_animal_a_dragon_caught_and_ate() {
    let herd = HERDS[2];
    let mut play = Play::new(&[herd]);
    play.say(&[Command::Move(above(DVec3::new(herd.at[0], 0.0, herd.at[1] + 24.0), 0.5))]);
    play.hunts(DeedName::Catches);
    let caught = play.did(DeedName::Catches)[0];
    play.say(&[Command::Drop]);
    play.until(5.0, "a toss", |play| !play.did(DeedName::LetsGo).is_empty());
    let lost = play.did(DeedName::LetsGo)[0];
    assert_eq!((caught.who, caught.to, caught.creature), (Some(play.me().id), lost.to, lost.creature));
    assert!(play.did(DeedName::Scares).iter().all(|deed| deed.who == caught.who), "{:?}", play.deeds);
    assert!(!play.did(DeedName::Scares).is_empty(), "the herd sees it");
    let fed = play.me().fed;
    play.hunts(DeedName::Eats);
    let meal = play.did(DeedName::Eats)[0];
    let (creature, form) = meal.creature.unwrap();
    let creatures = Definitions::read(&assets().join("data")).unwrap().creatures;
    // It is gone by then, so the list is the only one that still knows what it was.
    assert!(play.now.animals.iter().all(|animal| Some(animal.id) != meal.to));
    assert_eq!(meal.much, defs::body_of(&creatures, creature, form).weighs);
    assert!(meal.who == caught.who && play.me().fed > fed);
}

#[test]
fn it_says_when_a_dragon_begins_to_drink() {
    let mut play = Play::new(&[]);
    let [x, z] = land().island.info.lake.middle.map(f64::from);
    play.say(&[Command::Move(above(DVec3::new(x, 0.0, z), 0.5))]);
    play.until(10.0, "swimming", |play| play.me().pose.mode == Mode::Water);
    play.say(&[Command::Hunt(true)]);
    play.until(10.0, "a drink", |play| play.me().drinks);
    (0..60).for_each(|_| play.say(&[]));
    let drinks = play.did(DeedName::Drinks);
    assert!(drinks.len() == 1 && drinks[0].who == Some(play.me().id), "{:?}", play.deeds);
}

/// A ball of fire hits the other one and sets it on fire. Nobody bit it.
#[test]
fn it_tells_a_fireball_from_a_bite() {
    let mut play = Play::new(&[]);
    let from = above(place("meadow"), 150.0);
    play.steer = Steer { aim: Vec3::NEG_Z, ahead: 1.0, ..Default::default() };
    play.all_say(&[(OTHER, Command::Join)]);
    let ahead = from - DVec3::Z * 60.0;
    play.all_say(&[(ME, Command::Move(from)), (OTHER, Command::Move(ahead)), (OTHER, Command::Steer(play.steer))]);
    (0..60 * 5).for_each(|_| play.say(&[]));
    for _ in 0..60 * 7 {
        let (me, other) = (play.me().clone(), play.now.of(OTHER).unwrap().clone());
        // It keeps the speed of its dragon, so the other one only gets away by what it is faster.
        let left = f64::from((other.pose.position - me.pose.position).as_vec3().length() / 58.0);
        let at = other.pose.position + other.velocity.as_dvec3() * left;
        let charges = play.now.balls.is_empty() && me.fight.hurls.length() < 0.99 && play.did(DeedName::Blasts).is_empty();
        play.say(&[Command::Fireball(charges.then_some(at))]);
        let Some(hit) = play.did(DeedName::Blasts).first().copied() else { continue };
        let now = play.now.of(OTHER).unwrap();
        assert_eq!((hit.who, hit.to, hit.much), (Some(me.id), Some(other.id), now.fight.blow.unwrap().harm));
        // Whatever somebody gives begins with the next tick.
        play.say(&[]);
        let kindled = play.did(DeedName::Kindles);
        assert!(kindled.len() == 1 && (kindled[0].who, kindled[0].to) == (hit.who, hit.to), "{:?}", play.deeds);
        assert_eq!(play.did(DeedName::Bites), []);
        return;
    }
    panic!("the ball misses: {:?}", play.deeds);
}

/// Every blow that a snapshot shows is in the list, and so is every defeat. It makes no difference if the game is saved and loaded.
#[test]
fn it_says_who_hit_whom_and_who_won() {
    let fight = |seed: u32| {
        let begin = |sim: &mut Simulation, commands: &[Command]| {
            sim.step(&commands.iter().map(|command| Order { player: ME, command: command.clone() }).collect::<Vec<_>>());
        };
        let mut sim = Play::new(&[]).sim;
        begin(&mut sim, &[Command::Move(above(place("meadow"), 110.0 + 12.0 * f64::from(seed)))]);
        // The luck of a mind follows from the moment in which it comes.
        (0..seed).for_each(|_| begin(&mut sim, &[]));
        begin(&mut sim, &[Command::Duel(Some(ADULT)), Command::Auto(true)]);
        let mut other = Play::new(&[]).sim;
        other.load(&sim.save());
        let (mut old, mut hits, mut beaten) = (sim.snapshot(), 0, 0);
        for tick in 0..90 * 60 {
            sim.step(&[]);
            other.step(&[]);
            if tick % 97 == 0 {
                let save = Save::from_bytes(&other.save().to_bytes()).unwrap();
                other.load(&save);
            }
            assert_eq!(sim.deeds(), other.deeds(), "{seed}: a save changes the list in tick {tick}");
            let now = sim.snapshot();
            for dragon in &now.dragons {
                let Some(before) = old.dragons.iter().find(|old| old.id == dragon.id) else { continue };
                let suffered = || sim.deeds().iter().filter(|deed| deed.to == Some(dragon.id));
                let blow = dragon.fight.blow.filter(|blow| before.fight.blow.is_none_or(|old| old.count != blow.count));
                let told: Vec<_> = suffered().filter(|deed| HITS.contains(&deed.deed)).map(|deed| (deed.who.unwrap(), deed.much)).collect();
                assert_eq!(told, blow.map(|blow| (blow.by, blow.harm)).into_iter().collect::<Vec<_>>(), "{seed}: tick {tick}");
                let won: Vec<_> = suffered().filter(|deed| deed.deed == DeedName::Beats).map(|deed| deed.who).collect();
                let gives_up = dragon.fight.beaten && !before.fight.beaten;
                assert_eq!(won.len(), usize::from(gives_up), "{seed}: tick {tick}");
                // There are only two, and nobody crashed alone so hard that it gives up.
                assert!(won.iter().all(|who| who.is_some_and(|who| who != dragon.id)), "{seed}: {won:?} in tick {tick}");
                (hits, beaten) = (hits + told.len(), beaten + won.len());
            }
            old = now;
            if beaten > 0 {
                break;
            }
        }
        (hits, beaten)
    };
    let fights: Vec<_> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..8).map(|seed| scope.spawn(move || fight(seed))).collect();
        running.into_iter().map(|fight| fight.join().unwrap()).collect()
    });
    let (hits, beaten) = fights.iter().fold((0, 0), |sum, fight| (sum.0 + fight.0, sum.1 + fight.1));
    println!("{hits} hits and {beaten} defeats");
    assert!(hits >= 16 && beaten >= 4, "{fights:?}");
}
