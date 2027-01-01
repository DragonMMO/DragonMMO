//! Lets the minds of opponents fight each other on the real island, many times, and counts what happens.

use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use defs::{Definitions, NewDragon};
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{PlayerId, TICK};
use flight::anatomy::{ADULT, HATCHLING};
use flight::strike::gap;
use flight::{Anatomy, Mode};
use protocol::combat::{Bite, Side};
use protocol::{Command, Dragon, Order, Snapshot, Steer};
use rayon::prelude::*;
use render::{Camera, Frame, Renderer};
use rig::{Figure, Motion, Rig};
use sim::{Land, Reflexes, Simulation};
use world::island::Island;
use world::skin::Skin;
use world::trunks::Trunks;

use crate::{picture, shots};

const ME: PlayerId = PlayerId(1);
/// Fights of each pair, and the most seconds of one.
const FIGHTS: usize = 48;
const LONG: f64 = 150.0;

/// What happened in a fight. The first of each pair is for the dragon of the player.
#[derive(Default)]
struct Count {
    seconds: f64,
    meets: [u32; 2],
    /// Meetings of both of them, however many jaws were there.
    both: u32,
    winds: [u32; 2],
    bites: [u32; 2],
    snaps: [u32; 2],
    harm: [f32; 2],
    /// How often each of them grabbed the other one from behind, and from the front, seconds of those holds, and the harm
    /// of bites from behind.
    holds: [[u32; 2]; 2],
    held: [f64; 2],
    chews: f32,
    /// Swipes that landed, rakes, and the harm of both.
    swipes: u32,
    rakes: u32,
    claws: f32,
    /// Seconds close to each other, lower than the trees, and more than 60 sizes apart.
    close: f64,
    low: f64,
    apart: f64,
    /// The longest time that one of them was on the ground at a stretch.
    sits: f64,
    /// Who gave up first.
    lost: Option<usize>,
}

/// Whether the jaws of one are close to the skin of another one, and in front of it.
fn meets(one: &Dragon, other: &Dragon, anatomies: [&Anatomy; 2]) -> bool {
    let (gap, ahead) = gap([&one.pose, &other.pose], anatomies);
    gap < 1.2 * anatomies[0].size && ahead > 0.5
}

/// Two minds that see each other, over one of three places. Each number gives another fight.
fn begin(land: &Land, reflexes: &Reflexes, numbers: &Definitions, masses: [f32; 2], seed: usize) -> Simulation {
    let mut numbers = numbers.clone();
    let place = ["meadow", "lake", "cliffs"][seed % 3];
    numbers.new_dragon = NewDragon { new_mass: masses[0], appears_at: place.into() };
    numbers.flocks = Vec::new();
    let from = land.island.place(place).unwrap_or(DVec3::ZERO);
    let ground = f64::from(land.island.height(from.x, from.z)).max(0.0);
    let off = DVec3::new((seed % 7) as f64 * 30.0 - 90.0, 0.0, (seed / 7) as f64 * 25.0 - 75.0);
    let at = DVec3::new(from.x, ground + 90.0 + 15.0 * (seed % 5) as f64, from.z) + off;
    let mut sim = Simulation::new(land.clone(), reflexes.clone(), numbers).alone();
    let order = |command| Order { player: ME, command };
    sim.step(&[order(Command::Join), order(Command::Move(at))]);
    // The luck of a mind follows from the moment in which it comes.
    for _ in 0..seed {
        sim.step(&[]);
    }
    sim.step(&[order(Command::Move(at)), order(Command::Duel(Some(masses[1]))), order(Command::Auto(true))]);
    sim
}

fn fight(land: &Land, reflexes: &Reflexes, numbers: &Definitions, masses: [f32; 2], seed: usize, (circles, trace): (bool, bool)) -> Count {
    let mut sim = begin(land, reflexes, numbers, masses, seed);
    sim.step(&[Order { player: ME, command: Command::Auto(!circles) }]);
    let anatomies = masses.map(Anatomy::new);
    let mut count = Count::default();
    let mut sits = [0.0; 2];
    let mut nearest = [f32::MAX; 2];
    let mut met = -10.0;
    let (mut last, mut old) = ([-10.0f64; 2], None::<Snapshot>);
    for tick in 0..(LONG / TICK) as usize {
        // A beginner, who only flies in wide circles.
        let round = tick as f32 * TICK as f32 * [0.15, 0.25, 0.35][seed % 3];
        let steer = Steer { aim: Vec3::new(round.sin(), 0.05, round.cos()).normalize(), ahead: 1.0, ..Default::default() };
        let order = Order { player: ME, command: Command::Steer(steer) };
        sim.step(if circles { std::slice::from_ref(&order) } else { &[] });
        let now = sim.snapshot();
        let time = tick as f64 * TICK;
        let Some(me) = now.of(ME) else { break };
        let Some(foe) = now.dragons.iter().find(|dragon| dragon.player.is_none()) else { break };
        let both = [me, foe];
        count.seconds = time;
        let apart = (me.pose.position - foe.pose.position).length() / f64::from(anatomies[0].size.max(anatomies[1].size));
        count.close += if apart < 7.0 { TICK } else { 0.0 };
        count.apart += if apart > 60.0 { TICK } else { 0.0 };
        let height = |at: DVec3| at.y - f64::from(land.island.height(at.x, at.z)).max(0.0);
        count.low += if both.iter().any(|dragon| height(dragon.pose.position) < 20.0) { TICK } else { 0.0 };
        for side in 0..2 {
            let [one, other] = [both[side], both[1 - side]];
            let sizes = [&anatomies[side], &anatomies[1 - side]];
            if apart < 12.0 && meets(one, other, sizes) {
                count.meets[side] += u32::from(time - last[side] > 2.0);
                last[side] = time;
                count.both += u32::from(time - met > 2.0);
                met = time;
            }
            sits[side] = if one.pose.mode == Mode::Air { 0.0 } else { sits[side] + TICK };
            count.sits = count.sits.max(sits[side]);
            let gap = if apart < 14.0 { gap([&one.pose, &other.pose], sizes).0 / sizes[0].size } else { f32::MAX };
            let Some(old) = old.as_ref().and_then(|old| old.dragons.iter().find(|old| old.id == one.id)) else { continue };
            if one.fight.bite == Bite::Lunges {
                nearest[side] = nearest[side].min(gap);
            } else if trace && old.fight.bite == Bite::Lunges {
                println!(
                    "{time:6.2} s  {} bites, {:.2} sizes from the skin",
                    ["me", "foe"][side],
                    std::mem::replace(&mut nearest[side], f32::MAX)
                );
            }
            if let Some(clinch) = one.fight.clinch.filter(|clinch| clinch.holds) {
                let from = usize::from(clinch.side == Side::Front);
                count.held[from] += TICK;
                count.holds[side][from] += u32::from(old.fight.clinch.is_none());
            } else if let Some(clinch) = old.fight.clinch.filter(|clinch| trace && clinch.holds) {
                println!("{time:6.2} s  {} held from {:?} for {:.1} s", ["me", "foe"][side], clinch.side, clinch.since);
            }
            count.winds[side] += u32::from(one.fight.bite == Bite::Winds && old.fight.bite != Bite::Winds);
            count.snaps[side] += u32::from(!one.fight.snaps && old.fight.snaps);
            if let Some(blow) = one.fight.blow.filter(|blow| old.fight.blow.is_none_or(|old| old.count != blow.count)) {
                count.harm[1 - side] += blow.harm;
                match blow.scratch {
                    Some(scratch) if scratch.both => count.rakes += 1,
                    Some(_) => count.swipes += 1,
                    None => count.bites[1 - side] += 1,
                }
                count.claws += if blow.scratch.is_some() { blow.harm } else { 0.0 };
                if blow.scratch.is_none() && one.fight.clinch.is_some_and(|clinch| !clinch.holds && clinch.side == Side::Back) {
                    count.chews += blow.harm;
                }
                if trace {
                    let who = ["me", "foe"][side];
                    let what = blow.scratch.map_or("", |scratch| if scratch.both { "rake " } else { "claws " });
                    println!("{time:6.2} s  {who:<4}{what}{:?}, harm {:.2}, life {:.2}", blow.part, blow.harm, one.fight.life);
                }
            }
        }
        if trace && tick % 30 == 0 {
            let show = |dragon: &Dragon| {
                let height =
                    dragon.pose.position.y - f64::from(land.island.height(dragon.pose.position.x, dragon.pose.position.z)).max(0.0);
                let Dragon { velocity, reserve, fight, .. } = dragon;
                let state = ["", "winds", "lunges"][fight.bite as usize];
                format!("{height:4.0} m high {:3.0} m/s {:+5.1} up, strength {reserve:.2}, {state:<6}", velocity.length(), velocity.y)
            };
            let plans = sim.plans();
            let plan =
                |dragon: &Dragon| plans.iter().find(|(id, _)| *id == dragon.id).map_or(String::new(), |(_, plan)| format!("{plan:?}"));
            let above = me.pose.position.y - foe.pose.position.y;
            println!("{time:6.2} s  {apart:5.1} apart, {above:+4.0} m | {:<6} {} | {:<6} {}", plan(me), show(me), plan(foe), show(foe));
        }
        // An opponent flees with so little life, and that ends the fight for both in the same way.
        if let Some(side) = (0..2).find(|&side| both[side].fight.beaten || both[side].fight.life < numbers.opponent_mind.flees_below) {
            count.lost = Some(side);
            break;
        }
        old = Some(now);
    }
    count
}

/// Sheets of pictures of the blows in one of these fights, each from half a second before to a second after it.
fn film(
    folder: &Path,
    reflexes: &Reflexes,
    numbers: &Definitions,
    masses: [f32; 2],
    seed: usize,
    most: usize,
) -> Result<(), Box<dyn Error>> {
    const SIZE: [u32; 2] = [640, 420];
    const ACROSS: usize = 4;
    const DOWN: usize = 3;
    let scene = shots::scene()?;
    let land = Land { island: scene.island.clone(), trunks: Arc::new(Trunks::new(&scene.island, &scene.nature)) };
    let weather = Definitions::read(Path::new("assets/data"))?.weather;
    let skin = Skin::load("assets/models/dragon.skin")?;
    let rig = Rig::new(&skin.bones)?;
    let anatomies = masses.map(Anatomy::new);
    // First it lets them fight, to know when something happens.
    let mut sim = begin(&land, reflexes, numbers, masses, seed);
    let mut blows: Vec<(u64, String)> = Vec::new();
    let mut old: Option<Snapshot> = None;
    for _ in 0..(LONG / TICK) as usize {
        sim.step(&[]);
        let now = sim.snapshot();
        for (who, dragon) in now.dragons.iter().enumerate() {
            let before = old.as_ref().and_then(|old| old.dragons.get(who)).and_then(|dragon| dragon.fight.blow).map(|blow| blow.count);
            if let Some(blow) = dragon.fight.blow.filter(|blow| Some(blow.count) != before)
                && blows.last().is_none_or(|(tick, _)| now.tick > tick + 60)
            {
                blows.push((now.tick, format!("{:?}, harm {:.2}", blow.part, blow.harm)));
            }
        }
        old = Some(now);
    }
    blows.truncate(most);

    let mut renderer = Renderer::for_pictures(SIZE, Path::new("assets"), &scene, render::Quality::High.into())?;
    let mut sim = begin(&land, reflexes, numbers, masses, seed);
    let mut motions = [Motion::default(), Motion::default()];
    let [width, height] = SIZE.map(|x| x as usize);
    let mut sheet = vec![0u8; width * ACROSS * height * DOWN * 4];
    let slow = f64::from(anatomies[0].size.max(anatomies[1].size)).sqrt() / TICK;
    let (first, step) = ((0.5 * slow) as u64, (0.11 * slow) as u64);
    let last = blows.last().map_or(0, |(tick, _)| tick + 12 * step);
    let (mut way, mut far) = (Vec3::X, 12.0);
    for _ in 0..last {
        sim.step(&[]);
        let now = sim.snapshot();
        let animals: Vec<_> = (now.dragons.iter().zip(&anatomies).zip(&mut motions))
            .map(|((dragon, anatomy), motion)| {
                motion.call(dragon.breath.length());
                let bones = rig.bones(anatomy, &Figure::default(), &dragon.pose, motion, TICK as f32);
                render::Animal {
                    id: dragon.id.0,
                    at: dragon.pose.position,
                    young: anatomy.young(),
                    female: false,
                    dress: None,
                    toasted: 0.0,
                    bones,
                }
            })
            .collect();
        let [Some(a), Some(b)] = [0, 1].map(|i| now.dragons.get(i)) else { break };
        let Some((tick, what)) = blows.iter().find(|(tick, _)| now.tick + first + 30 > *tick && now.tick < tick + 12 * step) else {
            continue;
        };
        // From the side of the line between both, so nobody hides the other one.
        let line = (b.pose.position - a.pose.position).as_vec3();
        let aside = line.normalize_or(Vec3::X).cross(Vec3::Y).normalize_or(Vec3::X) + Vec3::Y * 0.25;
        let aside = if aside.dot(way) < 0.0 { aside.with_x(-aside.x).with_z(-aside.z) } else { aside };
        let size = anatomies[0].size.max(anatomies[1].size);
        let wide = (0.9 * line.length() + 11.0 * size).min(34.0 * size);
        let begins = now.tick + first + 29 <= *tick;
        let ease = if begins { 1.0 } else { 0.12 };
        way = way.lerp(aside.normalize(), ease).normalize();
        far += (wide - far) * ease;
        let middle = a.pose.position.lerp(b.pose.position, 0.5);
        let mut eye = middle + (way * far).as_dvec3();
        eye.y = eye.y.max(scene.island.floor(eye + DVec3::Y * 5.0) + 2.0);
        let look = (middle - eye).as_vec3().normalize();
        let camera = Camera { eye, yaw: look.x.atan2(-look.z), pitch: look.y.asin(), roll: 0.0, view: 0.8 };
        if begins {
            renderer.cut();
        }
        let (weather, dragons, time) = (&weather, &animals[..], now.time);
        renderer.draw(&Frame {
            camera,
            hour: 10.0,
            time,
            weather,
            dragons,
            sheep: &[],
            deer: &[],
            trout: &[],
            fires: &[],
            burns: None,
            signs: &[],
            text: &[],
        });
        let Some(since) = (now.tick + first).checked_sub(*tick).filter(|since| since % step == 0) else { continue };
        let shown = (since / step) as usize;
        if shown >= ACROSS * DOWN {
            continue;
        }
        let (_, pixels) = renderer.picture();
        let (left, top) = (shown % ACROSS * width, shown / ACROSS * height);
        for (y, row) in pixels.chunks_exact(width * 4).enumerate() {
            let from = ((top + y) * width * ACROSS + left) * 4;
            sheet[from..from + width * 4].copy_from_slice(row);
        }
        if shown + 1 == ACROSS * DOWN {
            let path = folder.join(format!("duel_{seed}_{tick}.png"));
            picture::write(&path, width * ACROSS, height * DOWN, 4, &sheet)?;
            println!("{}: {what}", path.display());
        }
    }
    Ok(())
}

/// Changes numbers of the minds or the rules for one try, from words such as `turns_speed=5`.
fn tries(numbers: &mut Definitions, words: &[String]) -> Result<(), Box<dyn Error>> {
    let mut all = [
        ron::to_string(&numbers.opponent_mind)?,
        ron::to_string(&numbers.biting)?,
        ron::to_string(&numbers.dodging)?,
        ron::to_string(&numbers.fire_harm)?,
        ron::to_string(&numbers.crash_harm)?,
        ron::to_string(&numbers.healing)?,
    ];
    for (name, number) in words.iter().filter_map(|word| word.split_once('=')) {
        let find = |text: &String| text.match_indices(&format!("{name}:")).map(|(i, _)| i).find(|&i| text[..i].ends_with(['(', ',']));
        let (text, at) = all.iter_mut().find_map(|text| find(text).map(|at| (text, at))).ok_or_else(|| format!("There is no {name}"))?;
        let from = at + name.len() + 1;
        let to = from + text[from..].find([',', ')']).unwrap_or(0);
        text.replace_range(from..to, number);
    }
    numbers.opponent_mind = ron::from_str(&all[0])?;
    numbers.biting = ron::from_str(&all[1])?;
    numbers.dodging = ron::from_str(&all[2])?;
    numbers.fire_harm = ron::from_str(&all[3])?;
    numbers.crash_harm = ron::from_str(&all[4])?;
    numbers.healing = ron::from_str(&all[5])?;
    Ok(())
}

pub fn run(words: &[String]) -> Result<(), Box<dyn Error>> {
    let island = Arc::new(Island::load(Path::new("assets/island"))?);
    let nature = world::nature::Nature::read(Path::new("assets/data"))?;
    let land = Land { trunks: Arc::new(Trunks::new(&island, &nature)), island };
    let reflexes = Reflexes(Arc::new(flight::Mind::load("assets/data/flight.mind")?));
    let mut numbers = Definitions::read(Path::new("assets/data"))?;
    tries(&mut numbers, words)?;
    let half = 0.36 * ADULT;
    let pairs = [
        ("adults", [ADULT; 2]),
        ("half-grown", [half; 2]),
        ("hatchlings", [HATCHLING; 2]),
        ("half, adult", [half, ADULT]),
        ("hatchling, adult", [HATCHLING, ADULT]),
    ];
    if let Some(word) = words.first().filter(|word| *word == "trace") {
        let which = |i: usize| words.get(i).map_or(Ok(0), |word| word.parse::<usize>());
        println!("{word}");
        fight(
            &land,
            &reflexes,
            &numbers,
            pairs[which(1)? % pairs.len()].1,
            which(2)?,
            (words.last().is_some_and(|word| word == "circles"), true),
        );
        return Ok(());
    }
    if let Some(folder) = words.get(1).filter(|_| words[0] == "film") {
        let which = |i: usize, usual: usize| words.get(i).map_or(Ok(usual), |word| word.parse::<usize>());
        let masses = pairs[which(2, 0)? % pairs.len()].1;
        return film(Path::new(folder), &reflexes, &numbers, masses, which(3, 0)?, which(4, 4)?);
    }
    println!(
        "{FIGHTS} fights for each pair. Numbers are for a minute: meetings with jaws at the skin, bites begun and landed (first, second).\n\
         {:<18}{:>9}{:>7}{:>12}{:>12}{:>12}{:>11}{:>8}{:>8}{:>8}{:>8}{:>8}{:>12}{:>12}{:>12}{:>8}{:>8}{:>8}{:>8}{:>16}",
        "who",
        "seconds",
        "meet",
        "each",
        "begun",
        "landed",
        "snaps",
        "close",
        "trees",
        "apart",
        "sits",
        "harm",
        "from behind",
        "from front",
        "for seconds",
        "chewed",
        "swipes",
        "rakes",
        "claws",
        "won (1st, 2nd)"
    );
    let circles = words.first().is_some_and(|word| word == "circles");
    for (name, masses) in pairs {
        let all: Vec<Count> =
            (0..FIGHTS).into_par_iter().map(|seed| fight(&land, &reflexes, &numbers, masses, seed, (circles, false))).collect();
        let minutes = all.iter().map(|count| count.seconds).sum::<f64>() / 60.0;
        let each = |of: &dyn Fn(&Count) -> f64| all.iter().map(of).sum::<f64>() / minutes;
        let two = |of: &dyn Fn(&Count) -> [u32; 2]| {
            let [a, b] = [0, 1].map(|side| each(&|count| of(count)[side].into()));
            format!("{a:.1} {b:.1}")
        };
        let part = |of: &dyn Fn(&Count) -> f64| format!("{:.0}%", 100.0 / 60.0 * each(of));
        let lasts = [0, 1].map(|from| {
            let many = all.iter().map(|count| count.holds[0][from] + count.holds[1][from]).sum::<u32>();
            format!("{:.1}", all.iter().map(|count| count.held[from]).sum::<f64>() / f64::from(many.max(1)))
        });
        let lasts = lasts.join(" ");
        let sits = all.iter().map(|count| count.sits).fold(0.0, f64::max);
        let won = [1, 0].map(|side| all.iter().filter(|count| count.lost == Some(side)).count());
        println!(
            "{name:<18}{:>9.0}{:>7.1}{:>12}{:>12}{:>12}{:>11}{:>8}{:>8}{:>8}{:>8.0}{:>8.2}{:>12}{:>12}{:>12}{:>8.2}{:>8.1}{:>8.2}{:>8.2}{:>16}",
            60.0 * minutes / FIGHTS as f64,
            each(&|count| count.both.into()),
            two(&|count| count.meets),
            two(&|count| count.winds),
            two(&|count| count.bites),
            two(&|count| count.snaps),
            part(&|count| count.close),
            part(&|count| count.low),
            part(&|count| count.apart),
            sits,
            each(&|count| f64::from(count.harm[0] + count.harm[1])),
            two(&|count| count.holds.map(|from| from[0])),
            two(&|count| count.holds.map(|from| from[1])),
            lasts,
            each(&|count| f64::from(count.chews)),
            each(&|count| count.swipes.into()),
            each(&|count| count.rakes.into()),
            each(&|count| f64::from(count.claws)),
            format!("{} {} of {FIGHTS}", won[0], won[1]),
        );
    }
    Ok(())
}
