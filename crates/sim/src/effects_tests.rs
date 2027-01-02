//! Each piece of an effect, and all of them together. Most effects here are made up, so that no test knows what is in the
//! game today.

use std::path::Path;
use std::sync::Arc;

use ::deeds::Deed;
use defs::{
    Act, Again, Change, Changeable, DeedName, Definitions, Effect, Flow, Give, Hurry, Measure, MeasureName, Motion, NewDragon, Pool,
};
use defs::{Reaction, Tag, When};
use dragon_core::glam::DVec3;
use dragon_core::{EntityId, PlayerId, TICK};
use flight::Mind;
use protocol::{Command, Order};
use world::island::Island;
use world::trunks::Trunks;

use crate::components::Effects;
use crate::effects::Flows;
use crate::when::{Seen, Tags};
use crate::{Land, Reflexes, Simulation};

const HEALTH: usize = Pool::Health as usize;

fn assets() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// In the air, half well, and somewhat fast.
fn calm() -> Seen {
    let measures = MeasureName::ALL.map(|of| match of {
        MeasureName::Speed => 20.0,
        MeasureName::Height => 100.0,
        MeasureName::Weight => 2000.0,
        _ => 0.5,
    });
    Seen { motion: Motion::Air, measures, tags: Tags::default(), hour: 12.0 }
}

fn lies_still() -> Seen {
    let mut seen = Seen { motion: Motion::Ground, ..calm() };
    seen.measures[MeasureName::Speed as usize] = 0.0;
    seen
}

/// An effect that does nothing yet.
fn lasting(seconds: f32) -> Effect {
    Effect {
        lasts_seconds: seconds,
        again: Again::Renews,
        at_most: None,
        makes: Vec::new(),
        clears: Vec::new(),
        keeps_off: Vec::new(),
        over_time: Vec::new(),
        changes: Vec::new(),
        stops: Vec::new(),
        only_while: Vec::new(),
        ends_when: Vec::new(),
        passes_faster: Vec::new(),
        when_full: Vec::new(),
        at_end: Vec::new(),
        reactions: Vec::new(),
        reacts_again_seconds: None,
    }
}

/// Whoever does this to somebody with it gets another effect.
fn hot_scales(deed: DeedName, which: u32) -> Effect {
    let burns = Reaction {
        when_does: Vec::new(),
        when_suffers: vec![deed],
        self_gets: Vec::new(),
        other_gets: vec![Give { effect: which, power: 1.0 }],
    };
    Effect { reactions: vec![burns], reacts_again_seconds: Some(2.0), ..lasting(60.0) }
}

fn adds_up(seconds: f32, most: f32) -> Effect {
    Effect { again: Again::AddsUp, at_most: Some(most), ..lasting(seconds) }
}

fn when() -> When {
    When { motion: Vec::new(), measures: Vec::new(), is: Vec::new(), is_not: Vec::new(), hour_from: None, hour_until: None }
}

fn hurts(points: f32) -> Vec<Flow> {
    vec![Flow { pool: Pool::Health, each_second: -points }]
}

fn change(what: Changeable, times: f32) -> Vec<Change> {
    vec![Change { what, times }]
}

/// One dragon, and the effects that there are.
struct Trial {
    defs: Definitions,
    on: Effects,
    seen: Seen,
}

impl Trial {
    fn new(effects: impl Into<Vec<Effect>>) -> Self {
        let game = Definitions::read(&assets().join("data")).unwrap();
        Self { defs: Definitions { effects: effects.into(), ..game }, on: Effects::default(), seen: calm() }
    }

    /// Goes on for some seconds, and gives the share of each pool that came or went.
    fn wait(&mut self, seconds: f32) -> Flows {
        let mut sum = Flows::default();
        for _ in 0..(seconds / TICK as f32).round() as u32 {
            let flows = self.on.go_on(&self.defs.effects, &self.defs.change_limits, self.seen);
            sum.iter_mut().zip(flows).for_each(|(sum, much)| *sum += much);
        }
        sum
    }

    /// The same after an effect was given.
    fn with(&mut self, which: u32, power: f32, seconds: f32) -> Flows {
        self.on.give(which, power);
        self.wait(seconds)
    }

    /// How strong each one is that is there.
    fn there(&self) -> Vec<(u32, f32)> {
        self.on.running.iter().map(|one| (one.which, one.power)).collect()
    }
}

#[track_caller]
fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 0.006, "{a} and not {b}");
}

#[test]
fn it_hurts_until_time_or_something_else_ends_it() {
    let water = When { motion: vec![Motion::Water], ..when() };
    let beaten = When { is: vec![Tag::Beaten], ..when() };
    let fire = Effect { over_time: hurts(2.5), ends_when: vec![water, beaten], makes: vec![Tag::Burning], ..lasting(4.0) };
    let mut trial = Trial::new([fire]);
    near(trial.with(0, 1.0, 10.0)[HEALTH], -0.1);
    near(trial.with(0, 2.0, 10.0)[HEALTH], -0.2);
    // Again begins anew, and doesn't count twice.
    trial.with(0, 1.0, 1.0);
    assert!(trial.on.is(Tag::Burning));
    near(trial.with(0, 1.0, 10.0)[HEALTH], -0.1);
    assert!(!trial.on.is(Tag::Burning));
    trial.with(0, 1.0, 1.0);
    trial.seen.motion = Motion::Water;
    near(trial.wait(5.0)[HEALTH], 0.0);
    near(trial.with(0, 1.0, 5.0)[HEALTH], 0.0);
    trial.seen = Seen { tags: Tags::default().with(Tag::Beaten, true), ..calm() };
    near(trial.with(0, 1.0, 5.0)[HEALTH], 0.0);
}

#[test]
fn a_wound_adds_up_and_rest_helps() {
    let still =
        When { motion: vec![Motion::Ground], measures: vec![Measure { of: MeasureName::Speed, above: None, below: Some(0.5) }], ..when() };
    let wound = Effect { over_time: hurts(0.8), passes_faster: vec![Hurry { whenever: vec![still], faster: 4.0 }], ..adds_up(12.0, 3.0) };
    let mut trial = Trial::new([wound]);
    (0..5).for_each(|_| _ = trial.with(0, 1.0, 0.1));
    assert_eq!(trial.there(), [(0, 3.0)]);
    near(trial.wait(20.0)[HEALTH], -3.0 * 0.008 * 11.9);
    trial.seen = lies_still();
    near(trial.with(0, 1.0, 20.0)[HEALTH], -0.008 * 3.0);
    // One that is very strong is no more than that either.
    trial.with(0, 8.0, 0.1);
    assert_eq!(trial.there(), [(0, 3.0)]);
}

#[test]
fn the_stronger_one_stays() {
    let mut trial = Trial::new([Effect { again: Again::KeepsStronger, ..lasting(8.0) }]);
    trial.with(0, 2.0, 0.1);
    trial.with(0, 0.5, 0.1);
    assert_eq!(trial.there(), [(0, 2.0)]);
}

#[test]
fn it_counts_as_long_as_it_is_given_and_never_too_much() {
    let shells = Effect { changes: [change(Changeable::HarmTaken, 0.94), change(Changeable::Weight, 1.04)].concat(), ..lasting(0.2) };
    let mut trial = Trial::new([shells]);
    (0..60).for_each(|_| _ = trial.with(0, 6.0, TICK as f32));
    near(trial.on.times(Changeable::HarmTaken), 0.94_f32.powi(6));
    near(trial.on.times(Changeable::Weight), 1.04_f32.powi(6));
    trial.with(0, 400.0, 0.1);
    for what in [Changeable::HarmTaken, Changeable::Weight] {
        let limit = &trial.defs.change_limits[what as usize];
        near(trial.on.times(what), if what == Changeable::Weight { limit.limit_most } else { limit.limit_least });
    }
    trial.wait(0.3);
    assert!(trial.on.running.is_empty() && trial.on.times(Changeable::HarmTaken) == 1.0);
}

#[test]
fn of_some_only_the_last_one_counts() {
    let meal = |what| Effect { makes: vec![Tag::Burning], clears: vec![Tag::Burning], changes: change(what, 1.25), ..lasting(60.0) };
    let mut trial = Trial::new([meal(Changeable::StrengthReturns), meal(Changeable::FireReturns)]);
    trial.with(0, 1.0, 1.0);
    near(trial.on.times(Changeable::StrengthReturns), 1.25);
    trial.with(1, 1.0, 1.0);
    assert_eq!([Changeable::StrengthReturns, Changeable::FireReturns].map(|what| trial.on.times(what)), [1.0, 1.25]);
}

#[test]
fn one_keeps_another_off() {
    let fire = Effect { makes: vec![Tag::Burning], over_time: hurts(2.5), ..lasting(4.0) };
    let wet = Effect { clears: vec![Tag::Burning], keeps_off: vec![Tag::Burning], ..lasting(10.0) };
    let mut trial = Trial::new([fire, wet]);
    trial.with(0, 1.0, 1.0);
    trial.with(1, 1.0, 0.1);
    assert_eq!(trial.there(), [(1, 1.0)]);
    near(trial.with(0, 1.0, 5.0)[HEALTH], 0.0);
    trial.wait(10.0);
    near(trial.with(0, 1.0, 5.0)[HEALTH], -0.1);
}

#[test]
fn what_is_full_turns_into_something_else() {
    let burns = When { is: vec![Tag::Burning], ..when() };
    let cold = Effect { when_full: vec![1], ends_when: vec![burns.clone()], ..adds_up(6.0, 5.0) };
    let stiff = Effect { stops: Act::ALL.to_vec(), ends_when: vec![burns], ..lasting(3.0) };
    let fire = Effect { makes: vec![Tag::Burning], ..lasting(4.0) };
    let mut trial = Trial::new([cold, stiff, fire]);
    (0..4).for_each(|_| _ = trial.with(0, 1.0, 0.5));
    assert!(trial.there() == [(0, 4.0)] && Act::ALL.iter().all(|act| !trial.on.stops(*act)));
    trial.with(0, 1.0, 0.5);
    assert!(trial.there() == [(1, 1.0)] && Act::ALL.iter().all(|act| trial.on.stops(*act)));
    trial.with(2, 1.0, 0.1);
    assert!(trial.there() == [(2, 1.0)] && Act::ALL.iter().all(|act| !trial.on.stops(*act)));
    // All at once is as much as one after another.
    trial.wait(5.0);
    trial.with(0, 9.0, 0.1);
    assert_eq!(trial.there(), [(1, 1.0)]);
}

#[test]
fn one_follows_another() {
    let tired = Effect { changes: change(Changeable::StrengthReturns, 0.5), ..lasting(15.0) };
    let wind = Effect { over_time: vec![Flow { pool: Pool::Strength, each_second: 15.0 }], at_end: vec![1], ..lasting(4.0) };
    let mut trial = Trial::new([tired, wind].into_iter().rev().collect::<Vec<_>>());
    near(trial.with(0, 1.0, 4.1)[Pool::Strength as usize], 0.6);
    near(trial.on.times(Changeable::StrengthReturns), 0.5);
    trial.wait(20.0);
    assert!(trial.on.running.is_empty());
}

#[test]
fn some_only_work_at_times() {
    let night = Effect {
        only_while: vec![When { hour_from: Some(20.0), hour_until: Some(5.0), ..when() }],
        changes: change(Changeable::Noticed, 0.5),
        ..lasting(1.0)
    };
    let mut trial = Trial::new([night]);
    for (hour, much) in [(12.0, 1.0), (21.5, 0.5), (3.0, 0.5), (5.0, 1.0)] {
        trial.seen.hour = hour;
        trial.with(0, 1.0, 0.1);
        near(trial.on.times(Changeable::Noticed), much);
    }
}

#[test]
fn it_reacts_once_and_then_rests() {
    let (me, other) = (EntityId(1), EntityId(2));
    let bite = |who, to| [Deed { to: Some(to), ..Deed::new(DeedName::Bites, who, DVec3::ZERO) }];
    let courage = Reaction {
        when_does: vec![DeedName::Bites],
        when_suffers: Vec::new(),
        self_gets: vec![Give { effect: 2, power: 0.5 }],
        other_gets: Vec::new(),
    };
    let brave = Effect { reactions: vec![courage], reacts_again_seconds: Some(1.0), ..lasting(60.0) };
    let mut trial = Trial::new([hot_scales(DeedName::Bites, 2), brave, lasting(4.0)]);
    let react = |trial: &mut Trial, deeds: &[Deed]| trial.on.react(&trial.defs.effects, me, deeds);
    assert_eq!(react(&mut trial, &bite(other, me)), [], "it reacts without an effect");
    trial.with(0, 3.0, 0.1);
    trial.with(1, 1.0, 0.1);
    assert_eq!(react(&mut trial, &[]), []);
    // Twice as strong is twice as much. Who else was bitten doesn't matter.
    assert_eq!(react(&mut trial, &bite(other, EntityId(3))), []);
    assert_eq!(react(&mut trial, &[bite(other, me), bite(other, me)].concat()), [(other, 2, 3.0)]);
    // To give it again doesn't make it rest less.
    for _ in 0..100 {
        trial.with(0, 3.0, TICK as f32);
        assert_eq!(react(&mut trial, &bite(other, me)), []);
    }
    trial.wait(1.0);
    assert_eq!(react(&mut trial, &bite(other, me)), [(other, 2, 3.0)]);
    assert_eq!(trial.there(), [(0, 3.0), (1, 1.0)]);
    assert_eq!(react(&mut trial, &bite(me, other)), []);
    trial.wait(0.1);
    assert_eq!(trial.there(), [(0, 3.0), (1, 1.0), (2, 0.5)]);
}

#[test]
fn it_reacts_only_while_it_does_something() {
    let by_night = vec![When { hour_from: Some(20.0), hour_until: Some(5.0), ..when() }];
    let mut trial = Trial::new([Effect { only_while: by_night, ..hot_scales(DeedName::Bites, 1) }, lasting(4.0)]);
    let bite = [Deed { to: Some(EntityId(1)), ..Deed::new(DeedName::Bites, EntityId(2), DVec3::ZERO) }];
    trial.with(0, 1.0, 0.1);
    assert_eq!(trial.on.react(&trial.defs.effects, EntityId(1), &bite), []);
    trial.seen.hour = 23.0;
    trial.wait(0.1);
    assert_eq!(trial.on.react(&trial.defs.effects, EntityId(1), &bite), [(EntityId(2), 1, 1.0)]);
}

/// Each catches fire from the other one's scales, and that is the end of it.
#[test]
fn two_dragons_with_hot_scales_dont_go_on_forever() {
    let burning = Effect { makes: vec![Tag::Burning], over_time: hurts(0.1), ..lasting(4.0) };
    // The first of them is the number that comes after those of the game.
    let first = Definitions::read(&assets().join("data")).unwrap().effects.len() as u32;
    let (mut sim, _) = simulation(&[burning, hot_scales(DeedName::Bites, first)]);
    sim.step(&[Order { player: PlayerId(1), command: Command::Duel(Some(2000.0)) }]);
    let (mut bites, mut burned) = (0, 0);
    for tick in 0..60 * 90 {
        if tick < 60 * 60 {
            let mut all = sim.world.query::<&mut Effects>();
            all.iter_mut(&mut sim.world).for_each(|mut effects| effects.give(first + 1, 1.0));
        }
        // The player bites too, at whoever is in front of its jaws.
        sim.step(&[Order { player: PlayerId(1), command: Command::Bite(tick % 90 < 45) }]);
        bites += sim.deeds().iter().filter(|deed| deed.deed == DeedName::Bites).count();
        for deed in sim.deeds().iter().filter(|deed| deed.deed == DeedName::Kindles) {
            burned += 1;
            // It is the one with the scales who did that, also to somebody whom nobody has hurt yet.
            assert!(deed.who.is_some() && deed.who != deed.to, "nobody knows who did that: {deed:?}");
        }
        if tick > 60 * 60 {
            sim.step(&[Order { player: PlayerId(1), command: Command::Duel(None) }]);
        }
    }
    println!("{burned} times on fire from {bites} bites");
    assert!(bites > 3 && burned > 0 && burned <= bites, "{burned} times on fire from {bites} bites");
    assert!(sim.snapshot().dragons.iter().all(|dragon| dragon.effects.iter().all(|one| one.which != first)), "somebody still burns");
}

#[test]
fn whatever_comes_at_once_stays_within_its_limits_and_ends() {
    // Those of the game, and for each thing that can change one more that does far too much.
    let game = Trial::new([]).defs;
    let made_up = Changeable::ALL.iter().flat_map(|what| {
        [0.2, 9.0].map(|times| Effect { changes: change(*what, times), over_time: hurts(times), ..adds_up(5.0 * times, 6.0) })
    });
    let mut trial = Trial::new(Definitions::read(&assets().join("data")).unwrap().effects.into_iter().chain(made_up).collect::<Vec<_>>());
    let count = trial.defs.effects.len() as u32;
    let mut luck = 7_u32;
    let mut random = |below: u32| {
        luck = luck.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (luck >> 8) % below
    };
    let mut most = 0;
    for tick in 0..60_000 {
        if random(6) == 0 {
            trial.on.give(random(count), 0.25 * random(40) as f32);
        }
        if tick % 97 == 0 {
            trial.seen = Seen {
                motion: Motion::ALL[random(3) as usize],
                measures: MeasureName::ALL.map(|_| 0.1 * random(11) as f32),
                tags: Tags::default().with(Tag::Beaten, random(9) == 0),
                hour: random(24) as f32,
            };
        }
        trial.wait(TICK as f32);
        for (what, limit) in Changeable::ALL.into_iter().zip(&game.change_limits) {
            assert!((limit.limit_least..=limit.limit_most).contains(&trial.on.times(what)) && limit.limits == what);
        }
        most = most.max(trial.on.running.len());
        let mut all: Vec<_> = trial.on.running.iter().map(|one| one.which).collect();
        all.sort_unstable();
        assert!(all.windows(2).all(|two| two[0] != two[1]), "one is there twice");
    }
    let longest: f32 = trial.defs.effects.iter().map(|one| one.lasts_seconds).sum();
    trial.seen = calm();
    trial.wait(longest);
    assert!(most > 10 && trial.on.running.is_empty() && trial.on.given.is_empty(), "{most} at once, and {:?} never ends", trial.there());
}

/// A game with one dragon, and with more effects than usual. Gives the place of the first of those.
fn simulation(more: &[Effect]) -> (Simulation, u32) {
    let assets = assets();
    let island = Arc::new(Island::load(&assets.join("island")).unwrap());
    let nature = world::nature::Nature::read(&assets.join("data")).unwrap();
    let land = Land { trunks: Arc::new(Trunks::new(&island, &nature)), island };
    let mut numbers = Definitions::read(&assets.join("data")).unwrap();
    let first = numbers.effects.len() as u32;
    numbers.effects.extend_from_slice(more);
    numbers.regions.clear();
    let mind = Arc::new(Mind::load(assets.join("data/flight.mind")).unwrap());
    let new_dragon = NewDragon { new_mass: 2000.0, appears_at: "meadow".into() };
    let mut sim = Simulation::new(land, Reflexes(mind), Definitions { new_dragon, ..numbers });
    sim.step(&[Order { player: PlayerId(1), command: Command::Join }]);
    (sim, first)
}

impl Simulation {
    fn on(&mut self) -> bevy_ecs::prelude::Mut<'_, Effects> {
        let mut all = self.world.query::<&mut Effects>();
        all.single_mut(&mut self.world).unwrap()
    }
}

/// What a dragon has after some seconds on the ground with an effect that is given in each tick.
fn after(effect: Option<Effect>, seconds: u32, breathes: bool) -> protocol::Dragon {
    let (mut sim, first) = simulation(effect.as_slice());
    for _ in 0..seconds * 60 {
        if effect.is_some() {
            sim.on().give(first, 1.0);
        }
        sim.step(&[Order { player: PlayerId(1), command: Command::Breathe(breathes) }]);
    }
    sim.snapshot().dragons[0].clone()
}

#[test]
fn the_simulation_feels_them() {
    let smoke = Effect { stops: vec![Act::Fire], ..lasting(0.2) };
    let (usual, smoke) = (after(None, 3, true), after(Some(smoke), 3, true));
    assert!(usual.breath.length() > 0.9 && smoke.breath.length() == 0.0 && smoke.fuel > usual.fuel);
    let salt = Effect { changes: change(Changeable::Thirst, 3.0), ..lasting(0.2) };
    let (usual, salt) = (after(None, 20, false), after(Some(salt), 20, false));
    let begins = simulation(&[]).0.snapshot().dragons[0].water;
    near((begins - salt.water) / (begins - usual.water), 3.0);
    near(after(Some(Effect { over_time: hurts(1.0), ..lasting(0.2) }), 5, false).fight.life, 0.95);
}

#[test]
fn a_save_keeps_them() {
    let all = [
        Effect { over_time: hurts(1.0), ..lasting(4.0) },
        Effect { changes: change(Changeable::Hunger, 2.0), ..adds_up(6.0, 5.0) },
        Effect { at_end: vec![0], ..lasting(1.5) },
        Effect { stops: vec![Act::Fire], ..lasting(600.0) },
    ];
    let (mut sim, first) = simulation(&all);
    (0..4).for_each(|i| sim.on().give(first + i, 1.5));
    (0..30).for_each(|_| sim.step(&[]));
    sim.on().give(first + 1, 1.0);
    let save = crate::Save::from_bytes(&sim.save().to_bytes()).unwrap();
    let mut other = simulation(&all).0;
    other.load(&save);
    for _ in 0..600 {
        sim.step(&[]);
        other.step(&[]);
        assert_eq!(sim.snapshot(), other.snapshot());
    }
    assert!(!sim.snapshot().dragons[0].effects.is_empty());
}

#[test]
#[ignore = "only says how long it takes"]
fn many_cost_little() {
    let one =
        |what: &Changeable| Effect { changes: change(*what, 1.01), over_time: hurts(0.01), makes: vec![Tag::Burning], ..lasting(9.0) };
    for each in [1, 5, 20] {
        let effects: Vec<_> = Changeable::ALL.iter().cycle().take(each).map(one).collect();
        let mut all: Vec<Trial> = (0..128).map(|_| Trial::new(effects.clone())).collect();
        let mut took = Vec::new();
        for _ in 0..300 {
            for trial in &mut all {
                (0..each as u32).for_each(|which| trial.on.give(which, 1.0));
            }
            let start = std::time::Instant::now();
            for trial in &mut all {
                std::hint::black_box(trial.on.go_on(&trial.defs.effects, &trial.defs.change_limits, trial.seen));
            }
            took.push(start.elapsed().as_secs_f64() * 1e3);
        }
        took.sort_by(f64::total_cmp);
        println!("128 dragons with {each} each: {:.4} ms in the middle, {:.4} ms at most", took[150], took[299]);
    }
}
