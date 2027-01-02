//! Whole dragons that fly into things. Nothing keeps them from that, and nothing helps them.

use defs::Crashing;
use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::anatomy::{ADULT, BODIES, HATCHLING};
use flight::pilot::unit;
use flight::{Anatomy, Around, Dragon, Floor, Mode, Poses, Steer};

const NORTH: Vec3 = Vec3::NEG_Z;
const DT: f32 = 1.0 / 60.0;
const SHARES: [f32; 4] = [HATCHLING / ADULT, 0.2, 0.5, 1.0];

/// Nothing at all, a plain with nothing on it, with a cliff at the north, a slope, or a trunk. In sizes of the dragon.
#[derive(Clone, Copy)]
enum What {
    Air,
    Plain,
    Cliff,
    Slope,
    Trunk(f64),
}

struct Land(What, f64);

impl Around for Land {
    fn floor(&self, p: DVec3) -> Floor {
        match self.0 {
            // It is a little steeper than a wall can be on a map of heights.
            What::Cliff if p.z < 0.0 => {
                let high = (-p.z * 12.0).min(80.0 * self.1);
                let up = if high < 80.0 * self.1 { Vec3::new(0.0, 1.0, 12.0).normalize() } else { Vec3::Y };
                Floor { height: high, up }
            }
            What::Air => Floor { height: -1e4, up: Vec3::Y },
            What::Slope => Floor { height: -p.z * 0.5, up: Vec3::new(0.0, 1.0, 0.5).normalize() },
            _ => Floor { height: 0.0, up: Vec3::Y },
        }
    }

    fn wall(&self, p: DVec3) -> Option<(f32, Vec3)> {
        let What::Trunk(aside) = self.0 else { return None };
        let off = (p - DVec3::new(aside * self.1, p.y, 0.0)).as_vec3();
        let far = off.length() - 0.5;
        (far < 4.0).then(|| (far, off.normalize_or(Vec3::X)))
    }
}

/// What came of a flight into something. Speeds are in units, times in seconds of a dragon of the size of the model.
#[derive(Debug, Default)]
struct Came {
    hit: f32,
    blows: Vec<f32>,
    /// How long it had no hold of itself.
    limp: f32,
    /// How far it slid until it had itself in hand again, in sizes, and how far it fell.
    slid: f32,
    fell: f32,
    deepest: f32,
    /// The fastest that its trunk and its joints turned, in radians in its pace.
    turns: f32,
    bends: f32,
    mode: Mode,
    fast: f32,
}

fn poses() -> Poses {
    Poses::new(&defs::Definitions::read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"))).unwrap())
}

fn flies(share: f32, what: What, from: Vec3, fast: f32, way: Vec3, steer: impl Fn(&Dragon) -> Steer) -> (Came, Dragon) {
    flies_with(&poses(), share, what, from, fast, way, steer)
}

fn flies_with(poses: &Poses, share: f32, what: What, from: Vec3, fast: f32, way: Vec3, steer: impl Fn(&Dragon) -> Steer) -> (Came, Dragon) {
    let anatomy = Anatomy::new(share * ADULT);
    let (unit, size) = (unit(&anatomy), anatomy.size);
    let land = Land(what, f64::from(size));
    let yaw = (-way.x).atan2(-way.z);
    let mut dragon = Dragon::flying((from * size).as_dvec3(), way * (fast * unit), Quat::from_rotation_y(yaw));
    let mut came = Came::default();
    let (mut start, mut after) = (None, 0);
    for tick in 0..(40.0 * size.sqrt() / DT) as usize {
        let before = dragon.clone();
        let goal = steer(&dragon).goal(&dragon, &anatomy, &poses.feel);
        dragon.soar(&anatomy, poses, &land, &goal);
        let turned = before.turn.angle_between(dragon.turn) / DT * anatomy.pace;
        let bent = (0..BODIES).map(|i| (before.angles[i] - dragon.angles[i]).abs()).fold(0.0, f32::max) / DT * anatomy.pace;
        assert!(dragon.position.is_finite() && dragon.velocity.is_finite() && dragon.turn.is_finite());
        came.hit = came.hit.max(dragon.hit / unit);
        if dragon.crash.blow > 1.0 {
            came.blows.push(dragon.crash.blow);
        }
        (came.turns, came.bends) = (came.turns.max(turned), came.bends.max(bent));
        if start.is_none() && dragon.hit > 0.1 * unit {
            start = Some((tick, dragon.position));
        }
        let Some((_, at)) = start else { continue };
        if dragon.crash.tumbles() {
            came.limp += DT / size.sqrt();
            came.slid = (dragon.position - at).as_vec3().with_y(0.0).length() / size;
            came.fell = (at.y - dragon.position.y) as f32 / size;
        }
        // Its trunk never is in the land for long.
        let places = dragon.places(&anatomy);
        for bump in &anatomy.bumps[..2] {
            let p = dragon.position + places.point(bump.body, bump.at).as_dvec3();
            let floor = land.floor(p);
            let deep = (floor.height - p.y) as f32 * floor.up.y + bump.radius;
            let wall = land.wall(p).map_or(0.0, |(far, _)| bump.radius - far);
            came.deepest = came.deepest.max(deep.max(wall) / size);
        }
        after += 1;
        if after as f32 * DT > 9.0 * size.sqrt() {
            break;
        }
    }
    (came.mode, came.fast) = (dragon.mode, dragon.velocity.length() / unit);
    (came, dragon)
}

/// There, and after a crash level on.
fn ahead(way: Vec3) -> impl Fn(&Dragon) -> Steer {
    then(way, way.with_y(0.0).normalize())
}

/// There, and after a crash somewhere else.
fn then(way: Vec3, after: Vec3) -> impl Fn(&Dragon) -> Steer {
    let crashed = std::cell::Cell::new(false);
    move |dragon| {
        crashed.set(crashed.get() || dragon.crash.tumbles());
        let way = if crashed.get() { after } else { way };
        Steer { aim: way, ahead: 1.0, ..Default::default() }
    }
}

fn down(steep: f32) -> Vec3 {
    Quat::from_rotation_x(-steep.to_radians()) * NORTH
}

/// What holds for each flight into something: it never gets far into that or stuck in it, and nothing jumps.
fn sound(what: &str, came: &Came) {
    println!("{what}: {came:.2?}");
    assert!(came.hit > 0.1, "{what}: it hits nothing");
    // A dive is so fast that this is less than half a tick.
    assert!(came.deepest < 0.5, "{what}: {:.2} sizes deep in the land", came.deepest);
    assert!(came.turns < 6.0 && came.bends < 9.0, "{what}: turns with {:.1}, bends with {:.1}", came.turns, came.bends);
    assert!(came.limp < 3.0, "{what}: limp for {:.1} s", came.limp);
    assert!(came.mode == Mode::Ground || came.fast > 3.0, "{what}: {:?}, {:.1} fast in the end", came.mode, came.fast);
}

/// Whoever only looks somewhere gets there, whatever is on the way. Wings may fold, but the way is that of empty air.
#[test]
fn land_changes_nothing_until_it_touches_that() {
    for share in SHARES {
        let anatomy = Anatomy::new(share * ADULT);
        let poses =
            Poses::new(&defs::Definitions::read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"))).unwrap());
        let side = |turn: f32| Quat::from_rotation_y(turn) * NORTH;
        for (name, what, from, aim) in [
            ("down onto a plain", What::Plain, Vec3::Y * 14.0, down(8.0)),
            ("a dive", What::Plain, Vec3::Y * 40.0, down(60.0)),
            ("level over a plain", What::Plain, Vec3::Y * 2.2, NORTH),
            ("a sharp turn over a plain", What::Plain, Vec3::Y * 3.0, side(2.0)),
            ("into a cliff", What::Cliff, Vec3::new(0.0, 40.0, 40.0), NORTH),
            ("along a cliff", What::Cliff, Vec3::new(0.0, 40.0, 5.0), side(-1.5)),
            ("up a slope", What::Slope, Vec3::Y * 9.0, NORTH),
            ("past a trunk", What::Trunk(3.0), Vec3::new(0.0, 12.0, 30.0), NORTH),
            ("into a trunk", What::Trunk(0.0), Vec3::new(0.0, 12.0, 30.0), NORTH),
        ] {
            for (ahead, up) in [(1.0, 0.0), (0.0, 0.0), (1.0, 1.0)] {
                let size = f64::from(anatomy.size);
                let mut both = [What::Air, what].map(|what| {
                    let dragon = Dragon::flying((from * anatomy.size).as_dvec3(), NORTH * (8.0 * unit(&anatomy)), Quat::IDENTITY);
                    (Land(what, size), dragon)
                });
                // Wings that have less room beat less, so the body goes up and down less with them. That is all.
                let (mut sum, mut count) = (0.0, 0.0);
                for tick in 0..(12.0 * anatomy.size.sqrt() / DT) as usize {
                    for (land, dragon) in &mut both {
                        let goal = Steer { aim, ahead, up, ..Default::default() }.goal(dragon, &anatomy, &poses.feel);
                        dragon.soar(&anatomy, &poses, land, &goal);
                    }
                    let [(_, empty), (_, dragon)] = &both;
                    if dragon.touch.out != Vec3::ZERO || dragon.hit > 0.0 || dragon.mode != Mode::Air {
                        break;
                    }
                    let off = (dragon.position - empty.position).as_vec3() / anatomy.size;
                    let what = format!("{:.0} kg, {name}, {ahead} ahead, {up} up, {:.1} s", anatomy.mass, tick as f32 * DT);
                    assert!(off.length() < 0.3, "{what}: {off:.3} off");
                    (sum, count) = (sum + off.y, count + 1.0);
                }
                assert!(sum / count < 0.13, "{name}: {:.3} higher on average", sum / count);
            }
        }
    }
}

#[test]
fn it_slides_along_where_it_only_grazes_something() {
    for share in SHARES {
        for into in [5.0f32, 10.0] {
            let way = Quat::from_rotation_y((into - 90.0).to_radians()) * NORTH;
            let (came, _) = flies(share, What::Cliff, Vec3::new(0.0, 40.0, 6.0), 8.6, way, ahead(way));
            let what = format!("{:.0} kg, {into} degrees into a cliff", share * ADULT);
            sound(&what, &came);
            assert!(came.limp == 0.0 && came.mode == Mode::Air && came.fast > 4.0, "{what}: it doesn't fly on");
        }
    }
}

#[test]
fn a_crash_takes_its_hold_away_for_a_moment() {
    let tumbles = poses().tumbles;
    for share in SHARES {
        let crashes = |what: String, (came, _): (Came, Dragon)| {
            let what = format!("{:.0} kg, {what}", share * ADULT);
            sound(&what, &came);
            assert!(came.limp > 0.4, "{what}: limp for {:.2} s", came.limp);
            assert!((1..6).contains(&came.blows.len()) && came.blows[0] > tumbles, "{what}: {:?}", came.blows);
            came
        };
        for steep in [45.0f32, 53.0, 70.0] {
            let way = down(steep);
            let came = crashes(
                format!("{steep} degrees down"),
                flies(share, What::Plain, Vec3::Y * 12.0, 8.6 + 10.0 * way.y.abs(), way, ahead(way)),
            );
            assert!(came.slid < 40.0 && came.fell < 3.0, "it slides {:.0} sizes", came.slid);
        }
        for fast in [8.6, 12.0, 20.0] {
            let came = crashes(
                format!("into a cliff with {fast}"),
                flies(share, What::Cliff, Vec3::new(0.0, 40.0, 14.0), fast, NORTH, then(NORTH, -NORTH)),
            );
            assert!(came.fell > 0.5, "it falls {:.1} sizes", came.fell);
        }
        crashes("into a trunk".into(), flies(share, What::Trunk(0.0), Vec3::new(0.0, 12.0, 20.0), 8.6, NORTH, then(NORTH, -NORTH)));
        let way = down(35.0);
        crashes("into a slope".into(), flies(share, What::Slope, Vec3::Y * 12.0, 12.0, way, then(way, -NORTH)));
    }
}

/// At both ends of what the ontology allows, it goes on, and the number alone says who loses hold.
#[test]
fn the_ontology_says_from_which_speed_on_it_loses_hold() {
    for share in SHARES {
        for (tumbles, loses) in [(1.5, true), (50.0, false)] {
            let poses = Poses { tumbles, ..poses() };
            let steep = down(53.0);
            for (what, from, way) in [(What::Cliff, Vec3::new(0.0, 40.0, 14.0), NORTH), (What::Plain, Vec3::Y * 12.0, steep)] {
                let (came, _) = flies_with(&poses, share, what, from, 14.0, way, ahead(way));
                assert!(came.hit > 1.5, "{:.0} kg: it hits nothing", share * ADULT);
                assert_eq!(came.limp > 0.0, loses, "{:.0} kg, {tumbles}: {came:.2?}", share * ADULT);
            }
        }
    }
}

/// Numbers from the least and the most that the ontology allows for each, in the order in which it has them.
fn allowed(mut pick: impl FnMut([f32; 2]) -> f32) -> Crashing {
    Crashing {
        crash_grazes: pick([0.1, 1.5]),
        limp_shortest: pick([0.1, 30.0]),
        limp_longest: pick([0.1, 30.0]),
        limp_longest_at: pick([0.1, 100.0]),
        limp_again: pick([0.0, 1.0]),
        dazed_for: pick([0.1, 30.0]),
        dazed_after: pick([0.0, 1.0]),
        bounces_off_walls: pick([0.0, 30.0]),
        bounces_off_ground: pick([0.0, 30.0]),
        bounces_half_at: pick([0.1, 100.0]),
        rubs_grazing: pick([0.0, 5.0]),
        rubs_crashing: pick([0.0, 5.0]),
        scrapes_hard: pick([0.0, 10.0]),
        limp_drags: pick([0.0, 5.0]),
        blows_apart: pick([0.01, 30.0]),
        stands_up_below: pick([0.0, 50.0]),
        turns_over_for: pick([0.0, 30.0]),
        wing_stays_shut: pick([0.0, 30.0]),
    }
}

/// [`flies_with`] looks at each tick whether everything still is a number.
#[test]
fn no_number_that_is_allowed_breaks_a_crash() {
    for share in SHARES {
        for (end, tumbles) in [0, 1].into_iter().flat_map(|end| [1.5, 5.2, 50.0].map(|tumbles| (end, tumbles))) {
            let poses = Poses { crashing: allowed(|ends| ends[end]), tumbles, ..poses() };
            let way = down(53.0);
            flies_with(&poses, share, What::Plain, Vec3::Y * 12.0, 14.0, way, ahead(way));
            flies_with(&poses, share, What::Cliff, Vec3::new(0.0, 40.0, 14.0), 14.0, NORTH, ahead(NORTH));
            flies_with(&poses, share, What::Trunk(2.5), Vec3::new(0.0, 12.0, 20.0), 8.6, NORTH, ahead(NORTH));
        }
    }
}

/// Crashes onto a plain, and gives the dragon at the moment when it has hold of itself again, and how long that took in
/// its pace.
fn recovers(poses: &Poses, share: f32) -> (Dragon, f32) {
    let anatomy = Anatomy::new(share * ADULT);
    let (unit, size) = (unit(&anatomy), anatomy.size);
    let (land, way) = (Land(What::Plain, f64::from(size)), down(53.0));
    let mut dragon = Dragon::flying(DVec3::Y * f64::from(12.0 * size), way * (14.0 * unit), Quat::IDENTITY);
    let mut limp = 0;
    while limp == 0 || dragon.crash.tumbles() {
        let goal = Steer { aim: way, ahead: 1.0, ..Default::default() }.goal(&dragon, &anatomy, &poses.feel);
        dragon.soar(&anatomy, poses, &land, &goal);
        assert!(dragon.position.is_finite() && dragon.velocity.is_finite() && dragon.turn.is_finite());
        assert!(limp > 0 || dragon.crash.tumbles() || dragon.mode == Mode::Air, "it doesn't crash");
        limp += usize::from(dragon.crash.tumbles());
        assert!(limp as f32 * DT < 300.0 * anatomy.pace, "it never gets over it: {:?}", poses.crashing);
    }
    (dragon, limp as f32 * DT / anatomy.pace)
}

/// Also if somebody mixes the least of some numbers with the most of others.
#[test]
fn nobody_stays_limp_for_ever() {
    for mix in 0..96u32 {
        let mut number = 0;
        let crashing = allowed(|ends| {
            number += 1;
            ends[((mix * 31 + number).wrapping_mul(0x9e37_79b9) >> 17) as usize & 1]
        });
        for share in [HATCHLING / ADULT, 1.0] {
            recovers(&Poses { crashing, tumbles: 1.5, ..poses() }, share);
        }
    }
    // Long without hold, and thrown up hard by each fall, which begins that again.
    let mut worst = poses();
    worst.tumbles = 1.5;
    (worst.crashing.limp_shortest, worst.crashing.limp_longest, worst.crashing.limp_again) = (30.0, 30.0, 1.0);
    for off in [8.0, 30.0] {
        (worst.crashing.bounces_off_ground, worst.crashing.bounces_half_at) = (off, 0.1);
        recovers(&worst, 1.0);
    }
}

#[test]
fn the_ontology_says_how_it_gets_over_a_crash() {
    let after = |change: fn(&mut Poses)| {
        let mut poses = poses();
        change(&mut poses);
        recovers(&poses, 1.0).0
    };
    // Whoever may still be fast gets up, and whoever has to lie still flies on.
    assert_eq!(after(|it| it.crashing.stands_up_below = 50.0).mode, Mode::Ground);
    assert_eq!(after(|it| it.crashing.stands_up_below = 0.0).mode, Mode::Air);
    // It gets its strength back meanwhile, as fast as the ontology says.
    let rested = |returns: f32| {
        let mut poses = poses();
        poses.stamina.strength_lasts = 5.0;
        poses.stamina.strength_returns = returns;
        let mut dragon = Dragon::flying(DVec3::Y * 20.0, down(53.0) * 57.0, Quat::IDENTITY);
        dragon.reserve = 0.2;
        let anatomy = Anatomy::new(ADULT);
        let goal = Steer::default().goal(&dragon, &anatomy, &poses.feel);
        let mut before = None;
        loop {
            dragon.soar(&anatomy, &poses, &Land(What::Plain, 1.7), &goal);
            match before {
                None if dragon.crash.tumbles() => before = Some(dragon.reserve),
                Some(before) if !dragon.crash.tumbles() => return dragon.reserve - before,
                _ => assert!(dragon.mode == Mode::Air),
            }
        }
    };
    assert!(rested(5.0) > rested(50.0) + 0.05, "{} and {}", rested(5.0), rested(50.0));
}

#[test]
fn the_ontology_says_how_long_a_wing_stays_shut() {
    let opens = |shut: f32| {
        let mut poses = poses();
        poses.crashing.wing_stays_shut = shut;
        let (_, dragon) = flies_with(&poses, 1.0, What::Trunk(2.5), Vec3::new(0.0, 12.0, 20.0), 8.6, NORTH, ahead(NORTH));
        dragon.open[0].min(dragon.open[1])
    };
    assert!(opens(1.6) > 0.5 && opens(30.0) < 0.4, "{} and {}", opens(1.6), opens(30.0));
}

#[test]
fn the_ontology_says_how_long_a_crash_takes() {
    let limp = |longer: f32| {
        let mut poses = poses();
        poses.crashing.limp_shortest *= longer;
        poses.crashing.limp_longest *= longer;
        let (came, _) = flies_with(&poses, 1.0, What::Cliff, Vec3::new(0.0, 40.0, 14.0), 12.0, NORTH, then(NORTH, -NORTH));
        came.limp
    };
    let (short, usual) = (limp(0.3), limp(1.0));
    assert!(short > 0.0 && short < 0.6 * usual, "{short:.2} and {usual:.2} s");
}

#[test]
fn a_wing_that_hits_a_trunk_folds_and_the_dragon_flies_on() {
    for share in SHARES {
        for aside in [2.5, -2.5, 3.5] {
            let (came, dragon) = flies(share, What::Trunk(aside), Vec3::new(0.0, 12.0, 20.0), 8.6, NORTH, ahead(NORTH));
            let what = format!("{:.0} kg, a trunk {aside} aside", share * ADULT);
            sound(&what, &came);
            assert!(came.limp == 0.0 && came.mode == Mode::Air && came.fast > 6.0, "{what}: it doesn't fly on");
            assert!(dragon.open.iter().all(|open| *open > 0.5), "{what}: {:.2?} open in the end", dragon.open);
        }
    }
}
