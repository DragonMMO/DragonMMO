//! Dragons that bite, throw themselves aside and are bitten, over a plain.

use dragon_core::glam::{DVec3, Quat, Vec3, Vec3A};
use flight::anatomy::{ADULT, CHEST, HATCHLING, SKULL, TAIL};
use flight::pilot::unit;
use flight::strike::REACHES;
use flight::{Anatomy, Around, Dragon, Floor, Intent, Mark, Mode, Poses, Steer};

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
        let (biting, poses) = (numbers.biting, Poses::new(&numbers));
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

/// A snap throws it aside at once, costs strength, and can't be done again right away.
#[test]
fn a_snap_throws_it_aside() {
    for share in SHARES {
        for way in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
            let mut trial = Trial::new(share, Some(300.0));
            let size = trial.anatomy.size;
            let mut calm = Trial::new(share, Some(300.0));
            let strength = trial.dragon.reserve;
            let snap = Intent { snap: Some(way), ..Default::default() };
            trial.tick(&snap);
            assert!(!trial.dragon.fight.snaps());
            // The key stays down, which does nothing more.
            trial.paces(1.0, &snap);
            calm.tick(&Intent::default());
            calm.paces(1.0, &Intent::default());
            let far = (trial.dragon.position - calm.dragon.position).as_vec3().dot(way) / size;
            println!("{share:.2} {way}: {far:.2} sizes in its pace, joints {:.1}, body {:.1}", trial.quick, trial.turns);
            assert!(far > 0.5 * trial.poses.dodging.dodge_speed && far < 1.2 * trial.poses.dodging.dodge_speed, "{far}");
            assert!(trial.quick < 9.0 && trial.turns < 6.0, "{} {}", trial.quick, trial.turns);
            assert!(trial.dragon.reserve < strength - 0.04);
            trial.paces(9.0, &Intent::default());
            let off = trial.dragon.velocity - calm.dragon.velocity;
            assert!(trial.dragon.fight.snaps() && off.length() < 2.5 * unit(&trial.anatomy), "{off}");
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
