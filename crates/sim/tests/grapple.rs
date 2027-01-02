//! Dragons that grab each other on the real island, in the air and on the ground, with players who only look and press
//! keys.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use defs::{Definitions, NewDragon};
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{PlayerId, TICK};
use flight::anatomy::{ADULT, HATCHLING, size_of};
use flight::{Anatomy, Mind};
use protocol::combat::{Bite, Clinch, Side};
use protocol::{Command, Dragon, Mode, Order, Snapshot, Steer};
use sim::{Land, Reflexes, Save, Simulation};
use world::island::Island;
use world::trunks::Trunks;

const ME: PlayerId = PlayerId(1);
const YOU: PlayerId = PlayerId(2);

/// Everything in which two can meet: how heavy they are, whether that is in the air, and whether they face each other.
const SIZES: [[f32; 2]; 3] = [[ADULT, ADULT], [ADULT, HATCHLING], [0.2 * ADULT, ADULT]];
const WAYS: [(bool, bool); 4] = [(true, false), (true, true), (false, false), (false, true)];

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

fn empty() -> Simulation {
    let mind = Mind::load(assets().join("data/flight.mind")).unwrap();
    let numbers = Definitions::read(&assets().join("data")).unwrap();
    let new_dragon = NewDragon { new_mass: ADULT, appears_at: "meadow".into() };
    Simulation::new(land(), Reflexes(Arc::new(mind)), Definitions { new_dragon, regions: Vec::new(), ..numbers })
}

/// Two players, and what they press.
struct Pair {
    sim: Simulation,
    now: Snapshot,
    flies: bool,
    front: bool,
}

impl Pair {
    /// Both are on their way to each other, or one after the other.
    fn new(sim: Simulation, masses: [f32; 2], (flies, front): (bool, bool)) -> Self {
        let mut pair = Pair { sim, now: Snapshot::default(), flies, front };
        for (who, mass) in [ME, YOU].into_iter().zip(masses) {
            pair.step(&[(who, Command::Join), (who, Command::SetMass(mass))]);
        }
        let start = land().island.place("meadow").unwrap() + DVec3::Z * 20.0;
        let stand = f64::from(2.05 * size_of(masses[0]).max(size_of(masses[1])));
        let place = |along: f64| {
            let at = start - DVec3::Z * along;
            at.with_y(f64::from(land().island.height(at.x, at.z)) + if flies { 120.0 } else { stand })
        };
        let far = match (flies, front) {
            (true, true) => 90.0,
            (true, false) => 14.0,
            (false, true) => 11.0,
            (false, false) => 9.5,
        };
        // `Move` keeps the way in which a dragon looks, so both turn around first.
        for tick in 0..180 {
            if tick % 170 == 0 {
                pair.step(&[(ME, Command::Move(place(0.0))), (YOU, Command::Move(place(far)))]);
            }
            pair.steers(!flies && tick < 160, false);
            pair.step(&[]);
        }
        pair
    }

    fn step(&mut self, orders: &[(PlayerId, Command)]) {
        let orders: Vec<_> = orders.iter().map(|(player, command)| Order { player: *player, command: command.clone() }).collect();
        self.sim.step(&orders);
        self.now = self.sim.snapshot();
    }

    fn dragon(&self, who: PlayerId) -> &Dragon {
        self.now.of(who).unwrap()
    }

    fn clinch(&self, who: PlayerId) -> Option<Clinch> {
        self.dragon(who).fight.clinch
    }

    fn apart(&self) -> f32 {
        (self.dragon(ME).pose.position - self.dragon(YOU).pose.position).length() as f32
    }

    /// The first one goes for the other one, which only flies or walks ahead.
    fn steers(&mut self, turns: bool, goes: bool) {
        let way = if self.front { Vec3::Z } else { Vec3::NEG_Z };
        let slow = if turns { 0.35 } else { 0.0 };
        let to = (self.dragon(YOU).pose.position - self.dragon(ME).pose.position).as_vec3();
        let mine = match (self.flies, goes) {
            (true, true) if !self.front => {
                Steer { aim: (to + Vec3::new(0.0, 2.6, 1.0)).normalize(), ahead: 1.0, burst: true, ..Default::default() }
            }
            (true, true) => Steer { aim: to.normalize(), ahead: 0.5, ..Default::default() },
            (true, false) => Steer { aim: Vec3::NEG_Z, ahead: 0.6, ..Default::default() },
            (false, true) => Steer { aim: to.normalize(), walk: to.with_y(0.0).normalize() * 0.9, ..Default::default() },
            (false, false) => Steer { aim: Vec3::NEG_Z, walk: Vec3::NEG_Z * slow, ..Default::default() },
        };
        let theirs = if self.flies {
            Steer { aim: if self.front && goes { -to.normalize() } else { way }, ahead: 0.5, ..Default::default() }
        } else {
            Steer { aim: way, walk: way * slow, ..Default::default() }
        };
        self.step(&[(ME, Command::Steer(mine)), (YOU, Command::Steer(theirs))]);
    }

    /// The first one holds the key until it has the other one.
    fn grabs(mut self) -> Self {
        self.step(&[(ME, Command::Hunt(true))]);
        for _ in 0..12 * 60 {
            if self.clinch(ME).is_some() {
                // From now on both only want to go ahead.
                self.steers(false, false);
                return self;
            }
            self.steers(false, true);
        }
        panic!("in the air {}, face to face {}: they never meet, and are {:.1} m apart", self.flies, self.front, self.apart());
    }

    /// So many seconds pass.
    fn waits(&mut self, seconds: f64) {
        (0..(seconds / TICK) as usize).for_each(|_| self.step(&[]));
    }

    fn reserve(&self, who: PlayerId) -> f32 {
        self.dragon(who).reserve
    }

    fn life(&self, who: PlayerId) -> f32 {
        self.dragon(who).fight.life
    }
}

fn grabbed(masses: [f32; 2], way: (bool, bool)) -> Pair {
    Pair::new(empty(), masses, way).grabs()
}

#[test]
fn dragons_of_all_sizes_grab_each_other_everywhere_and_nothing_jumps() {
    std::thread::scope(|scope| {
        for (masses, way) in SIZES.into_iter().flat_map(|masses| WAYS.map(|way| (masses, way))) {
            scope.spawn(move || {
                let mut pair = grabbed(masses, way);
                let what = format!("{masses:.0?} kg, in the air {}, face to face {}", way.0, way.1);
                let side = if way.1 { Side::Front } else { Side::Back };
                let (mine, theirs) = (pair.clinch(ME).unwrap(), pair.clinch(YOU).expect("both know that"));
                assert!(mine.holds && !theirs.holds && mine.side == side && theirs.side == side, "{what}: {mine:?}");
                assert!(mine.with == pair.dragon(YOU).id && theirs.with == pair.dragon(ME).id, "{what}");
                let anatomies = masses.map(Anatomy::new);
                let mut worst = 0.0f32;
                for tick in 0..150 {
                    let old = pair.now.clone();
                    pair.step(&[]);
                    assert!(pair.clinch(ME).is_some(), "{what}: it slips away after {tick} ticks");
                    for (who, anatomy) in [ME, YOU].into_iter().zip(&anatomies) {
                        let (now, old) = (pair.dragon(who), old.of(who).unwrap());
                        let moved = (now.pose.position - old.pose.position).as_vec3() / TICK as f32;
                        worst = worst.max((moved - now.velocity).length().min((moved - old.velocity).length()));
                        let turned = now.pose.turn.angle_between(old.pose.turn) / TICK as f32 * anatomy.size.sqrt();
                        assert!(turned < 12.0, "{what}: it turns with {turned:.0} rad/s");
                        // Neither heads nor tails go into the ground.
                        let places = now.pose.places(anatomy);
                        for bump in anatomy.bumps.iter().filter(|_| tick > 30) {
                            let at = now.pose.position + places.point(bump.body, bump.at).as_dvec3();
                            let deep = f64::from(land().island.height(at.x, at.z) + bump.radius) - at.y;
                            assert!(deep < 0.2 * f64::from(anatomy.size), "{what}: body {} is {deep:.2} m in the ground", bump.body);
                        }
                    }
                    let near = 4.5 * 0.5 * (anatomies[0].size + anatomies[1].size) + 1.0;
                    assert!(tick < 60 || pair.apart() < near, "{what}: they are {:.1} m apart", pair.apart());
                }
                println!("{what}: at most {worst:.1} m/s beside its own speed");
                assert!(worst < 14.0, "{what}: it jumps with {worst:.0} m/s");
            });
        }
    });
}

#[test]
fn hanging_on_a_back_costs_strength_and_biting_from_there_costs_nothing() {
    for flies in [true, false] {
        let spent = [false, true].map(|bites| {
            let mut pair = grabbed([ADULT; 2], (flies, false));
            let (before, theirs) = (pair.reserve(ME), pair.life(YOU));
            // The other one tries to bite back all the time, and can't.
            pair.step(&[(ME, Command::Bite(bites)), (YOU, Command::Bite(true))]);
            pair.waits(3.0);
            assert!(pair.clinch(ME).is_some_and(|clinch| clinch.side == Side::Back));
            assert_eq!(pair.life(ME), 1.0, "nobody reaches its own back");
            let harm = theirs - pair.life(YOU);
            println!("in the air {flies}, bites {bites}: harm {harm:.2}, strength {:.2}", before - pair.reserve(ME));
            assert!(if bites { harm > 0.15 } else { harm == 0.0 }, "{harm}");
            before - pair.reserve(ME)
        });
        assert!((0.3..0.5).contains(&spent[0]), "{spent:?}");
        assert!((spent[0] - spent[1]).abs() < 1e-3, "bites are free: {spent:?}");
    }
}

#[test]
fn the_bigger_one_needs_less_strength_to_hold_on() {
    for flies in [true, false] {
        // From a small one on a big one to a big one on a small one.
        let pairs = [[0.2 * ADULT, ADULT], [0.5 * ADULT, ADULT], [ADULT, ADULT], [ADULT, 0.5 * ADULT], [ADULT, HATCHLING]];
        let costs = pairs.map(|masses| {
            let mut pair = grabbed(masses, (flies, false));
            let before = pair.reserve(ME);
            pair.waits(1.5);
            assert!(pair.clinch(ME).is_some(), "{masses:?}");
            (before - pair.reserve(ME)) / 1.5
        });
        println!("in the air {flies}: {costs:.3?} of its strength in a second");
        assert!(costs.windows(2).all(|pair| pair[1] < 0.85 * pair[0]), "{costs:?}");
        assert!(costs[0] > 4.0 * costs[4], "{costs:?}");
    }
}

#[test]
fn whoever_throws_itself_aside_costs_the_rider_strength_and_a_big_rider_less() {
    let costs = [[0.5 * ADULT, ADULT], [ADULT; 2], [ADULT, HATCHLING]].map(|masses| {
        let [quiet, wild] = [false, true].map(|snaps| {
            let mut pair = grabbed(masses, (true, false));
            pair.waits(0.5);
            let before = pair.reserve(ME);
            if snaps {
                pair.step(&[(YOU, Command::Snap(Vec3::X))]);
            }
            pair.waits(0.5);
            let clinch = pair.clinch(YOU);
            assert!(clinch.is_some_and(|clinch| clinch.jerks == u32::from(snaps)), "{masses:?}, {snaps}: {clinch:?}");
            before - pair.reserve(ME)
        });
        wild - quiet
    });
    println!("{costs:.3?}");
    assert!(costs[0] > 1.3 * costs[1] && costs[1] > 1.3 * costs[2] && costs[2] > 0.03, "{costs:?}");
}

#[test]
fn face_to_face_both_bite_and_tear_themselves_free() {
    for flies in [true, false] {
        let mut pair = grabbed([ADULT; 2], (flies, true));
        let before = pair.reserve(ME);
        pair.step(&[(ME, Command::Bite(true)), (YOU, Command::Bite(true))]);
        pair.waits(2.5);
        assert!(pair.clinch(ME).is_some() && pair.life(ME) < 1.0 && pair.life(YOU) < 1.0, "both bite");
        assert!(pair.reserve(ME) > before - 0.1, "this doesn't drain it");
        let mut snaps = 0;
        while pair.clinch(YOU).is_some() {
            pair.step(&[(YOU, Command::Snap(Vec3::X))]);
            pair.waits(1.0);
            snaps += 1;
            assert!(snaps < 5, "it never gets free");
        }
        println!("in the air {flies}: free after {snaps} tries");
        assert!(pair.clinch(ME).is_none());
        pair.waits(1.0);
        assert!(pair.clinch(ME).is_none(), "the same press doesn't take hold again");
        assert!(pair.apart() > 5.0, "{}", pair.apart());
    }
}

/// From a back, claws do a lot of harm, cost a lot of strength, and end the hold. The other one is hurt, bleeds and flies on.
#[test]
fn a_rake_hurts_a_lot_and_ends_the_hold() {
    let effects = Definitions::read(&assets().join("data")).unwrap().effects;
    // What a wound still takes, if nobody rests.
    let bleeds = |dragon: &Dragon| -> f32 {
        let of = |one: &protocol::Effect| {
            let effect = &effects[one.which as usize];
            let each_second: f32 = effect.over_time.iter().map(|flow| flow.each_second).sum();
            -each_second / 100.0 * effect.lasts_seconds * one.power.min(effect.at_most.unwrap_or(f32::MAX))
        };
        dragon.effects.iter().map(of).sum()
    };
    let bleeds = &bleeds;
    std::thread::scope(|scope| {
        for (masses, flies) in SIZES.into_iter().flat_map(|masses| [(masses, true), (masses, false)]) {
            scope.spawn(move || {
                let mut pair = grabbed(masses, (flies, false));
                pair.waits(0.5);
                let (life, strength) = (pair.life(YOU), pair.reserve(ME));
                let costs = pair.dragon(ME).fight.claws.costs;
                // Whoever carries it can't use its own claws. One press is enough, and the key for the hold may go up.
                pair.step(&[(ME, Command::Swipe(true)), (YOU, Command::Swipe(true))]);
                pair.step(&[(ME, Command::Swipe(false)), (ME, Command::Hunt(false))]);
                assert!((strength - pair.reserve(ME) - costs).abs() < 0.02, "{masses:?}: it costs {}", strength - pair.reserve(ME));
                let mut ticks = 0;
                while pair.clinch(ME).is_some() {
                    pair.step(&[]);
                    assert!(pair.dragon(YOU).fight.claws.bite == Bite::Rest, "{masses:?}: it can't reach its own back");
                    ticks += 1;
                    assert!(ticks < 90, "{masses:?}: it never lands");
                }
                let wound = bleeds(pair.dragon(YOU));
                let harm = life - pair.life(YOU) + wound;
                let what = format!("{masses:.0?} kg, in the air {flies}");
                println!("{what}: harm {harm:.2}, {wound:.2} of it from bleeding, after {:.2} s", f64::from(ticks) * TICK);
                let blow = pair.dragon(YOU).fight.blow.expect("it landed");
                assert!(blow.scratch.is_some_and(|scratch| scratch.both) && blow.by == pair.dragon(ME).id, "{what}: {blow:?}");
                assert!(wound > 0.03 && harm > 0.12 && (masses != [ADULT; 2] || (0.3..0.4).contains(&harm)), "{what}: {harm}");
                let near = pair.apart();
                pair.waits(1.0);
                assert!(pair.clinch(ME).is_none() && pair.clinch(YOU).is_none() && pair.life(ME) == 1.0, "{what}");
                assert!(pair.apart() > near + 1.0, "{what}: it gets away, from {near:.1} to {:.1} m", pair.apart());
            });
        }
    });
}

/// Whoever waits too long has no strength left for it, and whoever is thrown off before the claws come down has lost it.
#[test]
fn a_rake_can_come_too_late() {
    let mut pair = grabbed([ADULT; 2], (true, false));
    while pair.clinch(ME).is_some() && pair.reserve(ME) >= pair.dragon(ME).fight.claws.costs {
        pair.step(&[]);
    }
    let life = pair.life(YOU);
    pair.step(&[(ME, Command::Swipe(true))]);
    while pair.clinch(ME).is_some() {
        pair.step(&[]);
        assert!(pair.dragon(ME).fight.claws.bite == Bite::Rest, "it has too little strength");
    }
    assert_eq!(pair.life(YOU), life);

    let mut pair = grabbed([ADULT; 2], (true, false));
    while pair.reserve(ME) > pair.dragon(ME).fight.claws.costs + 0.03 {
        pair.step(&[]);
    }
    let life = pair.life(YOU);
    pair.step(&[(ME, Command::Swipe(true)), (YOU, Command::Snap(Vec3::X))]);
    pair.waits(1.5);
    assert!(pair.clinch(ME).is_none() && pair.life(YOU) == life, "it is thrown off: {:?}", pair.clinch(ME));
}

#[test]
fn letting_go_of_the_key_lets_go_of_the_other_one() {
    for way in WAYS {
        let mut pair = grabbed([ADULT; 2], way);
        pair.waits(1.0);
        pair.step(&[(ME, Command::Hunt(false))]);
        assert!(pair.clinch(ME).is_none() && pair.clinch(YOU).is_none(), "{way:?}");
        // It can't take hold again at once.
        pair.step(&[(ME, Command::Hunt(true))]);
        for _ in 0..120 {
            pair.step(&[]);
            assert!(pair.clinch(ME).is_none(), "{way:?}");
        }
        assert!(way.0 || pair.dragon(ME).pose.mode == Mode::Ground, "{way:?}");
    }
}

#[test]
fn whoever_has_no_strength_left_can_not_hold_on() {
    let mut pair = grabbed([0.2 * ADULT, ADULT], (true, false));
    let mut seconds = 0.0;
    while pair.clinch(ME).is_some() {
        pair.waits(0.1);
        seconds += 0.1;
        assert!(seconds < 10.0);
    }
    println!("after {seconds:.1} s");
    assert!(pair.reserve(ME) < 0.1 && seconds > 1.5);
    pair.step(&[(ME, Command::Hunt(false))]);
    pair.step(&[(ME, Command::Hunt(true))]);
    pair.waits(0.5);
    assert!(pair.clinch(ME).is_none(), "it is too tired for the next one");
}

#[test]
fn two_that_fall_into_the_ground_together_part() {
    let mut pair = grabbed([ADULT; 2], (true, true));
    let mut seconds = 0.0;
    while pair.clinch(ME).is_some() {
        pair.waits(TICK * 2.0);
        seconds += TICK * 2.0;
        let lowest = [ME, YOU].map(|who| {
            let at = pair.dragon(who).pose.position;
            at.y - f64::from(land().island.height(at.x, at.z))
        });
        assert!(lowest.into_iter().all(|high| high > 0.0), "they are in the ground after {seconds:.1} s: {lowest:?}");
        assert!(seconds < 8.0, "nothing ends that");
    }
}

/// A hold goes on after a save as if nothing had happened, and is the same on one thread and on many.
#[test]
fn a_hold_can_be_saved() {
    std::thread::scope(|scope| {
        for way in WAYS {
            scope.spawn(move || {
                let mut pair = grabbed([ADULT, 0.5 * ADULT], way);
                let mut single = Pair::new(empty().alone(), [ADULT, 0.5 * ADULT], way).grabs();
                pair.waits(0.7);
                single.waits(0.7);
                assert!(pair.now == single.now, "{way:?}: one thread makes another world");
                let save = Save::from_bytes(&pair.sim.save().to_bytes()).unwrap();
                let mut copy = Pair { sim: empty(), now: Snapshot::default(), ..single };
                copy.sim.load(&save);
                for tick in 0..240 {
                    let orders = match tick {
                        10 => vec![(ME, Command::Bite(true)), (YOU, Command::Snap(Vec3::X))],
                        90 => vec![(ME, Command::Swipe(true))],
                        150 => vec![(ME, Command::Hunt(false))],
                        _ => vec![],
                    };
                    pair.step(&orders);
                    copy.step(&orders);
                    assert!(pair.now == copy.now, "{way:?}: the save goes on in another way at tick {tick}");
                }
            });
        }
    });
}

/// How long a tick takes with 128 dragons in one place, while none of them, or all of them, want to grab somebody. Run it
/// with `--ignored --nocapture`.
#[test]
#[ignore]
fn cost_of_a_crowd() {
    let middle = land().island.place("meadow").unwrap() + DVec3::Y * 140.0;
    for (what, looks, grabs) in [("nobody looks for others", false, false), ("nobody grabs", true, false), ("all grab", true, true)] {
        let mut numbers = Definitions::read(&assets().join("data")).unwrap();
        numbers.regions.clear();
        numbers.new_dragon.new_mass = ADULT;
        if !looks {
            let grappling = &mut numbers.grappling;
            (grappling.grab_shows, grappling.grab_reach, grappling.grab_leap) = (-100.0, 0.0, 0.0);
        }
        let mind = Mind::load(assets().join("data/flight.mind")).unwrap();
        let mut sim = Simulation::new(land(), Reflexes(Arc::new(mind)), numbers);
        let all = |command: &dyn Fn(u32) -> Command| -> Vec<Order> {
            (0..128).map(|i| Order { player: PlayerId(i + 1), command: command(i) }).collect()
        };
        sim.step(&all(&|_| Command::Join));
        sim.step(&all(&|i| {
            let (x, y, z) = (i % 6, i / 36, i / 6 % 6);
            Command::Move(middle + DVec3::new(f64::from(x) * 12.0, f64::from(y) * 12.0, f64::from(z) * 12.0) - DVec3::splat(30.0))
        }));
        let (mut each, mut holds, mut bytes) = (Vec::new(), 0, 0);
        for tick in 0..480u32 {
            // They fly in circles, all of them another one.
            let orders = all(&|i| {
                let round = tick as f32 * 0.012 + i as f32 * 0.4;
                Command::Steer(Steer { aim: Vec3::new(round.sin(), 0.0, round.cos()), ahead: 0.6, ..Default::default() })
            });
            sim.step(&orders);
            // Whoever has let go opens its claws again.
            sim.step(&all(&|i| Command::Hunt(grabs && !(tick + i).is_multiple_of(60))));
            let start = std::time::Instant::now();
            sim.step(&[]);
            each.push(start.elapsed().as_secs_f64() * 1e3);
            let now = sim.snapshot();
            holds += now.dragons.iter().filter(|dragon| dragon.fight.clinch.is_some_and(|clinch| clinch.holds)).count();
            bytes = bytes.max(now.dragons.iter().map(|dragon| postcard::to_stdvec(&dragon.fight).unwrap().len()).max().unwrap());
        }
        let holds = holds as f64 / each.len() as f64;
        each.sort_by(f64::total_cmp);
        let (middle, slow) = (each[each.len() / 2], each[each.len() * 99 / 100]);
        println!("{what}: {middle:.2} ms, slowest hundredth {slow:.2} ms, {holds:.0} pairs, a fight has at most {bytes} bytes");
    }
}
