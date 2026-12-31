//! Shoals of trout without a window, in the water of the real island.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use dragon_core::glam::{DVec2, DVec3, Vec3Swizzles};
use dragon_core::{PlayerId, TICK};
use flight::Mind;
use flight::anatomy::ADULT;
use protocol::trout::{Doing, NOSE, Trout};
use protocol::{Command, Order};
use sim::{Flocks, Land, Numbers, Reflexes, Save, Shoals, Simulation, Start};
use world::island::Island;
use world::trunks::Trunks;

fn read<T: serde::de::DeserializeOwned>(name: &str) -> T {
    world::read_text(assets().join("data").join(name)).unwrap()
}

fn assets() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
}

fn land() -> Land {
    static LAND: OnceLock<Land> = OnceLock::new();
    let land = LAND.get_or_init(|| {
        let island = Arc::new(Island::load(&assets().join("island")).expect("make it with `tools island`"));
        Land { trunks: Arc::new(Trunks::new(&island, &read("nature.ron"))), island }
    });
    land.clone()
}

fn shoals() -> Shoals {
    read("trout.ron")
}

/// Only with one of the shoals.
fn begin(number: usize) -> Simulation {
    let mind = Mind::read(&std::fs::read(assets().join("data/flight.mind")).unwrap()).expect("make it with `trainer learn`");
    let shoals = Shoals { shoals: vec![shoals().shoals[number].clone()], ..shoals() };
    let flocks = Flocks { flocks: Vec::new(), ..read("sheep.ron") };
    let start = Start { mass: ADULT, place: "nest".into() };
    let numbers = Numbers::read(&assets().join("data")).unwrap();
    Simulation::new(land(), Reflexes(Arc::new(mind)), Numbers { start, flocks, shoals, ..numbers })
}

fn order(command: Command) -> Order {
    Order { player: PlayerId(1), command }
}

fn middle(all: &[Trout]) -> DVec2 {
    all.iter().map(|trout| trout.position.xz()).sum::<DVec2>() / all.len() as f64
}

/// Runs a test on every shoal at the same time.
fn each(test: impl Fn(usize) + Sync) {
    std::thread::scope(|s| {
        (0..shoals().shoals.len()).for_each(|number| {
            _ = s.spawn({
                let test = &test;
                move || test(number)
            })
        })
    });
}

fn flows(number: usize) -> bool {
    let (x, z) = shoals().shoals[number].at;
    land().island.fresh_flow(x, z).is_some_and(|fresh| fresh.flow.length() > 0.1)
}

/// Between the ground and the surface, with all of its body.
fn swims_well(all: &[Trout], who: usize) {
    let island = land().island;
    for trout in all {
        let p = trout.position;
        let level = island.fresh(p.x, p.z).unwrap_or_else(|| panic!("shoal {who}: {:?} is on land: {trout:?}", trout.id));
        let above = (p.y - island.height(p.x, p.z) as f64) as f32;
        assert!(above > 0.09 * trout.length, "shoal {who}: one is in the ground: {above:.3} m, {trout:?}");
        let nose = p + (trout.turned() * dragon_core::glam::Vec3::NEG_Z * NOSE * trout.length).as_dvec3();
        assert!(island.fresh(nose.x, nose.z).is_some(), "shoal {who}: a nose is on land: {trout:?}");
        assert!((trout.deep - (level - p.y as f32)).abs() < 0.12, "shoal {who}: the surface is {level}, and not at {trout:?}");
        if trout.doing != Doing::Leap {
            let least = if trout.doing == Doing::Rise { 0.08 } else { 0.10 };
            assert!(trout.deep > least * trout.length, "shoal {who}: one is above the water: {trout:?}");
        }
    }
}

/// A shoal beside the lake instead of in it still finds a puddle, but crowds there and never calms down.
#[test]
fn every_shoal_has_water_to_swim_in() {
    let island = land().island;
    for (number, shoal) in shoals().shoals.iter().enumerate() {
        let (home, far) = (DVec2::from(shoal.at), shoal.roam.ceil() as i32);
        let deep = |p: DVec2| island.fresh_flow(p.x, p.y).is_some_and(|fresh| fresh.level - island.height(p.x, p.y) > 0.55);
        let near = (-far..=far).flat_map(|x| (-far..=far).map(move |z| DVec2::new(x.into(), z.into())));
        let water = near.filter(|off| off.length() < shoal.roam && deep(home + *off)).count();
        assert!(water >= 15 * shoal.count as usize, "shoal {number}: {water} square metres for {} trout", shoal.count);
    }
}

#[test]
fn trout_stay_in_their_water_and_move_smoothly() {
    each(|number| {
        let mut sim = begin(number);
        let shoal = shoals().shoals[number].clone();
        let first = sim.snapshot().trout;
        assert_eq!(first.len(), shoal.count as usize, "shoal {number} has no room");
        let mut last = first;
        let mut doing = [0u32; 6];
        let (mut seconds, mut fastest, mut sharpest, mut near) = (0.0, 0.0f64, 0.0f32, 0);
        // The way of each of them, to see whether they do anything.
        let mut ways = vec![0.0; last.len()];
        for tick in 0..5 * 60 * 60 {
            sim.step(&[]);
            let now = sim.snapshot().trout;
            if tick % 6 == 0 {
                swims_well(&now, number);
                for (i, a) in now.iter().enumerate() {
                    near += now[..i].iter().filter(|b| a.position.distance(b.position) < 0.15).count();
                }
            }
            for ((now, last), way) in now.iter().zip(&last).zip(&mut ways) {
                let far = now.position.distance(last.position);
                *way += far;
                if now.doing != Doing::Leap && last.doing != Doing::Leap {
                    fastest = fastest.max(far / TICK);
                    sharpest = sharpest.max(protocol::sheep::turn(last.yaw, now.yaw).abs() / TICK as f32);
                }
                doing[now.doing as usize] += 1;
            }
            seconds += TICK;
            last = now;
        }
        let all: u32 = doing.iter().sum();
        let share = doing.map(|ticks| (ticks as f32 / all as f32 * 100.0).round());
        let (least, most) = ways.iter().fold((f64::MAX, 0.0f64), |(a, b), way| (a.min(*way), b.max(*way)));
        let far = last.iter().map(|trout| trout.position.xz().distance(shoal.at.into())).fold(0.0, f64::max);
        println!(
            "shoal {number}: cruise, hold, rise, leap, flee, hide {share:?} %, {least:.0} to {most:.0} m in {seconds:.0} s, \
             at most {fastest:.2} m/s and {sharpest:.1} rad/s, {near} times too close, {far:.0} m from home"
        );
        assert!(doing[Doing::Flee as usize] == 0, "shoal {number}: they flee from nothing");
        // Whoever falls back into the water is fast for a moment.
        assert!(fastest < 2.4 && sharpest < 3.5);
        assert!(least > 8.0, "shoal {number}: one hardly moves");
        assert!(far < shoal.roam + 3.0);
        assert!(f64::from(near as u32) < 0.004 * f64::from(all) / 6.0 + 20.0, "shoal {number}: they swim through each other");
    });
}

#[test]
fn in_a_current_they_hold_their_place_and_face_it() {
    each(|number| {
        if !flows(number) {
            return;
        }
        let mut sim = begin(number);
        let island = land().island;
        let (mut held, mut faces, mut drifts) = (0, 0, Vec::new());
        let mut last: Vec<(Trout, u32)> = Vec::new();
        for _ in 0..90 * 60 {
            sim.step(&[]);
            let now = sim.snapshot().trout;
            let mut next = Vec::new();
            for trout in now {
                let start = last.iter().find(|(start, _)| start.id == trout.id).cloned();
                let (start, ticks) = start.filter(|_| trout.doing == Doing::Hold).unwrap_or((trout.clone(), 0));
                // Once it has found its place, it stays there.
                if ticks == 0 || ticks == 240 {
                    next.push((trout.clone(), ticks + 1));
                } else {
                    if ticks > 240 {
                        drifts.push(trout.position.distance(start.position));
                        let flow = island.fresh_flow(trout.position.x, trout.position.z).unwrap().flow;
                        if flow.length() > 0.15 {
                            held += 1;
                            let up = sim_heading(-flow.as_dvec2());
                            faces += u32::from(protocol::sheep::turn(trout.yaw, up).abs() < 0.6);
                        }
                    }
                    next.push((start, ticks + 1));
                }
            }
            last = next;
        }
        drifts.sort_by(f64::total_cmp);
        let [usual, most] = [0.5, 0.95].map(|share| drifts[(drifts.len() as f64 * share) as usize]);
        println!(
            "shoal {number}: {usual:.2} to {most:.2} m from its place, {:.0} % of the time against the current",
            100.0 * faces as f32 / held as f32
        );
        assert!(usual < 0.35 && most < 1.0);
        assert!(faces * 10 > held * 8);
    });
}

fn sim_heading(way: DVec2) -> f32 {
    way.x.atan2(-way.y) as f32
}

#[test]
fn they_dart_away_from_a_dragon_hide_and_go_on() {
    each(|number| {
        let mut sim = begin(number);
        (0..3 * 60).for_each(|_| sim.step(&[]));
        let before = sim.snapshot().trout;
        let at = middle(&before);
        let island = land().island;
        // On the nearest dry ground.
        let ways = (0..400).map(|i| at + DVec2::from_angle(f64::from(i) * 2.4) * (3.0 + 0.12 * f64::from(i)));
        let p = ways.into_iter().find(|p| island.water(p.x, p.y).is_none()).expect("dry ground");
        let near = DVec3::new(p.x, f64::from(island.height(p.x, p.y)) + 1.0, p.y);
        sim.step(&[order(Command::Join)]);
        sim.step(&[order(Command::Move(near))]);
        let (mut fled, mut fastest, mut last) = (vec![false; before.len()], 0.0f64, before.clone());
        for tick in 0..6 * 60 {
            sim.step(&[]);
            let now = sim.snapshot().trout;
            swims_well(&now, number);
            for (i, (now, last)) in now.iter().zip(&last).enumerate() {
                fled[i] |= now.doing == Doing::Flee;
                fastest = fastest.max(now.position.distance(last.position) / TICK);
                assert!(now.position.distance(last.position) < 0.09, "shoal {number}: one jumps in tick {tick}");
            }
            last = now;
        }
        let count = fled.iter().filter(|fled| **fled).count();
        let close = |all: &[Trout]| {
            let mut far: Vec<f64> = all.iter().map(|trout| trout.position.distance(near)).collect();
            far.sort_by(f64::total_cmp);
            (far[0], far[far.len() / 2])
        };
        let (was, is) = (close(&before), close(&last));
        println!(
            "shoal {number}: {count} of {} fled at up to {fastest:.1} m/s; nearest and usual {was:.0?} m, now {is:.0?} m",
            before.len()
        );
        let should = before.iter().filter(|trout| trout.position.distance(near) < 20.0).count();
        assert!(count >= should && fastest > 1.2, "shoal {number}: {should} should have fled");

        // It stays there and does nothing, and they get used to it.
        for tick in 0..60 * 60 {
            sim.step(&[]);
            if tick % 10 == 0 {
                swims_well(&sim.snapshot().trout, number);
            }
        }
        let now = sim.snapshot().trout;
        let calm = now.iter().filter(|trout| !matches!(trout.doing, Doing::Flee | Doing::Hide)).count();
        println!("shoal {number}: after a minute {calm} go on, {:.0?} m away", close(&now));
        assert!(calm * 10 >= now.len() * 6);

        sim.step(&[order(Command::Leave)]);
        for tick in 0..4 * 60 * 60 {
            sim.step(&[]);
            if tick % 10 == 0 {
                swims_well(&sim.snapshot().trout, number);
            }
        }
        let (home, roam) = (DVec2::from(shoals().shoals[number].at), shoals().shoals[number].roam);
        let lost = sim.snapshot().trout.into_iter().filter(|trout| trout.position.xz().distance(home) > roam + 4.0).count();
        assert!(lost == 0, "shoal {number}: {lost} are not back");
    });
}

#[test]
fn in_the_evening_they_rise_and_jump_and_fall_back_into_the_lake() {
    let jumps = AtomicU32::new(0);
    each(|number| {
        let mut sim = begin(number);
        sim.step(&[order(Command::Join)]);
        sim.step(&[order(Command::SetHour(19.0))]);
        let mut last = sim.snapshot().trout;
        let (mut rises, mut took, mut leaps, mut highest) = (0, 0, 0, 0.0f32);
        let mut takes = vec![false; last.len()];
        for tick in 0..6 * 60 * 60 {
            sim.step(&[]);
            let now = sim.snapshot().trout;
            if tick % 3 == 0 {
                swims_well(&now, number);
            }
            for (i, (now, last)) in now.iter().zip(&last).enumerate() {
                rises += u32::from(now.doing == Doing::Rise && last.doing != Doing::Rise);
                leaps += u32::from(now.doing == Doing::Leap && last.doing != Doing::Leap);
                highest = highest.max(-now.deep);
                let takes_now = now.doing == Doing::Rise && now.breaks().is_some();
                took += u32::from(takes_now && !takes[i]);
                takes[i] = takes_now;
                let (a, b) = (last.position, now.position);
                assert!(a.distance(b) < 0.13, "shoal {number}: one jumps from {a} to {b} in tick {tick}");
            }
            last = now;
        }
        println!("shoal {number}: {rises} rises, {took} at the surface, {leaps} jumps, up to {highest:.2} m above it");
        assert!(rises > 5 && took * 10 >= rises * 6, "shoal {number}: they don't reach the surface");
        if flows(number) {
            assert!(leaps == 0);
        } else {
            assert!(leaps == 0 || (0.12..1.1).contains(&highest));
            jumps.fetch_add(leaps, Relaxed);
        }
    });
    assert!(jumps.into_inner() > 3, "nobody jumps");
}

#[test]
fn a_save_in_the_middle_of_a_flight_continues_exactly() {
    let mut sim = begin(0);
    let at = middle(&sim.snapshot().trout);
    sim.step(&[order(Command::Join)]);
    sim.step(&[order(Command::Move(DVec3::new(at.x - 6.0, 30.0, at.y)))]);
    (0..90).for_each(|_| sim.step(&[]));
    assert!(sim.snapshot().trout.iter().any(|trout| trout.doing == Doing::Flee));
    let bytes = sim.save().to_bytes();
    let mut other = begin(0);
    other.load(&Save::from_bytes(&bytes).unwrap());
    for _ in 0..30 * 60 {
        sim.step(&[]);
        other.step(&[]);
    }
    assert_eq!(sim.snapshot().trout, other.snapshot().trout);
}

#[test]
fn all_shoals_together_cost_little() {
    let mind = Arc::new(Mind::read(&std::fs::read(assets().join("data/flight.mind")).unwrap()).unwrap());
    let land = land();
    let run = |shoals: Shoals| {
        let numbers = Numbers::read(&assets().join("data")).unwrap();
        let flocks = Flocks { flocks: Vec::new(), ..read("sheep.ron") };
        let begin = Instant::now();
        let mut sim = Simulation::new(land.clone(), Reflexes(mind.clone()), Numbers { flocks, shoals, ..numbers });
        let settles = begin.elapsed().as_secs_f64() * 1e3;
        let time = |sim: &mut Simulation| {
            let begin = Instant::now();
            sim.step(&[]);
            begin.elapsed().as_secs_f64() * 1e3
        };
        let mut times: Vec<f64> = (0..60 * 60).map(|_| time(&mut sim)).collect();
        times.sort_by(f64::total_cmp);
        (sim.snapshot().trout.len(), settles, times[times.len() / 2], times[times.len() - 1])
    };
    let none = run(Shoals { shoals: Vec::new(), ..shoals() });
    let all = run(shoals());
    println!("trout, ms until they are there, for a tick, and for the slowest one: without them {none:.3?}, with them {all:.3?}");
    assert!(all.2 - none.2 < 0.4);
}
