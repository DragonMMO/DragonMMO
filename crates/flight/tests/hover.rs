//! Whole dragons that stand in the air beside a cliff, where one of their wings has no room to beat.

use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::anatomy::{ADULT, HATCHLING};
use flight::pilot::unit;
use flight::{Anatomy, Around, Dragon, Floor, Mode, Poses, Steer};

const NORTH: Vec3 = Vec3::NEG_Z;
const DT: f32 = 1.0 / 60.0;
const SHARES: [f32; 4] = [HATCHLING / ADULT, 0.2, 0.5, 1.0];
const STILL: Steer = Steer { aim: NORTH, walk: Vec3::ZERO, ahead: 0.0, up: 0.0, burst: false };
/// How many sizes it is above the ground at first.
const HIGH: f32 = 200.0;

/// A plain with a wall in the east, on both sides, or a hill that rises to the east.
#[derive(Clone, Copy)]
enum Land {
    Wall,
    Cleft(f64),
    Hill(f64),
}

impl Around for Land {
    fn floor(&self, p: DVec3) -> Floor {
        let rock = |inside: bool| Floor { height: if inside { 5000.0 } else { 0.0 }, up: Vec3::Y };
        match *self {
            Self::Wall => rock(p.x > 0.0),
            Self::Cleft(wide) => rock(p.x > 0.0 || p.x < -wide),
            Self::Hill(slope) => Floor { height: p.x * slope, up: Vec3::new(-slope as f32, 1.0, 0.0).normalize() },
        }
    }
}

struct Trial {
    poses: Poses,
    anatomy: Anatomy,
    dragon: Dragon,
    land: Land,
}

impl Trial {
    /// So many sizes away from the wall, and so many above the ground.
    fn new(share: f32, land: Land, away: f32, high: f32) -> Self {
        let poses =
            Poses::new(&defs::Definitions::read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"))).unwrap());
        let anatomy = Anatomy::new(share * ADULT);
        let at = Vec3::new(-away, high, 0.0) * anatomy.size;
        Self { poses, dragon: Dragon::flying(at.as_dvec3(), Vec3::ZERO, Quat::IDENTITY), anatomy, land }
    }

    /// Goes on for so many seconds of a dragon of the size of the model. Gives how it moved, in sizes, and how fast it
    /// rises in the end, in units.
    fn go(&mut self, seconds: f32, steer: Steer) -> (Vec3, f32) {
        let from = self.dragon.position;
        let mut before = from;
        let ticks = (seconds * self.anatomy.size.sqrt() / DT) as usize;
        for tick in 0..ticks {
            // The last beats, because the body goes up and down with them.
            if tick == ticks * 2 / 3 {
                before = self.dragon.position;
            }
            let goal = steer.goal(&self.dragon, &self.anatomy, &self.poses.feel);
            self.dragon.soar(&self.anatomy, &self.poses, &self.land, &goal);
        }
        let time = (ticks - ticks * 2 / 3) as f32 * DT;
        let rises = (self.dragon.position.y - before.y) as f32 / time / unit(&self.anatomy);
        ((self.dragon.position - from).as_vec3() / self.anatomy.size, rises)
    }

    /// Degrees that it leans to its right.
    fn leans(&self) -> f32 {
        -(self.dragon.turn * Vec3::X).y.asin().to_degrees()
    }
}

fn looks(degrees: f32) -> Vec3 {
    Quat::from_rotation_y(-degrees.to_radians()) * NORTH
}

#[test]
fn one_wing_alone_does_not_hold_it_up() {
    for share in SHARES {
        for away in [2.0, 3.0, 4.0, 5.0, 6.0] {
            // The wall is at its right side, or at its left one.
            for turned in [0.0, 180.0] {
                for (key, steer) in
                    [("no key", STILL), ("up", Steer { up: 1.0, ..STILL }), ("up, hard", Steer { up: 1.0, burst: true, ..STILL })]
                {
                    let mut trial = Trial::new(share, Land::Wall, away, HIGH);
                    let steer = Steer { aim: looks(turned), ..steer };
                    trial.dragon.turn = Quat::from_rotation_y(-f32::to_radians(turned));
                    let (moved, rises) = trial.go(4.0, steer);
                    let what = format!("{:.0} kg, {away} away, looks {turned}, {key}", trial.anatomy.mass);
                    println!("{what}: {moved:.1}, {rises:.2} up, leans {:.0}", trial.leans());
                    assert!(moved.y < -15.0 && rises < -3.0, "{what}: it stays up, {moved:.1}, {rises:.2}");
                    // It drops, and nothing pushes it away from the wall or into it.
                    assert!(moved.with_y(0.0).length() < 0.6 && trial.dragon.mode == Mode::Air, "{what}: {moved:.1}");
                    // The other wing tips it over.
                    let towards = trial.leans() * if turned == 0.0 { 1.0 } else { -1.0 };
                    assert!((5.0..30.0).contains(&towards), "{what}: it leans {towards:.0} degrees to the wall");
                }
            }
        }
    }
}

#[test]
fn it_stays_up_where_both_wings_have_room() {
    for share in SHARES {
        let up = Steer { up: 1.0, ..STILL };
        for (what, land, away, high, steer) in [
            ("a wall far enough away", Land::Wall, 8.5, HIGH, up),
            ("a wall in front of it", Land::Wall, 5.0, HIGH, Steer { aim: looks(90.0), ..up }),
            ("a cleft along its wings", Land::Cleft(10.0), 5.0, HIGH, Steer { aim: looks(90.0), ..up }),
            ("low over a plain", Land::Hill(0.0), 0.0, 2.6, up),
            ("low over a hill", Land::Hill(0.5), 0.0, 3.5, up),
        ] {
            let mut trial = Trial::new(share, land, away, high);
            trial.dragon.turn = Quat::from_rotation_arc(NORTH, steer.aim);
            let (moved, rises) = trial.go(4.0, steer);
            println!("{:.0} kg, {what}: {moved:.1}, {rises:.2} up", trial.anatomy.mass);
            assert!(moved.y > 8.0 && rises > 1.5, "{:.0} kg, {what}: {moved:.1}, {rises:.2}", trial.anatomy.mass);
        }
        // And without a key it only sinks slowly there.
        let (_, rises) = Trial::new(share, Land::Wall, 8.5, HIGH).go(6.0, STILL);
        assert!((-0.7..-0.3).contains(&rises), "{share}: {rises:.2} up");
    }
}

#[test]
fn it_catches_itself_as_soon_as_it_flies_off_or_has_room_again() {
    for share in SHARES {
        for (what, seconds, least, steer) in [
            ("flies on along the wall", 3.0, -0.3, Steer { ahead: 1.0, ..STILL }),
            ("flies away from it", 3.0, -0.3, Steer { aim: looks(-90.0), ahead: 1.0, ..STILL }),
            // It glides there, and that sinks slowly.
            ("glides to the free side", 3.0, -0.6, Steer { walk: Vec3::NEG_X, ..STILL }),
            ("faces the wall and rises", 4.0, -0.3, Steer { aim: looks(90.0), up: 1.0, ..STILL }),
        ] {
            let mut trial = Trial::new(share, Land::Wall, 5.0, HIGH);
            let (fell, _) = trial.go(1.5, STILL);
            let (moved, rises) = trial.go(seconds, steer);
            println!("{:.0} kg {what}: fell {:.1}, then {moved:.1}, {rises:.2} up", trial.anatomy.mass, fell.y);
            assert!(fell.y < -4.0 && moved.y > -20.0 && rises > least, "{share}, {what}: {moved:.1}, {rises:.2}");
            assert!(trial.dragon.mode == Mode::Air && !trial.dragon.crash.tumbles());
        }
    }
}

#[test]
fn nobody_loses_hold_of_itself_after_a_drop_on_one_wing() {
    for share in SHARES {
        let mut trial = Trial::new(share, Land::Wall, 4.0, 40.0);
        let mut hardest = 0.0f32;
        while trial.dragon.mode == Mode::Air {
            trial.go(0.05, STILL);
            hardest = hardest.max(trial.dragon.hit / unit(&trial.anatomy));
            assert!(!trial.dragon.crash.tumbles() && trial.dragon.since < 60.0, "{share}: {hardest:.1}");
        }
        // Whoever wants to land there still does that softly.
        let mut trial = Trial::new(share, Land::Wall, 4.0, 8.0);
        let mut soft = 0.0f32;
        while trial.dragon.mode == Mode::Air {
            trial.go(0.05, Steer { up: -1.0, ..STILL });
            soft = soft.max(trial.dragon.hit / unit(&trial.anatomy));
            assert!(trial.dragon.since < 60.0);
        }
        println!("{:.0} kg comes down with {hardest:.1}, and lands with {soft:.1}", trial.anatomy.mass);
        assert!(soft < 2.0, "{share}: it lands with {soft:.1}");
    }
}
