//! Checks where balls of fire fly on the real island, and what they do there.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{PlayerId, TICK};
use flight::Mind;
use flight::anatomy::{ADULT, HATCHLING};
use protocol::fireball::Struck;
use protocol::{Blast, Command, Order, Snapshot, Steer};
use sim::{Flocks, Land, Numbers, Reflexes, Save, Simulation, Start};
use world::burns::Burns;
use world::island::Island;
use world::trunks::Trunks;

const ME: PlayerId = PlayerId(1);
const OTHER: PlayerId = PlayerId(2);

fn assets() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
}

fn land() -> Land {
    static LAND: OnceLock<Land> = OnceLock::new();
    let land = LAND.get_or_init(|| {
        let island = Arc::new(Island::load(&assets().join("island")).expect("make it with `tools island`"));
        let nature = world::read_text(assets().join("data/nature.ron")).unwrap();
        Land { trunks: Arc::new(Trunks::new(&island, &nature)), island }
    });
    land.clone()
}

fn numbers() -> Numbers {
    Numbers::read(&assets().join("data")).unwrap()
}

fn say(sim: &mut Simulation, player: PlayerId, commands: &[Command]) {
    let orders: Vec<_> = commands.iter().map(|command| Order { player, command: command.clone() }).collect();
    sim.step(&orders);
}

/// A player with a dragon of so many kilograms.
fn simulation(mass: f32, at: DVec3, flocks: bool) -> Simulation {
    let numbers = numbers();
    let start = Start { mass, place: "meadow".into() };
    let flocks = if flocks { numbers.flocks.clone() } else { Flocks { flocks: Vec::new(), ..numbers.flocks.clone() } };
    let mind = Reflexes(Arc::new(Mind::load(assets().join("data/flight.mind")).unwrap()));
    let mut sim = Simulation::new(land(), mind, Numbers { start, flocks, ..numbers });
    say(&mut sim, ME, &[Command::Join, Command::Move(at)]);
    sim
}

fn above(name: &str, high: f64) -> DVec3 {
    let island = land().island;
    let place = island.place(name).unwrap();
    place.with_y(island.floor(place + DVec3::Y * 3.0) + high)
}

/// Looks somewhere, throws one ball there, and waits until it bursts. Gives the snapshots of that time.
fn throw(sim: &mut Simulation, at: DVec3) -> (Blast, Vec<Snapshot>) {
    let me = sim.snapshot().of(ME).unwrap().pose.position;
    say(sim, ME, &[Command::Steer(Steer { aim: (at - me).as_vec3().normalize(), ..Default::default() })]);
    say(sim, ME, &[Command::Fireball(at)]);
    let mut all = vec![sim.snapshot()];
    for _ in 0..60 * 6 {
        sim.step(&[]);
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
    let place = island.place("meadow").unwrap();
    for (mass, high) in [(ADULT, 0.0), (ADULT, 60.0), (HATCHLING, 0.0), (HATCHLING, 30.0)] {
        for far in [35.0, 70.0, 130.0] {
            let mut sim = simulation(mass, above("meadow", high + 2.0), false);
            // Whatever is not behind something, or behind the dragon.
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
    let rules = numbers().rules.fireball;
    let mut sim = simulation(ADULT, above("meadow", 2.0), false);
    let far = above("meadow", 60.0) + DVec3::X * 300.0;
    let mut thrown = Vec::new();
    let mut last = 0;
    for tick in 0..60 * 14 {
        say(&mut sim, ME, &[Command::Fireball(far)]);
        let now = sim.snapshot();
        let newest = now.balls.iter().map(|ball| ball.id.0).max().unwrap_or(0);
        if newest > last {
            last = newest;
            thrown.push((tick, now.of(ME).unwrap().fuel));
        }
    }
    println!("{thrown:?}");
    assert!((thrown[0].1 - (1.0 - rules.costs)).abs() < 0.02, "it has {} left", thrown[0].1);
    for two in thrown.windows(2) {
        assert!((two[1].0 - two[0].0) as f32 >= rules.again * 60.0 - 1.0, "{two:?}");
    }
    // More of them than the fire is enough for need some that came back, and take longer.
    let quick = (rules.again * 60.0) as i32 + 6;
    let first = thrown.windows(2).take_while(|two| two[1].0 - two[0].0 <= quick).count() + 1;
    assert!((3..=8).contains(&first) && first < thrown.len(), "{first} at once");
    // A press while there is too little does nothing, also later.
    while sim.snapshot().of(ME).unwrap().fuel > rules.costs {
        say(&mut sim, ME, &[Command::Fireball(far), Command::Breathe(true)]);
    }
    say(&mut sim, ME, &[Command::Breathe(false)]);
    (0..60 * 4).for_each(|_| sim.step(&[]));
    assert!(sim.snapshot().balls.is_empty());
    say(&mut sim, ME, &[Command::Breathe(false)]);
    let before = sim.snapshot().of(ME).unwrap().fight.loads;
    assert_eq!(before, 1.0);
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
    for tick in 0..60 * 5 {
        let now = sim.snapshot();
        let [me, other] = [ME, OTHER].map(|player| now.of(player).unwrap().clone());
        let to = other.pose.position + off.as_dvec3();
        let left = (to - me.pose.position).length() as f32 / 75.0;
        let at = to + (other.velocity * left).as_dvec3();
        let throws = tick < 5 || me.fight.hurls != Vec3::ZERO;
        say(sim, ME, &if throws { vec![Command::Fireball(at)] } else { Vec::new() });
        all.push(sim.snapshot());
    }
    all
}

#[test]
fn it_hurts_whom_it_hits_and_that_one_burns() {
    let rules = numbers().rules;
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
    assert!((harm - rules.fireball.damage * rules.soft(blow.part) / 100.0).abs() < 0.01 && other(hit).fight.burns);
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
    assert!(own.fight.life == 1.0 && !own.fight.burns);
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
    say(&mut sim, ME, &[Command::Move(middle + DVec3::Y * 45.0 - (ahead * 60.0).as_dvec3())]);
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
    say(&mut sim, ME, &[Command::Move(spot.with_y(level + 40.0) - (ahead * 60.0).as_dvec3())]);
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
    assert!(blast.on == Struck::Air && (flew - numbers().rules.fireball.lasts).abs() < 0.1, "{flew} s");
}

/// A sheep beside it is done, and flies away from there.
#[test]
fn it_toasts_and_throws_sheep() {
    let mut sim = simulation(ADULT, above("meadow", 2.0), true);
    let sheep = sim.snapshot().sheep[0].clone();
    let from = sheep.position + DVec3::new(30.0, 25.0, 0.0);
    say(&mut sim, ME, &[Command::Move(from)]);
    let id = sheep.id;
    let at = |sim: &mut Simulation| sim.snapshot().sheep.iter().find(|sheep| sheep.id == id).cloned();
    say(&mut sim, ME, &[Command::Fireball(sheep.middle())]);
    let mut high = 0.0f64;
    for _ in 0..60 * 3 {
        let Some(now) = at(&mut sim) else { break };
        let holds = sim.snapshot().of(ME).unwrap().fight.hurls != Vec3::ZERO;
        say(&mut sim, ME, &if holds { vec![Command::Fireball(now.middle())] } else { Vec::new() });
        high = high.max(now.position.y - f64::from(land().island.height(now.position.x, now.position.z)));
    }
    let end = at(&mut sim).expect("it still lies there");
    println!("{:.2} toasted, {high:.1} m high", end.toasted);
    assert!(end.toasted > 0.6 && end.loose.is_some_and(|loose| !loose.alive) && high > 0.8);
}

/// A save in the middle of a throw, and one with a ball in the air, go on in the same way.
#[test]
fn a_save_keeps_balls_in_the_air() {
    for wait in [10, 40] {
        let mut sim = simulation(ADULT, above("meadow", 80.0), true);
        say(&mut sim, ME, &[Command::Fireball(above("meadow", 0.0) + DVec3::NEG_Z * 90.0)]);
        (0..wait).for_each(|_| sim.step(&[]));
        assert_eq!(sim.snapshot().balls.len(), usize::from(wait == 40));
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
        for _ in 0..110 {
            say(&mut sim, ME, &[Command::Fireball(at)]);
        }
        let now = sim.snapshot();
        assert!(now.of(ME).unwrap().pose.position.is_finite());
        assert!(now.balls.iter().all(|ball| ball.at.is_finite() && ball.velocity.length() < 200.0));
    }
}
