//! Dragons that fight on the real island: minds against each other, and against players who only look and
//! press keys.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use defs::{Definitions, NewDragon};
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{PlayerId, TICK};
use flight::anatomy::{ADULT, HATCHLING, size_of};
use flight::{Anatomy, Mind};
use protocol::combat::{Bite, Part};
use protocol::{Command, Dragon, Mode, Order, Snapshot, Steer};
use sim::{Land, Reflexes, Save, Simulation};
use world::island::Island;
use world::trunks::Trunks;

const ME: PlayerId = PlayerId(1);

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

/// A player with a dragon of so many kilograms, high above the meadow.
fn alone(mass: f32, high: f64) -> Simulation {
    let mind = Mind::load(assets().join("data/flight.mind")).unwrap();
    let numbers = Definitions::read(&assets().join("data")).unwrap();
    let new_dragon = NewDragon { new_mass: mass, appears_at: "meadow".into() };
    let mut sim = Simulation::new(land(), Reflexes(Arc::new(mind)), Definitions { new_dragon, regions: Vec::new(), ..numbers });
    let at = land().island.place("meadow").unwrap() + DVec3::Y * high;
    order(&mut sim, &[Command::Join, Command::Move(at)]);
    sim
}

fn order(sim: &mut Simulation, commands: &[Command]) {
    let orders: Vec<_> = commands.iter().map(|command| Order { player: ME, command: command.clone() }).collect();
    sim.step(&orders);
}

fn both(now: &Snapshot) -> Option<[&Dragon; 2]> {
    Some([now.of(ME)?, now.dragons.iter().find(|dragon| dragon.player.is_none())?])
}

fn apart(now: &Snapshot) -> f32 {
    both(now).map_or(f32::MAX, |[a, b]| (a.pose.position - b.pose.position).as_vec3().length())
}

/// How deep the trunks of two dragons are inside each other, in metres.
fn inside([a, b]: [&Dragon; 2]) -> f32 {
    let trunk = |dragon: &Dragon| {
        let anatomy = Anatomy::new(dragon.mass);
        let places = dragon.pose.places(&anatomy);
        let tubes = anatomy.tubes.iter().take(3).map(|tube| {
            let along = tube.along * (0.5 * tube.length);
            ([tube.middle - along, tube.middle + along].map(|end| places.point(tube.body, end)), tube.radius)
        });
        tubes.collect::<Vec<_>>()
    };
    let off = (b.pose.position - a.pose.position).as_vec3a();
    let (a, b) = (trunk(a), trunk(b));
    let deep = a.iter().flat_map(|p| {
        b.iter().map(move |q| {
            let (on, there) = flight::strike::closest(p.0, q.0.map(|end| end + off));
            p.1 + q.1 - on.distance(there)
        })
    });
    deep.fold(0.0, f32::max)
}

/// Two equal minds find each other again and again, and one of them wins in the end.
#[test]
fn equal_minds_meet_often_and_nobody_passes_through_the_other() {
    let fight = |seed: u32| {
        let mass = [ADULT, 0.36 * ADULT, HATCHLING][seed as usize % 3];
        let size = size_of(mass);
        let mut sim = alone(mass, 110.0 + 12.0 * f64::from(seed)).alone();
        // The luck of a mind follows from the moment in which it comes.
        (0..seed).for_each(|_| order(&mut sim, &[]));
        order(&mut sim, &[Command::Duel(Some(mass)), Command::Auto(true)]);
        let anatomy = Anatomy::new(mass);
        let (mut meets, mut last, mut bites, mut deep) = (0, -10.0, 0, [0.0; 2]);
        let (mut old, mut seconds, mut fastest) = (sim.snapshot(), 0.0, [0.0f32; 2]);
        // Until when each of them turns over in a dodge.
        let mut rolls = [0.0; 2];
        for tick in 0..90 * 60 {
            order(&mut sim, &[]);
            let now = sim.snapshot();
            let (Some(pair), Some(before)) = (both(&now), both(&old)) else { break };
            seconds = f64::from(tick) * TICK;
            if pair.iter().any(|dragon| dragon.fight.beaten) {
                break;
            }
            // The jaws of one are close to the skin of the other one, and in front of it.
            let jaws = |[one, other]: [&Dragon; 2]| {
                let (gap, ahead) = flight::strike::gap([&one.pose, &other.pose], [&anatomy; 2]);
                gap < 1.2 * size && ahead > 0.5
            };
            if apart(&now) < 14.0 * size && (jaws(pair) || jaws([pair[1], pair[0]])) {
                meets += u32::from(seconds - last > 2.0);
                last = seconds;
            }
            // Alone, and while one has hold of the other one.
            deep[usize::from(pair[0].fight.clinch.is_some())] += if inside(pair) > 0.3 * size { TICK } else { 0.0 };
            for ((now, old), rolls) in pair.into_iter().zip(before).zip(&mut rolls) {
                if old.fight.snaps && !now.fight.snaps {
                    *rolls = seconds + 2.5 * f64::from(anatomy.pace);
                }
                let blow = now.fight.blow.filter(|blow| Some(blow.count) != old.fight.blow.map(|blow| blow.count));
                bites += u32::from(blow.is_some());
                // Nothing jumps, whatever happens to it.
                let moved = (now.pose.position - old.pose.position).as_vec3() / TICK as f32;
                let off = (moved - now.velocity).length().min((moved - old.velocity).length());
                assert!(off < 20.0, "{seed}: it jumps with {off:.0} m/s at {seconds:.2} s");
                let turned = now.pose.turn.angle_between(old.pose.turn) / TICK as f32 * size.sqrt();
                let fastest = &mut fastest[usize::from(seconds < *rolls)];
                *fastest = fastest.max(turned);
                assert!(now.pose.position.is_finite() && (0.0..=1.0).contains(&now.fight.life), "{}", now.fight.life);
            }
            old = now;
        }
        (meets, bites, seconds, deep, fastest)
    };
    let fights: Vec<_> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..24).map(|seed| scope.spawn(move || fight(seed))).collect();
        running.into_iter().map(|fight| fight.join().unwrap()).collect()
    });
    for (meets, bites, seconds, deep, fastest) in &fights {
        println!("{meets} meetings, {bites} bites in {seconds:.0} s, {deep:.2?} s inside each other, {fastest:.0?} rad/s");
    }
    let minutes = fights.iter().map(|fight| fight.2).sum::<f64>() / 60.0;
    let each = |sum: u32| f64::from(sum) / minutes;
    let meets = each(fights.iter().map(|fight| fight.0).sum());
    let bites = each(fights.iter().map(|fight| fight.1).sum());
    println!("{meets:.1} meetings and {bites:.1} bites in a minute");
    assert!(meets >= 5.0 && bites >= 2.0, "{meets} {bites}");
    // They are pushed apart softly, so two in full flight may be inside each other for a tick or two.
    // Whoever has hold of somebody is as close as that gets, and is pressed into that one a little while both struggle.
    let deep = [0, 1].map(|held| fights.iter().map(|fight| fight.3[held]).sum::<f64>() / (60.0 * minutes));
    println!("inside each other for {:.3} % of the time, and in holds for {:.3} %", 100.0 * deep[0], 100.0 * deep[1]);
    assert!(deep[0] < 0.0005 && deep[1] < 0.005, "they fly inside each other: {deep:?}");
    assert!(fights.iter().all(|fight| fight.4[0] < 17.0 && fight.4[1] < 32.0), "nobody tumbles so fast");
}

/// Opponents use their claws as players do: they hold on, bite, let go in time, and throw themselves about to get free.
#[test]
fn opponents_grab_each_other_and_struggle() {
    let fight = |seed: u32| {
        let mut sim = alone(ADULT, 120.0 + 10.0 * f64::from(seed)).alone();
        (0..seed).for_each(|_| order(&mut sim, &[]));
        order(&mut sim, &[Command::Duel(Some(ADULT)), Command::Auto(true)]);
        let (mut holds, mut jerks, mut tired) = (0, 0, 0);
        let mut old = sim.snapshot();
        for _ in 0..60 * 60 {
            order(&mut sim, &[]);
            let now = sim.snapshot();
            let (Some(pair), Some(before)) = (both(&now), both(&old)) else { break };
            for (now, old) in pair.into_iter().zip(before) {
                let count = |dragon: &Dragon| dragon.fight.clinch.map_or(0, |clinch| clinch.jerks);
                holds += u32::from(now.fight.clinch.is_some_and(|clinch| clinch.holds) && old.fight.clinch.is_none());
                jerks += u32::from(old.fight.clinch.is_some() && count(now) > count(old));
                tired += u32::from(now.fight.clinch.is_some_and(|clinch| clinch.holds) && now.reserve <= 0.0);
            }
            old = now;
        }
        [holds, jerks, tired]
    };
    let all: Vec<_> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..8).map(|seed| scope.spawn(move || fight(seed))).collect();
        running.into_iter().map(|fight| fight.join().unwrap()).collect()
    });
    let sum = |i: usize| all.iter().map(|fight| fight[i]).sum::<u32>();
    println!("{} holds, {} jerks", sum(0), sum(1));
    assert!(sum(0) >= 8 && sum(1) >= 4, "{all:?}");
    assert_eq!(sum(2), 0, "they let go before they have no strength left");
}

/// Whoever wants to leave a fight with an equal one can do that.
#[test]
fn an_adult_that_flees_from_an_adult_gets_away() {
    for high in [120.0, 260.0] {
        let mut sim = alone(ADULT, high);
        order(&mut sim, &[Command::Duel(Some(ADULT))]);
        // It waits until the opponent comes close, and then flies away from it with all its strength.
        let (mut flees, mut hurt) = (None, 0.0);
        for tick in 0..120 * 60 {
            let now = sim.snapshot();
            let Some([me, foe]) = both(&now) else { break };
            let to = (foe.pose.position - me.pose.position).as_vec3();
            if flees.is_none() && tick > 240 && to.length() < 20.0 {
                (flees, hurt) = (Some(tick), me.fight.life);
            }
            // It only looks away from the other one, so it would fly into a mountain sooner or later.
            if flees.is_some_and(|from| tick > from + 45 * 60 || to.length() > 100.0) {
                break;
            }
            let steer = match flees {
                None => {
                    let round = tick as f32 * 0.005;
                    Steer { aim: Vec3::new(round.sin(), 0.05, round.cos()).normalize(), ahead: 1.0, ..Default::default() }
                }
                Some(_) => Steer { aim: -to.with_y(0.0).normalize(), ahead: 1.0, burst: true, ..Default::default() },
            };
            order(&mut sim, &[Command::Steer(steer)]);
        }
        let now = sim.snapshot();
        let me = now.of(ME).unwrap();
        println!("from {high} m: {:.0} m apart in the end, life {:.2} of {hurt:.2}", apart(&now), me.fight.life);
        assert!(flees.is_some(), "the opponent never comes");
        assert!(!me.fight.beaten && me.fight.life > hurt - 0.4 && apart(&now) > 45.0);
    }
}

/// A fight goes on after a save as if nothing had happened, and is the same on one thread and on many.
#[test]
fn a_fight_can_be_saved_at_any_moment() {
    let mut sim = alone(ADULT, 150.0);
    order(&mut sim, &[Command::Duel(Some(0.5 * ADULT)), Command::Auto(true)]);
    let mut single = alone(ADULT, 150.0).alone();
    order(&mut single, &[Command::Duel(Some(0.5 * ADULT)), Command::Auto(true)]);
    let (mut winds, mut dodges, mut bitten) = (false, false, false);
    let mut copies: Vec<(u64, Simulation)> = Vec::new();
    for tick in 0..60 * 60u64 {
        order(&mut sim, &[]);
        order(&mut single, &[]);
        let now = sim.snapshot();
        assert!(now == single.snapshot(), "one thread makes another world at tick {tick}");
        for (_, copy) in &mut copies {
            order(copy, &[]);
            assert!(now == copy.snapshot(), "the save goes on in another way at tick {tick}");
        }
        copies.retain(|(from, _)| tick < from + 300);
        // In the middle of a bite, in the middle of a dodge, and right after a hit.
        let any = |of: &dyn Fn(&Dragon) -> bool| now.dragons.iter().any(of);
        let new = [
            (&mut winds, any(&|dragon| dragon.fight.bite == Bite::Lunges)),
            (&mut dodges, any(&|dragon| dragon.fight.rested < 0.1)),
            (&mut bitten, any(&|dragon| dragon.fight.blow.is_some())),
        ];
        for (done, here) in new {
            if here && !std::mem::replace(done, here) {
                let save = Save::from_bytes(&sim.save().to_bytes()).unwrap();
                let mut copy = alone(ADULT, 10.0);
                copy.load(&save);
                copies.push((tick, copy));
            }
        }
        if winds && dodges && bitten && copies.is_empty() {
            return;
        }
    }
    panic!("nobody was bitten in a minute");
}

/// What a bite does follows from the numbers in the data file and from both weights, never from the speed.
#[test]
fn a_heavier_dragon_bites_harder_and_speed_does_not_matter() {
    let numbers = Definitions::read(&assets().join("data")).unwrap();
    let (rules, biting) = (numbers.healing, numbers.biting);
    let soft = |part: Part| match part {
        Part::Head => rules.head_soft,
        Part::Body => rules.body_soft,
        Part::Wing => rules.wing_soft,
        Part::Tail => rules.tail_soft,
    };
    let bite = |mass: f32, faster: f32| {
        let mut sim = alone(mass, 300.0);
        order(&mut sim, &[Command::Duel(Some(ADULT))]);
        let mut save = sim.save();
        save.place_behind(faster);
        sim.load(&save);
        for _ in 0..240 {
            let now = sim.snapshot();
            let [me, foe] = both(&now).unwrap();
            if let Some(blow) = foe.fight.blow {
                assert!(blow.by == me.id && foe.fight.life < me.fight.life, "{} {}", foe.fight.life, me.fight.life);
                println!("{mass:.0} kg, {faster:.0} m/s faster: {:?}, harm {:.2}", blow.part, blow.harm);
                return blow.harm / soft(blow.part);
            }
            let to = (foe.pose.position - me.pose.position).as_vec3();
            let steer = Steer { aim: to.normalize(), ahead: 1.0, burst: true, ..Default::default() };
            // The jaws need a moment, longer for a large dragon. So it presses as much earlier as it gets closer until then.
            let soon = to.length() - (me.velocity - foe.velocity).dot(to.normalize()) * 1.2 * flight::Anatomy::new(mass).pace;
            order(&mut sim, &[Command::Steer(steer), Command::Bite(soon < 2.0 * (size_of(ADULT) + size_of(mass)))]);
        }
        panic!("{mass:.0} kg and {faster:.0} m/s faster: the bite never lands");
    };
    let [slow, fast, small] = [bite(ADULT, 8.0), bite(ADULT, 20.0), bite(HATCHLING, 20.0)];
    assert!((slow - fast).abs() < 1e-4 && (fast - 0.01 * biting.bite_damage).abs() < 1e-4, "{slow} {fast}");
    assert!(small < 0.5 * fast && small >= 0.99 * rules.weight_least * fast, "{small}");
    assert!(soft(Part::Head) > soft(Part::Body) && soft(Part::Body) > soft(Part::Tail));
}

/// Nobody is hurt any more after giving up, and is well again after a while.
#[test]
fn whoever_gives_up_is_left_alone() {
    let mut sim = alone(HATCHLING, 200.0);
    order(&mut sim, &[Command::Duel(Some(HATCHLING))]);
    let mut beaten = None;
    for tick in 0..150 * 60 {
        let now = sim.snapshot();
        let me = now.of(ME).unwrap();
        if me.fight.beaten {
            let from = *beaten.get_or_insert(tick);
            assert!(me.fight.life >= 0.0);
            assert!(tick < from + 25 * 60, "it never gets better");
        } else if beaten.is_some() {
            assert!(me.fight.life > 0.45);
            return;
        }
        let aim = Vec3::new((tick as f32 * 0.004).sin(), 0.05, (tick as f32 * 0.004).cos()).normalize();
        order(&mut sim, &[Command::Steer(Steer { aim, ahead: 1.0, ..Default::default() })]);
    }
    panic!("nobody ever wins against a hatchling that only flies in circles");
}

/// The snap of a player gets it out of the way, costs strength, and does nothing on the ground.
#[test]
fn players_bite_and_snap_with_simple_commands() {
    let mut sim = alone(ADULT, 200.0);
    let glide = Steer { aim: Vec3::NEG_Z, ahead: 1.0, ..Default::default() };
    for _ in 0..120 {
        order(&mut sim, &[Command::Steer(glide)]);
    }
    let mut other = alone(ADULT, 10.0);
    other.load(&sim.save());
    // Pressing the key all the time doesn't help.
    for _ in 0..30 {
        order(&mut sim, &[Command::Snap(Vec3::X)]);
        order(&mut other, &[]);
    }
    let now = sim.snapshot();
    let moved = (now.of(ME).unwrap().pose.position - other.snapshot().of(ME).unwrap().pose.position).x;
    assert!((7.0..11.0).contains(&moved) && !now.of(ME).unwrap().fight.snaps, "{moved}");
    // A short press bites once, and nonsense does nothing.
    order(&mut sim, &[Command::Snap(Vec3::NAN), Command::Bite(true), Command::Bite(false)]);
    let mut seen = Vec::new();
    for _ in 0..90 {
        order(&mut sim, &[]);
        let bite = sim.snapshot().of(ME).unwrap().fight.bite;
        if seen.last() != Some(&bite) {
            seen.push(bite);
        }
    }
    assert_eq!(seen, [Bite::Winds, Bite::Lunges, Bite::Rest]);
    // Opponents come and go, also for a dragon in the cave.
    order(
        &mut sim,
        &[Command::SetMass(HATCHLING), Command::Move(land().island.place("nest").unwrap() + DVec3::Y), Command::Duel(Some(ADULT))],
    );
    let now = sim.snapshot();
    let [me, foe] = both(&now).unwrap();
    assert!(land().island.in_cave(me.pose.position) && !land().island.in_cave(foe.pose.position));
    (0..60).for_each(|_| order(&mut sim, &[]));
    assert_eq!(both(&sim.snapshot()).unwrap()[1].pose.mode, Mode::Air);
    order(&mut sim, &[Command::Duel(None)]);
    assert_eq!(sim.snapshot().dragons.len(), 1);
}

/// How long a tick takes with a fight in it. Run it with `--ignored --nocapture`.
#[test]
#[ignore]
fn cost_of_a_tick() {
    for fights in [false, true] {
        let mut sim = alone(ADULT, 150.0);
        if fights {
            order(&mut sim, &[Command::Duel(Some(ADULT)), Command::Auto(true)]);
        }
        (0..300).for_each(|_| order(&mut sim, &[]));
        let mut each: Vec<f64> = (0..1200)
            .map(|_| {
                let start = std::time::Instant::now();
                order(&mut sim, &[]);
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        each.sort_by(f64::total_cmp);
        println!("fight {fights}: {:.3} ms, slowest hundredth {:.3} ms", each[600], each[1188]);
    }
}
