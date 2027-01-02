//! Dragons that bite, throw themselves aside and are bitten, over a plain.

use dragon_core::glam::{DVec3, Quat, Vec3, Vec3A};
use flight::anatomy::{ADULT, CHEST, HATCHLING, SKULL, TAIL};
use flight::pilot::unit;
use flight::strike::REACHES;
use flight::{Anatomy, Around, Dragon, Floor, Intent, Mark, Mode, Poses, Steer, Swipe, Throw};

const NORTH: Vec3 = Vec3::NEG_Z;
const DT: f32 = 1.0 / 60.0;
/// Dragons of all ages, as shares of the weight of an adult.
const SHARES: [f32; 4] = [HATCHLING / ADULT, 0.2, 0.5, 1.0];

/// A level plain.
struct Plain;

impl Around for Plain {
    fn floor(&self, _: DVec3) -> Floor {
        Floor { height: 0.0, up: Vec3::Y }
    }
}

struct Trial {
    biting: defs::Biting,
    poses: Poses,
    anatomy: Anatomy,
    dragon: Dragon,
    /// The fastest joint and the fastest turn of the body, in radians in the pace of the dragon.
    quick: f32,
    turns: f32,
}

impl Trial {
    fn new(share: f32, high: Option<f32>) -> Self {
        let numbers = defs::Definitions::read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"))).unwrap();
        let (biting, poses) = (numbers.biting.clone(), Poses::new(&numbers));
        let anatomy = Anatomy::new(share * ADULT);
        let dragon = match high {
            Some(high) => Dragon::flying(DVec3::Y * f64::from(high), NORTH * (7.0 * unit(&anatomy)), Quat::IDENTITY),
            None => Dragon::standing(&anatomy, DVec3::ZERO, NORTH),
        };
        let mut trial = Self { biting, poses, anatomy, dragon, quick: 0.0, turns: 0.0 };
        trial.go(3.0, &Intent::default());
        (trial.quick, trial.turns) = (0.0, 0.0);
        trial
    }

    fn tick(&mut self, intent: &Intent) {
        let steer = Steer { aim: NORTH, ahead: if self.dragon.mode == Mode::Air { 1.0 } else { 0.0 }, ..Default::default() };
        let before = self.dragon.pose();
        let goal = steer.goal(&self.dragon, &self.anatomy, &self.poses.feel);
        self.dragon.fights(&self.biting, &self.poses.dodging, &self.anatomy, intent);
        self.dragon.soar(&self.anatomy, &self.poses, &Plain, &goal);
        let now = self.dragon.pose();
        let each = self.anatomy.pace / DT;
        self.turns = self.turns.max(before.turn.angle_between(now.turn) * each);
        for (a, b) in before.angles.iter().zip(&now.angles) {
            assert!(b.is_finite());
            self.quick = self.quick.max((a - b).abs() * each);
        }
    }

    /// `long` is in units of its pace.
    fn paces(&mut self, long: f32, intent: &Intent) {
        for _ in 0..(long * self.anatomy.pace / DT).round() as usize {
            self.tick(intent);
        }
    }

    fn go(&mut self, seconds: f32, intent: &Intent) {
        self.paces(seconds / self.anatomy.pace, intent);
    }
}

/// Seconds from one bite to the next.
const AGAIN: f32 = 1.4;

/// The jaws go where the player aims, and to somebody who is close to that.
#[test]
fn a_bite_goes_where_it_should() {
    for share in SHARES {
        for (high, off, helps) in [
            (Some(200.0), Vec3::new(0.0, 0.0, -2.7), false),
            (Some(200.0), Vec3::new(0.6, -0.5, -2.5), true),
            (Some(200.0), Vec3::new(-1.6, 0.2, -2.1), true),
            (None, Vec3::new(0.0, -0.4, -2.7), true),
        ] {
            let mut trial = Trial::new(share, high);
            let size = trial.anatomy.size;
            let mut nearest = f32::MAX;
            let mut opened = 0.0f32;
            let mut bite = |trial: &mut Trial, bite: bool, long: f32| {
                for _ in 0..(long * trial.anatomy.pace / DT).round() as usize {
                    // Somebody who flies along.
                    let at = trial.dragon.throat(&trial.anatomy) + (off * size).as_dvec3();
                    let mark = helps.then_some(Mark { at, velocity: trial.dragon.velocity });
                    let aim = if helps { Vec3::new(0.6 * off.x, 0.6 * off.y, off.z) } else { off };
                    trial.tick(&Intent { bite, again: AGAIN, aim, mark, ..Default::default() });
                    let at = trial.dragon.throat(&trial.anatomy) + (off * size).as_dvec3();
                    nearest = nearest.min((trial.dragon.jaws(&trial.anatomy) - at).as_vec3().length() / size);
                    opened = opened.max(trial.dragon.pose().gape);
                }
            };
            // One short press is enough.
            let both = trial.biting.winds_up + trial.biting.lunges;
            bite(&mut trial, true, 0.1);
            assert!(trial.dragon.fight.winds());
            bite(&mut trial, false, both + 0.3);
            println!("{share:.2} to {off}: {nearest:.2} sizes away, joints {:.1}, mouth {opened:.2}", trial.quick);
            assert!(nearest < 0.45, "{share} of an adult misses {off} by {nearest:.2} sizes");
            assert!(opened > 0.8 && trial.quick < 9.0, "{opened} {}", trial.quick);
            trial.paces(6.0, &Intent::default());
            assert!(trial.dragon.pose().gape < 0.05 && !trial.dragon.fight.winds() && !trial.dragon.fight.lunges());
        }
    }
}

/// A dodge throws it aside at once, turns it over, costs strength, and can't be done again right away. After that it flies on
/// as if nothing had happened, only somewhere else.
#[test]
fn a_dodge_throws_it_aside_and_leaves_its_path_alone() {
    for share in SHARES {
        for (i, way) in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z].into_iter().enumerate() {
            let mut trial = Trial::new(share, Some(300.0));
            let size = trial.anatomy.size;
            let mut calm = Trial::new(share, Some(300.0));
            let strength = trial.dragon.reserve;
            let snap = Intent { snap: Some(way), ..Default::default() };
            let far = |trial: &Trial, calm: &Trial| (trial.dragon.position - calm.dragon.position).as_vec3() / size;
            // The key stays down, which does nothing more.
            let (mut soon, mut over, mut closed) = (0.0, 1.0f32, 1.0f32);
            for tick in 0..(2.6 * trial.anatomy.pace / DT) as usize {
                trial.tick(&snap);
                calm.tick(&Intent::default());
                assert!(!trial.dragon.fight.snaps() && (tick > 0 || trial.dragon.reserve < strength - 0.04));
                if tick as f32 * DT < 0.5 * trial.anatomy.pace {
                    soon = far(&trial, &calm).dot(way);
                }
                let pose = trial.dragon.pose();
                over = over.min((pose.turn * Vec3::Y).y);
                closed = closed.min(pose.open[0].max(pose.open[1]));
            }
            let rules = &trial.poses.dodging;
            let reach = [rules.dodge_aside, rules.dodge_aside, rules.dodge_up, rules.dodge_down, rules.dodge_back][i];
            let gone = far(&trial, &calm);
            println!(
                "{share:.2} {way}: {soon:.2} sizes at first and {gone:.2} in all, back at {over:.2}, wings {closed:.2}, joints {:.1}, body {:.1}",
                trial.quick, trial.turns
            );
            // The beat of its wings is another one after that, so it isn't quite as high.
            assert!((gone.dot(way) - reach).abs() < 0.4 && (gone - way * gone.dot(way)).length() < 0.6, "{gone}");
            assert!(soon > 0.3 * reach, "it only gets away slowly: {soon}");
            assert!(trial.quick < 9.0 && trial.turns < 10.0, "{} {}", trial.quick, trial.turns);
            // To a side it turns over, with closed wings.
            let side = way.x != 0.0;
            assert!((over < -0.95) == side && (side || over > 0.7) && (!(side || way.y < 0.0) || closed < 0.45), "{over} {closed}");
            trial.paces(1.5, &Intent::default());
            calm.paces(1.5, &Intent::default());
            let [now, usual] = [&trial, &calm].map(|trial| (trial.dragon.velocity, trial.dragon.pose().turn));
            let off = (now.0 - usual.0).length() / unit(&trial.anatomy);
            assert!(
                trial.dragon.fight.snaps() && off < 0.4 && now.1.angle_between(usual.1) < 0.15,
                "{off} {}",
                now.1.angle_between(usual.1)
            );
        }
    }
}

/// Whoever dodges into a cliff hits it as hard as it flies, and doesn't end up inside of it.
#[test]
fn a_dodge_stops_at_a_cliff() {
    /// A plain that ends at a cliff in the east, so many metres away.
    struct Cliff(f64);
    impl Around for Cliff {
        fn floor(&self, _: DVec3) -> Floor {
            Floor { height: 0.0, up: Vec3::Y }
        }
        fn wall(&self, p: DVec3) -> Option<(f32, Vec3)> {
            Some(((self.0 - p.x) as f32, Vec3::NEG_X))
        }
    }
    for share in SHARES {
        for (tucked, far) in [(true, 3.0), (false, 12.0)] {
            let mut trial = Trial::new(share, Some(300.0));
            let cliff = Cliff(trial.dragon.position.x + f64::from(far * trial.anatomy.size));
            let steer = Steer { aim: NORTH, ahead: 1.0, ..Default::default() };
            let (mut hit, mut deepest) = (0.0f32, f64::MIN);
            for tick in 0..90 {
                let goal = steer.goal(&trial.dragon, &trial.anatomy, &trial.poses.feel);
                let snap = Intent { snap: (tick == 0).then_some(Vec3::X), ..Default::default() };
                trial.dragon.fights(&trial.biting, &trial.poses.dodging, &trial.anatomy, &snap);
                trial.dragon.soar(&trial.anatomy, &trial.poses, &cliff, &goal);
                // What its limbs do after that while it tumbles is something else.
                hit = hit.max(trial.dragon.crash.blow);
                deepest = deepest.max(trial.dragon.position.x);
                assert!(trial.dragon.position.is_finite() && trial.dragon.velocity.length() < 40.0 * unit(&trial.anatomy));
            }
            println!("{share:.2}, {far} sizes away: it hits with {hit:.1}");
            assert!(deepest < cliff.0 && (hit > 2.0) == tucked, "{hit} {deepest}");
        }
    }
}

/// Jaws miss somebody who throws itself aside at the right moment, and only then.
#[test]
fn a_snap_slips_away_for_a_moment() {
    for share in SHARES {
        let mut trial = Trial::new(share, Some(300.0));
        assert!(!trial.dragon.fight.slips(&trial.poses.dodging, &trial.anatomy));
        trial.tick(&Intent { snap: Some(Vec3::X), ..Default::default() });
        trial.paces(trial.poses.dodging.dodge_safe - 0.15, &Intent::default());
        assert!(trial.dragon.fight.slips(&trial.poses.dodging, &trial.anatomy));
        trial.paces(0.3, &Intent::default());
        assert!(!trial.dragon.fight.slips(&trial.poses.dodging, &trial.anatomy) && !trial.dragon.fight.snaps());
    }
}

/// Whoever is bitten flinches, but flies on exactly as before.
/// The build refuses such numbers, but the tune panel can set them one after the other.
#[test]
fn whoever_has_not_dodged_can_be_bitten_whatever_the_numbers_are() {
    let mut trial = Trial::new(1.0, Some(500.0));
    trial.poses.dodging.dodge_safe = 2.0 * trial.poses.dodging.dodge_again;
    assert!(!trial.dragon.fight.slips(&trial.poses.dodging, &trial.anatomy));
}

#[test]
fn a_bite_never_changes_where_somebody_flies() {
    for share in SHARES {
        for body in [SKULL, CHEST, TAIL + 5] {
            let (mut trial, mut calm) = (Trial::new(share, Some(300.0)), Trial::new(share, Some(300.0)));
            let places = trial.dragon.places(&trial.anatomy);
            let at = places.at[body] + Vec3A::Y * (0.2 * trial.anatomy.size);
            trial.dragon.flinch(&trial.anatomy, &places, body, at, Vec3A::new(0.8, -0.6, 0.0));
            let mut most = 0.0f32;
            for _ in 0..60 {
                trial.tick(&Intent::default());
                calm.tick(&Intent::default());
                let [now, usual] = [&trial, &calm].map(|trial| trial.dragon.pose().angles);
                let bent = now.iter().zip(&usual).map(|(a, b)| (a - b).abs());
                most = bent.fold(most, f32::max);
            }
            let off = (trial.dragon.position - calm.dragon.position).length() as f32 / trial.anatomy.size;
            println!("{share:.2}, body {body}: bends by {most:.2}, {off:.3} sizes off its way, joints {:.1}", trial.quick);
            assert!(most > if body == CHEST { 0.02 } else { 0.08 } && trial.quick < 9.0, "{most} {}", trial.quick);
            assert!(off < 0.05, "{off}");
        }
    }
}

/// Whoever keeps the key down bites again and again, but no faster than the rules allow.
#[test]
fn jaws_need_time_between_two_bites() {
    let mut trial = Trial::new(1.0, Some(200.0));
    let hold = Intent { bite: true, again: AGAIN, aim: NORTH, ..Default::default() };
    let (mut begun, mut before) = (Vec::new(), false);
    for tick in 0..60 * 6 {
        trial.tick(&hold);
        let winds = trial.dragon.fight.winds();
        if winds && !before {
            begun.push(tick as f32 * DT);
        }
        before = winds;
    }
    println!("bites at {begun:.2?} s");
    assert!(begun.len() == 5 && begun.windows(2).all(|two| (AGAIN..AGAIN + 0.1).contains(&(two[1] - two[0]))));
    assert!((0.0..=1.0).contains(&trial.dragon.fight.ready(AGAIN)));
    trial.paces(6.0, &Intent::default());
    assert!(trial.dragon.fight.ready(AGAIN) == 1.0 && !trial.dragon.fight.winds());
    const { assert!(REACHES < 3.25) };
}

/// How a full ball grows and goes to some place.
fn throw(way: Vec3) -> Option<Throw> {
    Some(Throw { way, charges: 1.0, least: 0.4, again: AGAIN, winds: 0.62, throws: 0.30, fades: 0.4, aside: 1.75 })
}

/// The head draws back while the ball grows. When its player lets go, it leaves while the head darts to where it goes.
#[test]
fn a_ball_of_fire_leaves_jaws_that_dart_forward() {
    for share in SHARES {
        for (high, way) in [
            (Some(200.0), NORTH),
            (Some(200.0), Vec3::new(0.7, -0.3, -0.7)),
            (Some(200.0), Vec3::new(-1.0, 0.4, 0.3)),
            (None, Vec3::new(0.2, 0.1, -1.0)),
            (None, Vec3::new(0.0, -0.5, -1.0)),
        ] {
            let mut trial = Trial::new(share, high);
            let (size, pace) = (trial.anatomy.size, trial.anatomy.pace);
            let out = |trial: &Trial| (trial.dragon.jaws(&trial.anatomy) - trial.dragon.throat(&trial.anatomy)).as_vec3();
            let (mut left, mut grown, mut before, mut coiled) = (Vec::new(), 0.0, out(&trial), f32::MAX);
            let (mut fast, held) = (0.0f32, 1.5);
            for tick in 0..((held + 2.0 * pace) / DT) as usize {
                trial.tick(&Intent { hurl: throw(way).filter(|_| (tick as f32) * DT < held), ..Default::default() });
                let (now, hurl) = (out(&trial), &trial.dragon.fight.hurl);
                let along = now.dot(hurl.way()) / size;
                if hurl.holds() {
                    assert!(hurl.grown() >= grown, "it only grows");
                    grown = hurl.grown();
                    coiled = coiled.min(along);
                    fast = fast.max((now - before).dot(hurl.way()) / DT / (size / pace));
                } else {
                    assert_eq!(hurl.grown(), 0.0);
                }
                if let Some(charge) = hurl.looses() {
                    assert_eq!(charge, 1.0);
                    left.push(((tick as f32 * DT - held) / pace, along, fast, trial.dragon.pose().gape));
                }
                before = now;
            }
            println!("{share:.2} to {way}: back at {coiled:.2}, then {left:.2?}, joints {:.1}", trial.quick);
            let [(when, along, fast, gape)] = left[..] else { panic!("{} balls", left.len()) };
            assert!((0.1..0.3).contains(&when), "after {when:.2} of its pace");
            assert!(along > coiled + 0.3 && fast > 3.0 && gape > 0.7, "{along:.2} {fast:.2} {gape:.2}");
            assert!(trial.dragon.fight.hurl.way().angle_between(trial.dragon.ahead()) < 1.9);
            assert!(trial.quick < 9.0, "{}", trial.quick);
            trial.paces(4.0, &Intent::default());
            assert!(trial.dragon.pose().gape < 0.05 && trial.dragon.fight.hurl.ready(AGAIN) == 1.0);
        }
    }
}

/// Whoever lets go too early throws nothing, and can begin anew at once. A bit later it is a small ball, and the longer
/// it grows the larger it is, until it is full. Then one can hold it.
#[test]
fn a_ball_has_to_grow_before_it_flies() {
    let full = [(0.05, None), (0.3, None), (0.45, Some(0.45)), (0.8, Some(0.8)), (1.0, Some(1.0)), (4.0, Some(1.0))];
    for share in SHARES {
        for (held, thrown) in full {
            let mut trial = Trial::new(share, Some(200.0));
            let (mut left, mut most) = (None, 0.0f32);
            for tick in 0..((held + 1.5) / DT) as usize {
                let last = trial.dragon.fight.hurl.grown();
                trial.tick(&Intent { hurl: throw(NORTH).filter(|_| (tick as f32) * DT < held), ..Default::default() });
                let hurl = &trial.dragon.fight.hurl;
                most = most.max(hurl.grown());
                if let Some(charge) = hurl.looses() {
                    assert!(left.replace(charge).is_none(), "it throws two");
                    assert_eq!(hurl.waits(), AGAIN);
                } else {
                    // It goes out softly.
                    assert!((hurl.grown() - last).abs() < 0.06, "from {last} to {}", hurl.grown());
                }
            }
            println!("{share:.2} for {held} s: {left:?}, at most {most:.2}");
            assert_eq!(left.is_some(), thrown.is_some(), "after {held} s");
            assert!(left.zip(thrown).is_none_or(|(is, should)| (is - should).abs() < 0.03));
            assert_eq!(trial.dragon.fight.hurl.grown(), 0.0);
            assert!(thrown.is_some() || trial.dragon.fight.hurl.waits() == 0.0);
            assert!(trial.quick < 9.0, "{}", trial.quick);
        }
    }
}

/// Bites and balls of fire take turns, and neither works under water.
#[test]
fn jaws_do_one_thing_at_a_time() {
    let mut trial = Trial::new(1.0, Some(200.0));
    let both = Intent { bite: true, again: AGAIN, aim: NORTH, ..Default::default() };
    let (mut bites, mut balls) = (0, 0);
    for tick in 0..60 * 10 {
        let before = trial.dragon.fight.lunges();
        // It charges for a second, and lets go for half of one.
        trial.tick(&Intent { hurl: throw(NORTH).filter(|_| tick % 90 < 60), ..both });
        let fight = &trial.dragon.fight;
        assert!(!(fight.hurl.holds() && (fight.winds() || fight.lunges())));
        bites += u32::from(fight.lunges() && !before);
        balls += u32::from(fight.hurl.looses().is_some());
    }
    println!("{bites} bites and {balls} balls");
    assert!(bites >= 2 && balls >= 2);
    trial.dragon.mode = Mode::Water;
    trial.dragon.fights(&trial.biting, &trial.poses.dodging, &trial.anatomy, &Intent { hurl: throw(NORTH), ..both });
    assert!(!trial.dragon.fight.hurl.holds() && trial.dragon.fight.hurl.grown() == 0.0);
}

/// Claws that cost a tenth of its strength each time.
fn swipe(mark: Option<Mark>) -> Option<Swipe> {
    Some(Swipe { again: 1.0, costs: 0.1, winds: 0.68, cuts: 0.50, mark })
}

/// Claws go through whoever is in reach, the paws take turns, and nothing about that is a jerk or changes the way it goes.
#[test]
fn a_swipe_goes_through_its_mark() {
    for share in SHARES {
        for (high, off) in [
            (Some(200.0), Vec3::new(0.0, 0.0, -1.7)),
            (Some(200.0), Vec3::new(0.8, 0.3, -1.4)),
            (Some(200.0), Vec3::new(-0.8, -0.5, -1.4)),
            (None, Vec3::new(0.0, -0.4, -1.7)),
        ] {
            let mut calm = Trial::new(share, high);
            let mut trial = Trial::new(share, high);
            let (size, reserve) = (trial.anatomy.size, trial.dragon.reserve);
            let mut paws = Vec::new();
            for _ in 0..2 {
                let mut nearest = f32::MAX;
                let mut caught = 0;
                for tick in 0..(4.0 * trial.anatomy.pace / DT) as usize {
                    let there = |dragon: &Dragon, anatomy: &Anatomy| dragon.throat(anatomy) + (off * size).as_dvec3();
                    let mark = Mark { at: there(&trial.dragon, &trial.anatomy), velocity: trial.dragon.velocity };
                    trial.tick(&Intent { swipe: swipe(Some(mark)).filter(|_| tick < 3), aim: off, ..Default::default() });
                    calm.tick(&Intent { aim: off, ..Default::default() });
                    if trial.dragon.fight.rake.catches(&trial.anatomy) {
                        let paw = trial.dragon.legs.feet[trial.dragon.fight.rake.paw()].at;
                        nearest = nearest.min((paw - there(&trial.dragon, &trial.anatomy)).as_vec3().length() / size);
                        caught += 1;
                    }
                }
                paws.push(trial.dragon.fight.rake.paw());
                assert!(caught >= 2 && nearest < 0.75, "{share} of an adult misses {off} by {nearest:.2} sizes in {caught} ticks");
                println!("{share:.2} to {off}: {nearest:.2} sizes away for {caught} ticks, joints {:.1}", trial.quick);
            }
            assert!(paws[0] != paws[1], "the paws take turns");
            assert!(trial.quick < 9.0, "{}", trial.quick);
            assert!(!trial.dragon.fight.rake.winds(&trial.anatomy) && trial.dragon.fight.rake.ready(1.0) == 1.0);
            let off = (trial.dragon.position - calm.dragon.position).length() as f32 / size;
            println!("{share:.2}: {off:.3} sizes off its way");
            assert!(off < 0.35, "a swipe moves it by {off} sizes");
            assert!(reserve <= 1.0 && trial.dragon.reserve < calm.dragon.reserve, "it costs strength");
        }
    }
}

/// It takes strength to strike, and without enough of it nothing happens. Claws and jaws take turns.
#[test]
fn claws_need_strength_and_take_turns_with_jaws() {
    let mut trial = Trial::new(1.0, Some(200.0));
    trial.dragon.reserve = 0.0;
    trial.tick(&Intent { swipe: swipe(None), aim: NORTH, ..Default::default() });
    assert!(!trial.dragon.fight.rake.winds(&trial.anatomy) && trial.dragon.fight.rake.count() == 0);
    trial.dragon.reserve = 1.0;
    let mut before = trial.dragon.fight.bites();
    let (mut bites, from) = (0, trial.dragon.fight.rake.count());
    for _ in 0..60 * 10 {
        trial.tick(&Intent { bite: true, again: AGAIN, swipe: swipe(None), aim: NORTH, ..Default::default() });
        let fight = &trial.dragon.fight;
        let claws = fight.rake.winds(&trial.anatomy) || fight.rake.cuts(&trial.anatomy);
        assert!(!(claws && (fight.winds() || fight.lunges())), "both at once");
        bites += fight.bites() - before;
        before = fight.bites();
        trial.dragon.reserve = 1.0;
    }
    let swipes = trial.dragon.fight.rake.count() - from;
    println!("{bites} bites and {swipes} swipes");
    assert!(bites >= 3 && swipes >= 3);
    trial.dragon.mode = Mode::Water;
    trial.paces(4.0, &Intent::default());
    trial.dragon.mode = Mode::Water;
    trial.dragon.fights(
        &trial.biting,
        &trial.poses.dodging,
        &trial.anatomy,
        &Intent { swipe: swipe(None), aim: NORTH, ..Default::default() },
    );
    assert!(!trial.dragon.fight.rake.winds(&trial.anatomy), "not in water");
}
