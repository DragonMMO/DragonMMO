//! Checks where balls of fire fly on the real island, and what they do there.

mod pastures;

use std::path::Path;
use std::sync::{Arc, OnceLock};

use defs::{Definitions, NewDragon};
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{PlayerId, TICK};
use flight::Mind;
use flight::anatomy::{ADULT, HATCHLING};
use protocol::combat::Part;
use protocol::fireball::Struck;
use protocol::{Blast, Command, Order, Snapshot, Steer};
use sim::pasture::Homes;
use sim::{Land, Reflexes, Save, Simulation};
use world::burns::Burns;
use world::island::Island;
use world::trunks::Trunks;

use crate::pastures::{HERDS, herds};

const ME: PlayerId = PlayerId(1);
const OTHER: PlayerId = PlayerId(2);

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

fn numbers() -> Definitions {
    Definitions::read(&assets().join("data")).unwrap()
}

fn say(sim: &mut Simulation, player: PlayerId, commands: &[Command]) {
    let orders: Vec<_> = commands.iter().map(|command| Order { player, command: command.clone() }).collect();
    sim.step(&orders);
}

/// A player with a dragon of so many kilograms.
fn simulation(mass: f32, at: DVec3, sheep: bool) -> Simulation {
    let numbers = numbers();
    let new_dragon = NewDragon { new_mass: mass, appears_at: "meadow".into() };
    let homes = Homes { herds: herds(&numbers, if sheep { &HERDS } else { &[] }), ..Default::default() };
    let mind = Reflexes(Arc::new(Mind::load(assets().join("data/flight.mind")).unwrap()));
    let mut sim = Simulation::with_homes(land(), mind, Definitions { new_dragon, ..numbers }, homes);
    say(&mut sim, ME, &[Command::Join, Command::Move(at)]);
    sim
}

fn above(name: &str, high: f64) -> DVec3 {
    let island = land().island;
    let place = island.place(name).unwrap();
    place.with_y(island.floor(place + DVec3::Y * 3.0) + high)
}

/// Whether its ball is as large as that share of a full one.
fn holds(now: &Snapshot, share: f32) -> bool {
    now.of(ME).is_some_and(|me| me.fight.hurls.length() >= share - 1e-3)
}

/// Looks somewhere, throws a full ball there, and waits until it bursts. Gives the snapshots of that time.
fn throw(sim: &mut Simulation, at: DVec3) -> (Blast, Vec<Snapshot>) {
    throw_some(sim, at, 1.0)
}

/// Lets a ball grow in front of it. In the air it flies on for that time.
fn charge(sim: &mut Simulation, share: f32) {
    while !holds(&sim.snapshot(), share) {
        let me = sim.snapshot().of(ME).unwrap().pose.clone();
        say(sim, ME, &[Command::Fireball(Some(me.position + (me.ahead() * 200.0).as_dvec3()))]);
    }
}

fn throw_some(sim: &mut Simulation, at: DVec3, share: f32) -> (Blast, Vec<Snapshot>) {
    let me = sim.snapshot().of(ME).unwrap().pose.position;
    say(sim, ME, &[Command::Steer(Steer { aim: (at - me).as_vec3().normalize(), ..Default::default() })]);
    say(sim, ME, &[Command::Fireball(Some(at))]);
    let mut all = vec![sim.snapshot()];
    for _ in 0..60 * 8 {
        let full = holds(all.last().unwrap(), share);
        say(sim, ME, if full { &[Command::Fireball(None)] } else { &[] });
        all.push(protocol::through_bytes(&sim.snapshot()).unwrap());
        if let Some(blast) = all.last().unwrap().blasts.first() {
            return (blast.clone(), all);
        }
    }
    panic!("no ball bursts");
}

/// It bursts where the player looks, from the ground and from the air, near and far, however large the dragon is.
#[test]
fn it_flies_to_where_the_player_looks() {
    let island = land().island;
    for (mass, high) in [(ADULT, 0.0), (ADULT, 60.0), (HATCHLING, 0.0), (HATCHLING, 30.0)] {
        for far in [35.0, 70.0, 130.0] {
            let mut sim = simulation(mass, above("meadow", high + 2.0), false);
            charge(&mut sim, 1.0);
            // Whatever is not behind something, or behind the dragon.
            let place = sim.snapshot().of(ME).unwrap().pose.position;
            let start = sim.snapshot().of(ME).unwrap().pose.clone();
            let ways = (0..32).map(|i| (f64::from(i) * 0.2).sin_cos()).map(|(x, z)| DVec3::new(x, 0.0, z));
            let ways =
                ways.filter(|way| start.ahead().dot(way.as_vec3()) > if high == 0.0 { 0.0 } else { 0.8 }).map(|way| way * far + place);
            let me = start.position + DVec3::Y;
            let level = |at: DVec3| at.with_y(f64::from(island.height(at.x, at.z)));
            let free = |at: &DVec3| {
                let clear = |i: i32| {
                    let p = me.lerp(*at, f64::from(i) / 60.0);
                    p.y > f64::from(island.height(p.x, p.z)) + 0.3 && land().trunks.over(p).is_empty() && land().trunks.near(p).is_none()
                };
                (0..50).all(clear) && island.water(at.x, at.z).is_none()
            };
            let to = ways.map(level).find(free).expect("somewhere is nothing in the way");
            let (blast, all) = throw(&mut sim, to);
            let off = (blast.at - to).length();
            let flew = all.iter().filter(|now| !now.balls.is_empty()).count() as f64 * TICK;
            println!("{mass} kg, {high} m up, {far} m away: off by {off:.1} m after {flew:.2} s, {:?}", blast.on);
            assert!(off < if high == 0.0 { 6.0 } else { 3.5 }, "it bursts at {} and not {to}", blast.at);
            assert_eq!(blast.on, Struck::Land);
            // It begins between the jaws, and there is one ball and one blast.
            let first = all.iter().find_map(|now| Some((now.balls.first()?.at, now.of(ME)?.pose.position))).unwrap();
            assert!(first.0.distance(first.1) < 12.0);
            sim.step(&[]);
            assert!(sim.snapshot().balls.is_empty() && sim.snapshot().blasts.is_empty());
        }
    }
}

/// It takes some of the fire, and the next one needs time. Without enough fire nothing happens.
#[test]
fn it_costs_fire_and_time() {
    let rules = numbers().fireball;
    let mut sim = simulation(ADULT, above("meadow", 2.0), false);
    let far = above("meadow", 60.0) + DVec3::X * 300.0;
    let mut thrown = Vec::new();
    let mut last = 0;
    for tick in 0..60 * 30 {
        let full = holds(&sim.snapshot(), 1.0);
        say(&mut sim, ME, &[Command::Fireball((!full).then_some(far))]);
        let now = sim.snapshot();
        let newest = now.balls.iter().map(|ball| ball.id.0).max().unwrap_or(0);
        if newest > last {
            last = newest;
            thrown.push((tick, now.of(ME).unwrap().fuel));
        }
    }
    println!("{thrown:?}");
    assert!((thrown[0].1 - (1.0 - rules.ball_costs)).abs() < 0.02, "it has {} left", thrown[0].1);
    // One has to wait and to charge it again.
    assert!(thrown.len() >= 4);
    for two in thrown.windows(2) {
        let between = (two[1].0 - two[0].0) as f32 / 60.0;
        assert!(
            (rules.ball_again_seconds + rules.ball_fills_seconds..rules.ball_again_seconds + rules.ball_fills_seconds + 0.5)
                .contains(&between),
            "{two:?}"
        );
    }
    // With too little fire nothing happens.
    say(&mut sim, ME, &[Command::Fireball(None), Command::Breathe(true)]);
    while sim.snapshot().of(ME).unwrap().fuel > 0.5 * rules.ball_costs * rules.ball_least {
        sim.step(&[]);
    }
    say(&mut sim, ME, &[Command::Breathe(false), Command::Fireball(Some(far))]);
    for _ in 0..30 {
        sim.step(&[]);
        assert!(!holds(&sim.snapshot(), 0.01) && sim.snapshot().of(ME).unwrap().fight.loads < 1.0);
    }
}

/// Whoever holds it for too long has no fire left for more, and it flies by itself.
#[test]
fn a_full_one_burns_fire_until_that_is_gone() {
    let rules = numbers().fireball;
    let mut sim = simulation(ADULT, above("meadow", 2.0), false);
    say(&mut sim, ME, &[Command::Fireball(Some(above("meadow", 60.0) + DVec3::X * 300.0))]);
    let full = (1.0 - rules.ball_costs) / rules.ball_feeds;
    let ticks = (0..).find(|_| {
        sim.step(&[]);
        !sim.snapshot().balls.is_empty()
    });
    let held = ticks.unwrap() as f32 / 60.0;
    println!("it flies after {held:.1} s");
    assert!((held - rules.ball_fills_seconds - full).abs() < 1.0 && sim.snapshot().of(ME).unwrap().fuel < 0.02);
}

/// The more oil is in it, the larger it is and the more it hurts. Before there is enough, it goes out, and one can begin
/// anew at once.
#[test]
fn more_oil_makes_a_larger_burst() {
    let rules = numbers().fireball;
    let place = above("meadow", 0.0) + DVec3::NEG_Z * 40.0;
    let to = place.with_y(f64::from(land().island.height(place.x, place.z)));
    let size = |share: f32| {
        let mut sim = simulation(ADULT, above("meadow", 2.0), false);
        throw_some(&mut sim, to, share).0.size
    };
    for share in [0.5, 1.0] {
        assert!((size(share) - f32::cbrt(share)).abs() < 0.01, "{share}: {}", size(share));
    }
    let small = throw(&mut simulation(HATCHLING, above("meadow", 2.0), false), to).0.size;
    assert!((small.powi(3) - HATCHLING / ADULT).abs() < 0.01, "{small}");

    let mut sim = simulation(ADULT, above("meadow", 2.0), false);
    say(&mut sim, ME, &[Command::Fireball(Some(to))]);
    while !holds(&sim.snapshot(), 0.5 * rules.ball_least) {
        sim.step(&[]);
    }
    say(&mut sim, ME, &[Command::Fireball(None)]);
    for _ in 0..90 {
        sim.step(&[]);
        assert!(sim.snapshot().balls.is_empty());
    }
    let me = sim.snapshot().of(ME).unwrap().fight.clone();
    assert!(me.hurls == Vec3::ZERO && me.loads == 1.0);
}

/// Whoever is beaten while it grows throws nothing.
#[test]
fn whoever_is_beaten_drops_it() {
    let mut sim = pair(ADULT, ADULT, 40.0, 0.0);
    let far = above("meadow", 60.0) + DVec3::NEG_Z * 900.0;
    // The other one throws until this one has had enough, and that one holds a ball all the time.
    let mut beaten = false;
    for _ in 0..60 * 60 {
        let now = sim.snapshot();
        let [me, other] = [ME, OTHER].map(|player| now.of(player).unwrap().clone());
        if other.fight.beaten {
            beaten = true;
            assert!(now.balls.iter().all(|ball| ball.by != other.id));
            if other.fight.hurls == Vec3::ZERO {
                break;
            }
        }
        let left = (other.pose.position - me.pose.position).length() as f32 / 58.0;
        let at = other.pose.position + (other.velocity * left).as_dvec3();
        say(&mut sim, OTHER, &[Command::Fireball(Some(far))]);
        say(&mut sim, ME, &[Command::Fireball((!holds(&now, 1.0)).then_some(at))]);
    }
    assert!(beaten, "nobody is beaten");
}

/// Two dragons in the air, one of them ahead of the other.
fn pair(own: f32, other: f32, ahead: f64, aside: f64) -> Simulation {
    let from = above("meadow", 150.0);
    let mut sim = simulation(own, from, false);
    say(&mut sim, OTHER, &[Command::Join, Command::SetMass(other)]);
    let aim = Steer { aim: Vec3::NEG_Z, ahead: 1.0, ..Default::default() };
    for (player, at) in [(ME, from), (OTHER, from + DVec3::new(aside, 0.0, -ahead))] {
        let mass = if player == ME { own } else { other };
        say(&mut sim, player, &[Command::SetMass(mass), Command::Move(at), Command::Steer(aim)]);
    }
    (0..60 * 5).for_each(|_| sim.step(&[]));
    sim
}

/// Throws at where the other one will be.
fn shoot(sim: &mut Simulation, off: Vec3) -> Vec<Snapshot> {
    let mut all = Vec::new();
    for tick in 0..60 * 7 {
        let now = sim.snapshot();
        let [me, other] = [ME, OTHER].map(|player| now.of(player).unwrap().clone());
        let to = other.pose.position + off.as_dvec3();
        // It keeps the speed of its dragon, so the other one only gets away by what it is faster.
        let left = (to - me.pose.position).length() as f32 / 58.0;
        let at = to + (other.velocity * left).as_dvec3();
        // Until it is full, and then no more.
        let charges = tick < 60 * 2 && !holds(&now, 1.0) && all.iter().all(|now: &Snapshot| now.balls.is_empty());
        say(sim, ME, &[Command::Fireball(charges.then_some(at))]);
        all.push(sim.snapshot());
    }
    all
}

#[test]
fn it_hurts_whom_it_hits_and_that_one_burns() {
    let numbers = numbers();
    let healing = numbers.healing;
    let soft = |part: Part| match part {
        Part::Head => healing.head_soft,
        Part::Body => healing.body_soft,
        Part::Wing => healing.wing_soft,
        Part::Tail => healing.tail_soft,
    };
    let mut sim = pair(ADULT, ADULT, 60.0, 0.0);
    let path = |sim: &mut Simulation| sim.snapshot().of(OTHER).unwrap().velocity;
    let before = path(&mut sim);
    let all = shoot(&mut sim, Vec3::ZERO);
    let blast = all.iter().flat_map(|now| &now.blasts).next().expect("it bursts").clone();
    let id = all[0].of(OTHER).unwrap().id;
    assert_eq!(blast.on, Struck::Dragon(id));
    let hit = all.iter().position(|now| !now.blasts.is_empty()).unwrap();
    let other = |i: usize| all[i].of(OTHER).unwrap();
    let harm = other(hit - 1).fight.life - other(hit).fight.life;
    println!("it takes {harm:.3} at once, and {:.3} in the end", 1.0 - other(all.len() - 1).fight.life);
    let blow = other(hit).fight.blow.unwrap();
    assert!((harm - numbers.fireball.ball_damage * soft(blow.part) / 100.0).abs() < 0.01 && !other(hit).effects.is_empty());
    // The flames go on for a while.
    assert!(1.0 - other(all.len() - 1).fight.life > harm + 0.07);
    // It still flies as before, and whoever threw it has nothing.
    assert!(path(&mut sim).angle_between(before) < 0.1);
    let me = all.last().unwrap().of(ME).unwrap();
    assert!(me.fight.life == 1.0 && me.fight.blow.is_none() && me.fight.foe == Some(id) || me.fight.foe.is_none());
}

/// A near miss flies on. Beside the ground, the flames still reach whoever stands there, and less of them farther away.
#[test]
fn flames_reach_whoever_is_near() {
    let mut last = f32::MAX;
    for (aside, hurts) in [(4.0, true), (7.0, true), (14.0, false)] {
        let mut sim = simulation(ADULT, above("meadow", 2.0), false);
        let ahead = sim.snapshot().of(ME).unwrap().pose.ahead().with_y(0.0).normalize();
        let foot = above("meadow", 2.0) + (ahead * 45.0).as_dvec3();
        say(&mut sim, OTHER, &[Command::Join, Command::SetMass(ADULT)]);
        say(&mut sim, OTHER, &[Command::Move(foot.with_y(f64::from(land().island.height(foot.x, foot.z)) + 2.0))]);
        (0..60).for_each(|_| sim.step(&[]));
        let there = sim.snapshot().of(OTHER).unwrap().pose.position + (ahead.cross(Vec3::Y) * aside as f32).as_dvec3();
        let ground = there.with_y(f64::from(land().island.height(there.x, there.z)));
        let (blast, all) = throw(&mut sim, ground);
        let end = all.last().unwrap();
        let life = end.of(OTHER).unwrap().fight.life;
        let off = blast.at - end.of(OTHER).unwrap().pose.position;
        println!("{aside} m beside it: {:?} at {off:.1}, {life:.3} is left", blast.on);
        assert_eq!(life < 1.0, hurts, "{aside} m away");
        assert!(1.0 - life < last || !hurts, "farther away it hurts less");
        last = 1.0 - life;
        assert_eq!(end.of(ME).unwrap().fight.life, 1.0);
    }
}

/// Nobody hurts themselves, not even with the ground right in front of them.
#[test]
fn whoever_throws_it_is_not_hurt() {
    let mut sim = simulation(ADULT, above("meadow", 2.0), false);
    let me = sim.snapshot().of(ME).unwrap().pose.position;
    let ahead = sim.snapshot().of(ME).unwrap().pose.ahead();
    let (blast, all) = throw(&mut sim, me + (ahead * 6.0 - Vec3::Y * 6.0).as_dvec3());
    assert!(blast.at.distance(me) < 16.0, "{:.0} m away", blast.at.distance(me));
    let own = all.last().unwrap().of(ME).unwrap();
    assert!(own.fight.life == 1.0 && own.effects.is_empty());
}

/// It lights the grass where it bursts, and a client knows the same.
#[test]
fn it_lights_the_grass() {
    let mut sim = simulation(ADULT, above("meadow", 2.0), false);
    let place = above("meadow", 0.0) + DVec3::NEG_Z * 40.0;
    let to = place.with_y(f64::from(land().island.height(place.x, place.z)));
    let (blast, all) = throw(&mut sim, to);
    let mut client = Burns::default();
    all.iter().for_each(|now| client.follow(&now.lit, now.tick));
    let tick = all.last().unwrap().tick;
    assert!(client.burning(blast.at, 1.0, tick + 6), "nothing burns below it");
    assert!(!client.burning(blast.at + DVec3::X * 9.0, 1.0, tick + 6), "it burns far away at once");
    for _ in 0..60 {
        sim.step(&[]);
        let now = sim.snapshot();
        client.follow(&now.lit, now.tick);
    }
    assert_eq!(&client, sim.burns());
}

/// Trees and water stop it, however fast it is.
#[test]
fn it_bursts_on_trees_and_on_water() {
    let land = land();
    let near = land.island.place("beach").unwrap() + DVec3::new(60.0, 0.0, -60.0);
    let mut crowns: Vec<_> = land.trunks.crowns(near);
    for i in 0..400 {
        let turn = f64::from(i) * 2.4;
        crowns.extend(land.trunks.crowns(near + DVec3::new(turn.cos(), 0.0, turn.sin()) * f64::from(i) * 0.8));
    }
    let crown = crowns.into_iter().find(|crown| (14.0..24.0).contains(&crown.height)).expect("a tree of the usual size");
    let middle = crown.foot.as_dvec3() + DVec3::Y * f64::from(crown.height) * 0.6;
    // From above, and from where it flies towards the tree.
    let mut sim = simulation(ADULT, middle + DVec3::Y * 60.0, false);
    let ahead = sim.snapshot().of(ME).unwrap().pose.ahead();
    say(&mut sim, ME, &[Command::Move(middle + DVec3::Y * 60.0 - (ahead * 95.0).as_dvec3())]);
    let (blast, _) = throw(&mut sim, middle);
    assert_eq!(blast.on, Struck::Tree);
    assert!(blast.at.distance(middle) < 14.0, "{:.1} m away", blast.at.distance(middle));
    (0..30).for_each(|_| sim.step(&[]));
    let burns = sim.burns();
    assert!(land.trunks.crowns(blast.at).iter().any(|crown| burns.tree(crown.tree).is_some()), "no tree burns");

    let lake = land.island.place("lake").unwrap();
    let ways = (0..64).map(|i| (f64::from(i) * 0.39, f64::from(i % 8 + 1) * 15.0));
    let spot = ways
        .map(|(turn, far)| lake + DVec3::new(turn.sin(), 0.0, turn.cos()) * far)
        .find(|p| land.island.water(p.x, p.z).is_some_and(|level| level > land.island.height(p.x, p.z) + 2.0))
        .expect("the lake has water");
    let level = f64::from(land.island.water(spot.x, spot.z).unwrap());
    let mut sim = simulation(ADULT, spot.with_y(level + 60.0), false);
    let ahead = sim.snapshot().of(ME).unwrap().pose.ahead();
    say(&mut sim, ME, &[Command::Move(spot.with_y(level + 60.0) - (ahead * 95.0).as_dvec3())]);
    let (blast, _) = throw(&mut sim, spot.with_y(level));
    println!("{blast:?}, water at {level}");
    assert!(blast.on == Struck::Water && (blast.at.y - level).abs() < 0.1);
}

/// Up in the air it burns out by itself.
#[test]
fn it_bursts_in_the_air_after_a_while() {
    let mut sim = simulation(ADULT, above("meadow", 200.0), false);
    let me = sim.snapshot().of(ME).unwrap().pose.position;
    let (blast, all) = throw(&mut sim, me + DVec3::new(0.0, 800.0, -1500.0));
    let flew = all.iter().filter(|now| !now.balls.is_empty()).count() as f32 / 60.0;
    assert!(blast.on == Struck::Air && (flew - numbers().fireball.ball_lasts_seconds).abs() < 0.1, "{flew} s");
}

/// A sheep beside it is done, and flies away from there.
#[test]
fn it_toasts_and_throws_sheep() {
    let mut sim = simulation(ADULT, above("meadow", 2.0), true);
    let creatures = numbers().creatures;
    let sheep = sim.snapshot().animals[0].clone();
    // It stays there in the air until its ball is full.
    let ahead = sim.snapshot().of(ME).unwrap().pose.ahead().with_y(0.0).normalize();
    let from = sheep.position + DVec3::Y * 25.0 - (ahead * 45.0).as_dvec3();
    say(&mut sim, ME, &[Command::Move(from), Command::Steer(Steer { aim: ahead, ahead: -1.0, ..Default::default() })]);
    let id = sheep.id;
    let at = |sim: &mut Simulation| sim.snapshot().animals.iter().find(|sheep| sheep.id == id).cloned();
    say(&mut sim, ME, &[Command::Fireball(Some(sheep.middle(&creatures)))]);
    let mut high = 0.0f64;
    let mut thrown = false;
    for _ in 0..60 * 5 {
        let Some(now) = at(&mut sim) else { break };
        thrown |= holds(&sim.snapshot(), 1.0);
        say(&mut sim, ME, &[Command::Fireball((!thrown).then_some(now.middle(&creatures)))]);
        high = high.max(now.position.y - f64::from(land().island.height(now.position.x, now.position.z)));
    }
    let end = at(&mut sim).expect("it still lies there");
    println!("{:.2} toasted, {high:.1} m high", end.toasted);
    assert!(end.toasted > 0.6 && end.loose.is_some_and(|loose| !loose.alive) && high > 0.8);
}

/// A save in the middle of a throw, and one with a ball in the air, go on in the same way.
#[test]
fn a_save_keeps_balls_in_the_air() {
    for flies in [false, true] {
        let mut sim = simulation(ADULT, above("meadow", 80.0), true);
        say(&mut sim, ME, &[Command::Fireball(Some(above("meadow", 0.0) + DVec3::NEG_Z * 90.0))]);
        (0..50).for_each(|_| sim.step(&[]));
        if flies {
            say(&mut sim, ME, &[Command::Fireball(None)]);
            (0..25).for_each(|_| sim.step(&[]));
        }
        assert_eq!((sim.snapshot().balls.len(), holds(&sim.snapshot(), 0.4)), (usize::from(flies), !flies));
        let save = Save::from_bytes(&sim.save().to_bytes()).unwrap();
        let mut other = simulation(HATCHLING, above("beach", 5.0), true);
        other.load(&save);
        assert_eq!(sim.snapshot(), other.snapshot());
        for _ in 0..200 {
            sim.step(&[]);
            other.step(&[]);
        }
        assert_eq!(sim.snapshot(), other.snapshot());
        assert_eq!(sim.save(), other.save());
    }
}

/// Nonsense from a client does no harm.
#[test]
fn nonsense_is_ignored() {
    let mut sim = simulation(ADULT, above("meadow", 80.0), false);
    for at in [DVec3::NAN, DVec3::INFINITY, DVec3::splat(1e300), DVec3::ZERO] {
        for tick in 0..60 * 9 {
            say(&mut sim, ME, &[Command::Fireball((tick < 110).then_some(at))]);
            let now = sim.snapshot();
            assert!(now.of(ME).unwrap().pose.position.is_finite());
            assert!(now.balls.iter().all(|ball| ball.at.is_finite() && ball.velocity.length() < 200.0));
        }
    }
}
