//! What is measured, and how. Each measure plays several times, and what differs between the tries is the herd, the side
//! from which the dragon comes, or its heading. There is no other luck, so the same game always gives the same numbers.
//!
//! The numbers in here say how a player plays and how a try is set up. What is right for the game is in the ontology.

use std::f64::consts::TAU;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};

use defs::{Definitions, FormName, Resident};
use dragon_core::glam::{DVec3, Vec3};
use flight::anatomy::{ADULT, HATCHLING, size_of};
use protocol::combat::Bite;
use protocol::{Animal, Command, Snapshot, Steer};
use world::burns::SQUARE;

use crate::pastures::{SHOALS, waters};
use crate::play::{Herd, Play, World};
use crate::targets::BalanceMeasure::{self, *};
use crate::targets::TargetAge::{self, Adult, Hatchling};

/// Its number never changes, see `ontology/creature-numbers.txt`.
const SHEEP: u32 = 0;

/// What came out for a measure and an age. A try that didn't work took forever.
pub struct Value {
    pub measure: BalanceMeasure,
    pub age: Option<TargetAge>,
    pub tries: Vec<f32>,
}

type Measured = (&'static [BalanceMeasure], fn(&World) -> Vec<Value>);

pub const MEASURED: &[Measured] = &[
    // This takes the longest, so it begins first.
    (&[RegrowMinutes, MeadowFeedsMinutes, MeadowFeedsAdults], herds),
    (&[AirCatchSeconds, AirCatchShare], air_catches),
    (&[FootCatchSeconds, FootCatchShare], foot_catches),
    (&[MealsToFill], meals_to_fill),
    (&[BellyMinutes], belly_minutes),
    (&[ToastSeconds, ToastedFillsMore], toasting),
    (&[BurntSquareMetres, CreptShare], burning),
    (&[RunSpeed], running),
    (&[LevelSpeed, SprintSpeed, DiveSpeed, PullOutSeconds, PullOutMetres], flying),
    (&[DrinkSeconds], drinking),
    (&[DuelSeconds, BitesThatLand, HatchlingWins], duels),
];

/// For the worst try.
pub fn less_is_better(measure: BalanceMeasure) -> bool {
    matches!(
        measure,
        AirCatchSeconds
            | FootCatchSeconds
            | MealsToFill
            | ToastSeconds
            | RegrowMinutes
            | CreptShare
            | PullOutSeconds
            | PullOutMetres
            | DrinkSeconds
            | DuelSeconds
    )
}

/// The largest herd of sheep, which is the one on the meadow.
fn largest(world: &World) -> Herd {
    of_sheep(world).into_iter().max_by_key(Herd::count).expect("there are flocks")
}

/// How many tries run now, in all measures together.
static RUNNING: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

/// One of the tries that run now. It makes room when it ends, also if it panics, or the others would wait forever.
struct Turn;

impl Turn {
    /// Waits until a processor is free.
    fn wait() -> Self {
        let most = std::thread::available_parallelism().map_or(1, usize::from);
        let (count, changed) = &RUNNING;
        let count = count.lock().unwrap_or_else(PoisonError::into_inner);
        *changed.wait_while(count, |count| *count >= most).unwrap_or_else(PoisonError::into_inner) += 1;
        Self
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let (count, changed) = &RUNNING;
        *count.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        changed.notify_one();
    }
}

/// Waits until a processor is free, plays, and lets the next one go on.
fn in_turn<T>(play: impl FnOnce() -> T) -> T {
    let _turn = Turn::wait();
    play()
}

/// Does something for each number, all at once.
fn all_at_once<T: Send>(count: usize, play: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(count);
    let work = || {
        let mine = || std::iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed)).take_while(|i| *i < count);
        mine().map(|i| (i, in_turn(|| play(i)))).collect::<Vec<_>>()
    };
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        threads.into_iter().flat_map(|thread| thread.join().expect("a try panicked")).collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, one)| one).collect()
}

/// Plays `count` times with each age, all at once.
fn each<T: Send>(world: &World, count: usize, play: impl Fn(f32, usize) -> T + Sync) -> Vec<(TargetAge, Vec<T>)> {
    let mut all = all_at_once(TargetAge::ALL.len() * count, |i| play(world.ages[i / count], i % count)).into_iter();
    TargetAge::ALL.into_iter().map(|age| (age, all.by_ref().take(count).collect())).collect()
}

fn values(measure: BalanceMeasure, all: Vec<(TargetAge, Vec<f32>)>) -> Vec<Value> {
    all.into_iter().map(|(age, tries)| Value { measure, age: Some(age), tries }).collect()
}

/// A way that is never the same for two tries, and goes to all sides.
fn way(i: usize) -> DVec3 {
    let (x, z) = (i as f64 * 0.618 * TAU).sin_cos();
    DVec3::new(x, 0.0, z)
}

/// The shoals are always the same, because opponents get their luck from how many live in the world before them.
fn with(world: &World, herds: Vec<Herd>) -> Definitions {
    let regions = herds.iter().map(Herd::region).chain(waters(&world.numbers, &SHOALS)).collect();
    Definitions { regions, ..world.numbers.clone() }
}

/// The herds without the herds of deer. Targets that speak of sheep only count these.
fn of_sheep(world: &World) -> Vec<Herd> {
    world.herds.iter().copied().filter(|herd| herd.resident.creature == SHEEP).collect()
}

/// The sheep that stands outermost on one side.
fn outermost(now: &Snapshot, way: DVec3, fits: impl Fn(&Animal) -> bool) -> &Animal {
    let all = now.animals.iter().filter(|sheep| fits(sheep));
    all.max_by(|a, b| a.position.dot(way).total_cmp(&b.position.dot(way)).then(a.id.cmp(&b.id))).expect("every flock has all kinds")
}

/// Sees a herd, flies there and snatches a sheep.
fn air_catches(world: &World) -> Vec<Value> {
    let herds = &of_sheep(world);
    let all = each(world, 4 * herds.len(), |mass, i| {
        let herd = herds[i % herds.len()];
        let at = herd.middle() + way(i) * 170.0;
        let mut play = Play::new(world, mass, with(world, vec![herd]), |_| world.above(at.x, at.z, 60.0));
        play.hunt(true, 60.0).unwrap_or(f32::INFINITY)
    });
    with_share(all, AirCatchSeconds, AirCatchShare)
}

/// How long it took, and how many of all tries worked.
fn with_share(all: Vec<(TargetAge, Vec<f32>)>, seconds: BalanceMeasure, share: BalanceMeasure) -> Vec<Value> {
    let worked = |tries: &[f32]| tries.iter().filter(|seconds| seconds.is_finite()).count() as f32 / tries.len() as f32;
    let shares = all.iter().map(|(age, tries)| (*age, vec![worked(tries)])).collect();
    [values(seconds, all), values(share, shares)].into_iter().flatten().collect()
}

/// Begins on its feet, 25 m from the nearest sheep.
fn foot_catches(world: &World) -> Vec<Value> {
    let herds = &of_sheep(world);
    let all = each(world, 4 * herds.len(), |mass, i| {
        let mut play = Play::new(world, mass, with(world, vec![herds[i % herds.len()]]), |now| {
            let at = outermost(now, way(i), |_| true).position + way(i) * 25.0;
            world.above(at.x, at.z, 0.5)
        });
        play.hunt(false, 60.0).unwrap_or(f32::INFINITY)
    });
    with_share(all, FootCatchSeconds, FootCatchShare)
}

/// How heavy such a sheep is.
fn kilograms(world: &World, form: FormName) -> f32 {
    defs::body_of(&world.numbers.creatures, SHEEP, form).weighs
}

/// Begins with an empty belly over the meadow, and hunts until it is full. All meat is raw. Of the last sheep only the part
/// counts that still fits. It counts in the weight of an ewe, since a lamb is only a quarter of one.
fn meals_to_fill(world: &World) -> Vec<Value> {
    let all = each(world, 6, |mass, i| {
        let herd = largest(world);
        let mut numbers = with(world, vec![herd]);
        numbers.diet.begins_fed = 0.0;
        let full = numbers.diet.belly_holds * mass / numbers.diet.raw_is_worth;
        let at = herd.middle() + way(i) * 170.0;
        let mut play = Play::new(world, mass, numbers, |_| world.above(at.x, at.z, 60.0));
        let mut meals = 0.0;
        while play.seconds() < 600.0 {
            // On foot is fine too.
            play.hunt(true, 60.0);
            let Some((sheep, before, after)) = play.eat() else { continue };
            if after >= 1.0 {
                return meals + (1.0 - before) * full / kilograms(world, FormName::Female);
            }
            meals += kilograms(world, sheep.form) / kilograms(world, FormName::Female);
        }
        f32::INFINITY
    });
    values(MealsToFill, all)
}

/// Flies for some minutes as people do, and works out from what that cost how long a full belly lasts.
fn belly(world: &World, mass: f32, i: usize) -> f32 {
    let mut numbers = with(world, vec![]);
    numbers.diet.begins_fed = 1.0;
    let place = world.land.island.place("plateau").expect("a place of the island");
    let mut play = Play::new(world, mass, numbers, |_| place + DVec3::Y * 400.0);
    let start = (play.seconds(), play.me().fed);
    for minute in 0..3 {
        // Half a minute ahead in a wide bow, then a climb, a glide, a sprint and a rest in the air.
        let turn = |part: usize| way(i + minute).as_vec3().rotate_y(part as f32 * 0.5);
        for (part, (seconds, up, ahead, burst)) in [(10.0, 0.0, 1.0, false); 3]
            .into_iter()
            .chain([(10.0, 0.5, 1.0, false), (10.0, -0.3, 1.0, false), (5.0, 0.0, 1.0, true), (5.0, 0.0, 0.0, false)])
            .enumerate()
        {
            play.go(seconds, Steer { aim: turn(part).with_y(up).normalize(), ahead, burst, ..Default::default() });
        }
    }
    (play.seconds() - start.0) / 60.0 / (start.1 - play.me().fed)
}

fn belly_minutes(world: &World) -> Vec<Value> {
    values(BellyMinutes, each(world, 3, |mass, i| belly(world, mass, i)))
}

/// Looks at a sheep of the meadow that isn't afraid, and toasts it if it should. Gives how many seconds of breath that took.
fn roast(world: &World, mass: f32, i: usize, form: FormName, toasted: bool) -> Option<(Play, f32)> {
    let mut numbers = with(world, vec![largest(world)]);
    numbers.diet.begins_fed = 0.0;
    // The sheep has to stand, so dragons don't frighten these. Only fire does.
    numbers.temperaments.iter_mut().for_each(|life| life.fears.flee_metres = 0.5);
    let mut watches = None;
    let mut play = Play::new(world, mass, numbers, |now| {
        let sheep = outermost(now, way(i), |sheep| sheep.form == form);
        watches = Some(sheep.id);
        // As far as an adult likes to breathe, and nearer for small ones, whose breath is shorter.
        let at = sheep.position + way(i) * (22.0 * f64::from(size_of(mass) / size_of(ADULT)));
        world.above(at.x, at.z, 0.5)
    });
    play.watches = watches;
    play.face();
    let from = play.seconds();
    while toasted && play.sheep(watches?)?.toasted < 1.0 {
        play.look();
        play.step(&[Command::Breathe(true)]);
        if play.seconds() - from > 30.0 {
            return None;
        }
    }
    let breathed = play.seconds() - from;
    play.step(&[Command::Breathe(false)]);
    Some((play, breathed))
}

/// How much a kilogram of such a sheep fills, once the fire on it is out.
fn meal(world: &World, mass: f32, i: usize, form: FormName, toasted: bool) -> Option<f32> {
    let (mut play, _) = roast(world, mass, i, form, toasted)?;
    for _ in 0..60 {
        play.look();
        play.step(&[]);
    }
    play.hunt(false, 60.0)?;
    let (sheep, before, after) = play.eat()?;
    // It may be another one that stood in the fire too. What doesn't fit into the belly would count for too little.
    (after < 1.0).then(|| (after - before) / kilograms(world, sheep.form))
}

fn toasting(world: &World) -> Vec<Value> {
    let seconds = each(world, 8, |mass, i| roast(world, mass, i, FormName::Female, true).map_or(f32::INFINITY, |(_, breathed)| breathed));
    // A toasted lamb fits into every belly.
    let more = each(world, 8, |mass, i| {
        let [done, raw] = [true, false].map(|toasted| meal(world, mass, i, FormName::Young, toasted));
        done.zip(raw).map_or(0.0, |(done, raw)| done / raw)
    });
    [values(ToastSeconds, seconds), values(ToastedFillsMore, more)].into_iter().flatten().collect()
}

/// Minutes until a herd of which one ewe is left is complete, in real time and with nobody near.
fn regrows(world: &World, herd: Herd) -> f32 {
    let mut sim = world.begin(with(world, vec![Herd { resident: Resident { males: 0, females: 1, young: 0, ..herd.resident }, ..herd }]));
    sim.tune(with(world, vec![herd]));
    let whole = herd.count() as usize;
    for second in 1..=2 * 3600 {
        (0..60).for_each(|_| sim.step(&[]));
        if sim.snapshot().animals.len() == whole {
            return second as f32 / 60.0;
        }
    }
    f32::INFINITY
}

/// How long herds need, and how many adults could always fly on what grows back on the meadow.
fn herds(world: &World) -> Vec<Value> {
    let meadow = largest(world);
    let whole = meadow.resident;
    let meat: f32 = [(FormName::Male, whole.males), (FormName::Female, whole.females), (FormName::Young, whole.young)]
        .iter()
        .map(|(kind, count)| *count as f32 * kilograms(world, *kind))
        .sum();
    // One ewe stays, or nothing would grow back.
    let meat = meat - kilograms(world, FormName::Female);
    // First come the herds, and then the adults that eat and fly.
    let herds = of_sheep(world);
    let count = herds.len();
    let mut tries = all_at_once(count + 3, |i| match i.checked_sub(count) {
        None => regrows(world, herds[i]),
        Some(i) => meal(world, ADULT, i, FormName::Female, false).map_or(0.0, |filled| meat * filled * belly(world, ADULT, i)),
    });
    let feeds = tries.split_off(count);
    let place = herds.iter().position(|herd| *herd == meadow).expect("sheep graze on the meadow");
    let adults: Vec<f32> = feeds.iter().map(|minutes| minutes / tries[place]).collect();
    vec![
        Value { measure: RegrowMinutes, age: None, tries },
        Value { measure: MeadowFeedsMinutes, age: Some(Adult), tries: feeds },
        Value { measure: MeadowFeedsAdults, age: Some(Adult), tries: adults },
    ]
}

/// Stands on the meadow and breathes until nothing is left, from one side to the other. Gives the square metres that burned.
fn burns(world: &World, mass: f32, i: usize, creeps: bool) -> f32 {
    let mut numbers = with(world, vec![]);
    if !creeps {
        numbers.fire_spread.creep_chance = 0.0;
    }
    let herd = largest(world);
    let at = herd.middle() + way(i) * 30.0;
    let mut play = Play::new(world, mass, numbers, |_| world.above(at.x, at.z, 0.5));
    let aim = |turn: f32| Steer { aim: way(i).as_vec3().rotate_y(turn).with_y(-0.3).normalize(), ..Default::default() };
    play.steer = aim(0.0);
    play.face();
    play.go(1.0, aim(-0.5));
    while !play.me().recharging {
        // Evenly from one side to the other, over nearly 60 degrees.
        play.steer = aim(0.5 - play.me().fuel);
        play.step(&[Command::Breathe(true)]);
    }
    play.step(&[Command::Breathe(false)]);
    // Until the last of it has crept on.
    play.go(20.0, aim(0.5));
    let burned = play.sim.burns().pages().flat_map(|(_, page)| &page.marks).filter(|mark| mark.burned()).count();
    burned as f32 * SQUARE * SQUARE
}

fn burning(world: &World) -> Vec<Value> {
    let all = each(world, 4, |mass, i| {
        // The drops fly in the same way with and without creeping, so the difference is what crept.
        let [whole, touched] = [true, false].map(|creeps| burns(world, mass, i, creeps));
        (whole, 1.0 - touched / whole)
    });
    let pick = |which: fn(&(f32, f32)) -> f32| all.iter().map(|(age, tries)| (*age, tries.iter().map(which).collect())).collect();
    [values(BurntSquareMetres, pick(|both| both.0)), values(CreptShare, pick(|both| both.1))].into_iter().flatten().collect()
}

/// High above the island: level flight, a sprint, and a dive at 60 degrees with the pull-out that follows.
fn flying(world: &World) -> Vec<Value> {
    let all = each(world, 3, |mass, i| {
        let place = world.land.island.place("plateau").expect("a place of the island");
        let mut play = Play::new(world, mass, with(world, vec![]), |_| place + DVec3::Y * 3000.0);
        let level = Steer { aim: way(i).as_vec3(), ahead: 1.0, ..Default::default() };
        // The mean over three seconds, since each wingbeat moves the body a little.
        let speed = |play: &mut Play, steer: Steer| {
            play.go(12.0, steer);
            let from = play.me().pose.position;
            play.go(3.0, steer);
            (play.me().pose.position - from).with_y(0.0).length() as f32 / 3.0
        };
        let (flies, sprints) = (speed(&mut play, level), speed(&mut play, Steer { burst: true, ..level }));
        play.go(5.0, level);
        let down = 60f32.to_radians();
        play.go(12.0, Steer { aim: level.aim * down.cos() + Vec3::NEG_Y * down.sin(), ..level });
        let (dives, from, high) = (play.me().velocity.length(), play.seconds(), play.me().pose.position.y);
        play.steer = level;
        // The same end of a dive as in the tests of `flight`: about 12 degrees down.
        while play.me().velocity.normalize().y < -0.2 && play.seconds() - from < 20.0 {
            play.step(&[]);
        }
        let out = play.seconds() - from;
        [flies, sprints, dives, if out < 20.0 { out } else { f32::INFINITY }, (high - play.me().pose.position.y) as f32]
    });
    let pick = |i: usize| all.iter().map(|(age, tries)| (*age, tries.iter().map(|all| all[i]).collect())).collect();
    let measures = [LevelSpeed, SprintSpeed, DiveSpeed, PullOutSeconds, PullOutMetres];
    measures.into_iter().enumerate().flat_map(|(i, measure)| values(measure, pick(i))).collect()
}

/// Runs on foot as fast as it can, over the pastures of all herds of sheep. A slope, a bush or a turn on the way makes it
/// slower, so the middle of all counts.
fn running(world: &World) -> Vec<Value> {
    let herds = &of_sheep(world);
    let all = each(world, 2 * herds.len(), |mass, i| {
        let herd = herds[i % herds.len()];
        let mut play = Play::new(world, mass, with(world, vec![]), |_| world.above(herd.middle().x, herd.middle().z, 0.5));
        play.steer.aim = way(i).as_vec3();
        play.face();
        play.go(5.0, Steer { walk: play.steer.aim, burst: true, ..play.steer });
        let from = play.me().pose.position;
        play.go(2.0, play.steer);
        (play.me().pose.position - from).with_y(0.0).length() as f32 / 2.0
    });
    values(RunSpeed, all)
}

/// Stands at the shore of the lake without any water, and holds the key until it is full.
fn drinking(world: &World) -> Vec<Value> {
    let all = each(world, 4, |mass, i| {
        let mut numbers = with(world, vec![]);
        numbers.diet.begins_watered = 0.0;
        let island = &world.land.island;
        let [x, z] = island.info.lake.middle.map(f64::from);
        let out = way(i);
        let dry = |far: &f64| island.water(x + out.x * far, z + out.z * far).is_none();
        let shore = (0..4000).map(|i| 0.25 * f64::from(i)).find(dry).expect("a shore of the lake");
        let at = DVec3::new(x, 0.0, z) + out * (shore + f64::from(size_of(mass)));
        let mut play = Play::new(world, mass, numbers, |_| world.above(at.x, at.z, 0.3));
        play.steer.aim = -out.as_vec3();
        play.face();
        let from = play.seconds();
        play.step(&[Command::Hunt(true)]);
        while play.me().water < 1.0 {
            if play.seconds() - from > 90.0 {
                return f32::INFINITY;
            }
            play.step(&[]);
        }
        play.seconds() - from
    });
    values(DrinkSeconds, all)
}

/// Two minds fight until one gives up. Gives the seconds, the bites and how many of them landed, and whether the first won.
/// Bites in a hold don't count, because nobody can dodge them, and neither do claws.
fn duel(world: &World, mass: f32, other: f32, i: usize) -> (f32, [f32; 2], bool) {
    let place = world.land.island.place("meadow").expect("a place of the island") + DVec3::Y * 120.0;
    let mut play = Play::new(world, mass, with(world, vec![]), |_| place);
    // Another moment makes another fight.
    play.go(0.1 * i as f32, play.steer);
    play.step(&[Command::Duel(Some(other)), Command::Auto(true)]);
    let from = play.seconds();
    let (mut bites, mut hits) = (0.0, 0.0);
    // For each of them, its last bite, whether that one counts, and how many blows the other one took.
    let (mut before, mut counts, mut blows) = ([Bite::Rest; 2], [false; 2], [0; 2]);
    loop {
        // Its own mind steers it now, and the other one is the only dragon without a player.
        play.watch();
        let all = [true, false].map(|own| play.now.dragons.iter().find(|dragon| dragon.player.is_some() == own));
        let [Some(me), Some(foe)] = all else { return (f32::INFINITY, [bites, 0.0], false) };
        for (i, [one, other]) in [[me, foe], [foe, me]].into_iter().enumerate() {
            if one.fight.bite == Bite::Lunges && before[i] != Bite::Lunges {
                counts[i] = one.fight.clinch.is_none();
                bites += f32::from(counts[i]);
            }
            before[i] = one.fight.bite;
            let blow = other.fight.blow.filter(|blow| blow.count != blows[i]);
            hits += f32::from(counts[i] && blow.is_some_and(|blow| blow.scratch.is_none()));
            blows[i] = blow.map_or(blows[i], |blow| blow.count);
        }
        let seconds = play.seconds() - from;
        // An opponent flees with so little life, and that ends the fight for both in the same way.
        let [lost, won] = [me, foe].map(|dragon| dragon.fight.beaten || dragon.fight.life < world.numbers.opponent_mind.flees_below);
        if lost || won || seconds > 150.0 {
            return (if lost || won { seconds } else { f32::INFINITY }, [bites, hits], won && !lost);
        }
    }
}

fn duels(world: &World) -> Vec<Value> {
    let equal = each(world, 16, |mass, i| duel(world, mass, mass, i));
    let seconds = equal.iter().map(|(age, all)| (*age, all.iter().map(|one| one.0).collect())).collect();
    // Of all bites of an age, since one fight has only a few.
    let land =
        |all: &[(f32, [f32; 2], bool)]| all.iter().map(|one| one.1[1]).sum::<f32>() / all.iter().map(|one| one.1[0]).sum::<f32>().max(1.0);
    let lands = equal.iter().map(|(age, all)| (*age, vec![land(all)])).collect();
    let small = all_at_once(16, |i| duel(world, HATCHLING, ADULT, i));
    let wins = small.iter().filter(|one| one.2).count() as f32 / small.len() as f32;
    let mut all = values(DuelSeconds, seconds);
    all.extend(values(BitesThatLand, lands));
    all.push(Value { measure: HatchlingWins, age: Some(Hatchling), tries: vec![wins] });
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// More tries panic than there are processors. Each has to make room again, or the last one would wait forever.
    #[test]
    fn a_try_that_panics_makes_room_for_the_next() {
        let most = std::thread::available_parallelism().map_or(1, usize::from);
        for _ in 0..=most {
            assert!(std::panic::catch_unwind(|| in_turn(|| panic!("this one is meant to"))).is_err());
        }
        assert_eq!(*RUNNING.0.lock().unwrap(), 0);
        assert_eq!(in_turn(|| 5), 5);
    }
}
