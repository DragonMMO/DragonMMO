//! Whole dragons that fly and walk on key poses, over a plain.

use dragon_core::glam::{DVec3, Quat, Vec3, Vec3A};
use flight::anatomy::{ADULT, CHEST, GRAVITY, HATCHLING, PELVIS, SKULL, WING};
use flight::pilot::unit;
use flight::{Anatomy, Around, Dragon, Floor, Mind, Mode, Pose, Poses, Steer, Wary};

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
    poses: Poses,
    anatomy: Anatomy,
    dragon: Dragon,
}

impl Trial {
    fn new(share: f32, high: Option<f32>) -> Self {
        let poses = flight::Poses::new(
            &defs::Definitions::read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"))).unwrap(),
        );
        let anatomy = Anatomy::new(share * ADULT);
        let dragon = match high {
            Some(high) => Dragon::flying(DVec3::Y * f64::from(high), NORTH * (7.0 * unit(&anatomy)), Quat::IDENTITY),
            None => Dragon::standing(&anatomy, DVec3::ZERO, NORTH),
        };
        Self { poses, anatomy, dragon }
    }

    /// Goes on for one tick, and checks that nothing jumps.
    fn tick(&mut self, steer: Steer) {
        self.tick_over(&Plain, steer);
    }

    fn tick_over(&mut self, around: &impl Around, steer: Steer) {
        let before = self.dragon.pose();
        let goal = steer.goal(&self.dragon, &self.anatomy, &self.poses.feel);
        self.dragon.soar(&self.anatomy, &self.poses, around, &goal);
        if before.mode == self.dragon.mode {
            smooth(&self.anatomy, &before, &self.dragon.pose());
        }
    }

    fn ticks(&self, seconds: f32) -> usize {
        (seconds * self.anatomy.size.sqrt() / DT) as usize
    }

    /// Brakes until it stands in the air, and gives how many seconds that took.
    fn stand(&mut self) -> f32 {
        let mut time = 0.0;
        while self.dragon.velocity.with_y(0.0).length() > 0.5 * unit(&self.anatomy) {
            self.tick(Steer { aim: NORTH, ahead: -1.0, ..Default::default() });
            time += DT;
            assert!(time < 3.5, "{:.0} kg brakes, and still flies after {time:.1} s", self.anatomy.mass);
        }
        self.go(3.0, Steer { aim: NORTH, ..Default::default() });
        time
    }

    /// Goes on for so many seconds of a dragon of the size of the model.
    fn go(&mut self, seconds: f32, steer: Steer) -> Vec<Pose> {
        (0..self.ticks(seconds))
            .map(|_| {
                self.tick(steer);
                self.dragon.pose()
            })
            .collect()
    }
}

/// No joint and no body turns faster from one tick to the next than something alive could.
fn smooth(anatomy: &Anatomy, before: &Pose, now: &Pose) {
    assert!(now.position.is_finite() && now.turn.is_finite() && now.angles.iter().all(|angle| angle.is_finite()));
    let most = 9.0 / anatomy.pace * DT;
    let turned = before.turn.angle_between(now.turn);
    assert!(turned < most, "{} kg turns by {:.0} degrees in a tick", anatomy.mass, turned.to_degrees());
    for (i, (a, b)) in before.angles.iter().zip(&now.angles).enumerate() {
        assert!((a - b).abs() < most, "{} kg: hinge {i} jumps by {:.0} degrees", anatomy.mass, (a - b).to_degrees());
    }
}

/// Where the wing changes its direction by more than a few degrees: highest and lowest points in turn, in degrees.
fn ends(poses: &[Pose]) -> Vec<f32> {
    let wing: Vec<f32> = poses.iter().map(|pose| pose.angles[WING[0]].to_degrees()).collect();
    let (mut found, mut way, mut end) = (vec![], 0.0f32, wing[0]);
    for &now in &wing {
        if (now - end) * way >= 0.0 && now != end {
            end = now;
            way = if way == 0.0 { (now - wing[0]).signum() } else { way };
        } else if (now - end).abs() > 3.0 {
            found.push(end);
            (way, end) = ((now - end).signum(), now);
        }
    }
    found
}

/// How far the trunk points up, as a sine.
fn nose(trial: &Trial) -> f32 {
    let places = trial.dragon.places(&trial.anatomy);
    -(places.turn[PELVIS].z_axis.y + places.turn[CHEST].z_axis.y) * 0.5
}

/// Ahead, and far enough down that no wing has to beat.
fn glide() -> Steer {
    Steer { aim: Vec3::new(0.0, -0.2, -1.0).normalize(), ahead: 1.0, ..Default::default() }
}

#[test]
fn a_glide_is_quiet() {
    for share in SHARES {
        let mut trial = Trial::new(share, Some(3000.0));
        trial.go(10.0, glide());
        let from = trial.dragon.position;
        let poses = trial.go(20.0, glide());
        let moved = (trial.dragon.position - from).as_vec3();
        let far = moved.with_y(0.0).length() / -moved.y;
        println!("{:.0} kg glides 1:{far:.1}, and its wings turn back {} times", trial.anatomy.mass, ends(&poses).len());
        assert!((4.5..5.5).contains(&far), "it goes 1:{far:.1} and not where it looks");
        assert!(ends(&poses).is_empty(), "wings move in a glide: {:?}", ends(&poses));
        assert!(trial.dragon.power < 0.01);
    }
}

#[test]
fn with_the_brakes_it_stops_and_then_it_stands_in_the_air() {
    for share in SHARES {
        let mut trial = Trial::new(share, Some(300.0));
        trial.go(5.0, Steer { aim: NORTH, ahead: 1.0, ..Default::default() });
        let (high, unit, size) = (trial.dragon.position.y, unit(&trial.anatomy), f64::from(trial.anatomy.size));
        let time = trial.stand();
        let from = trial.dragon.position;
        let lost = (high - from.y).abs() / size;
        let poses = trial.go(20.0, Steer { aim: NORTH, ..Default::default() });
        let far = poses.iter().map(|pose| (pose.position - from).with_y(0.0).length()).fold(0.0, f64::max) / size;
        // It can't quite hold its height there.
        let sinks = (from.y - trial.dragon.position.y) as f32 / (poses.len() as f32 * DT) / unit;
        println!(
            "{:.0} kg stands after {time:.1} s, {lost:.1} sizes off, then moves by {far:.2} and sinks with {:.1} m/s",
            trial.anatomy.mass,
            sinks * unit
        );
        assert!(far < 0.6 && lost < 6.0, "{far:.2} and {lost:.1} sizes");
        assert!((0.4..0.6).contains(&sinks), "it sinks with {sinks:.2} units");
        assert!(ends(&poses).len() > 20 && trial.dragon.reserve > 0.99, "it hangs there without beating its wings, or gets tired");
    }
}

#[test]
fn without_a_key_it_glides_on() {
    let still = Steer { aim: NORTH, ..Default::default() };
    let brakes = Steer { ahead: -1.0, ..still };
    for share in SHARES {
        // Out of level flight, out of a dive, and after a tap of the brakes.
        for (name, aim, tap) in [("flight", NORTH, 0.0), ("dive", Vec3::new(0.0, -1.2, -1.0), 0.0), ("brakes", NORTH, 0.4)] {
            let mut trial = Trial::new(share, Some(3000.0));
            let unit = unit(&trial.anatomy);
            trial.go(5.0, Steer { aim: aim.normalize(), ahead: 1.0, ..still });
            trial.go(tap, brakes);
            trial.go(16.0, still);
            let (from, before) = (trial.dragon.position, trial.dragon.reserve);
            let poses = trial.go(20.0, still);
            let moved = (trial.dragon.position - from).as_vec3() / (poses.len() as f32 * DT * unit);
            println!("{:.0} kg glides out of {name} with {:.1} units, and sinks with {:.2}", trial.anatomy.mass, -moved.z, -moved.y);
            assert!((6.8..7.4).contains(&-moved.z) && (0.4..0.6).contains(&-moved.y), "{name}: {moved}");
            assert!(ends(&poses).is_empty(), "{name}: wings move in a glide: {:?}", ends(&poses));
            assert!(trial.dragon.power < 0.01 && trial.dragon.reserve >= before, "{name}: a glide is a rest");
        }
        // Longer brakes end it. Whoever only gets a little way ahead from there stays there, and doesn't glide off.
        let mut trial = Trial::new(share, Some(3000.0));
        for (steer, seconds) in [(brakes, 1.1), (Steer { ahead: 1.0, ..still }, 0.6)] {
            trial.go(seconds, steer);
            trial.go(8.0, still);
            let speed = trial.dragon.velocity.with_y(0.0).length() / unit(&trial.anatomy);
            assert!(speed < 0.3, "{:.0} kg flies on with {speed:.1} units", trial.anatomy.mass);
        }
    }
}

#[test]
fn a_glide_follows_the_eyes_and_the_keys() {
    let still = Steer { aim: NORTH, ..Default::default() };
    for share in SHARES {
        let mut trial = Trial::new(share, Some(3000.0));
        let unit = unit(&trial.anatomy);
        // It turns to where the player looks, but only the key ahead goes down with the eyes. The sides turn it more.
        let east = Vec3::new(1.0, -1.0, 0.0).normalize();
        for (steer, to) in [(Steer { aim: east, ..still }, Vec3::X), (Steer { walk: Vec3::NEG_X, ..still }, Vec3::NEG_X)] {
            trial.go(5.0, steer);
            let poses = trial.go(5.0, steer);
            let now = trial.dragon.velocity / unit;
            assert!(now.with_y(0.0).normalize().dot(to) > 0.98 && (-0.8..-0.2).contains(&now.y), "{now} and not {to}");
            assert!(ends(&poses).is_empty(), "wings move: {:?}", ends(&poses));
        }
        // It climbs on its way, and goes down where it is.
        trial.go(5.0, Steer { up: 1.0, ..still });
        let now = trial.dragon.velocity / unit;
        assert!(now.y > 2.0 && now.with_y(0.0).length() > 5.5, "it rises with {now}");
        trial.go(5.0, Steer { up: -1.0, ..still });
        let now = trial.dragon.velocity / unit;
        assert!(now.y < -3.0 && now.with_y(0.0).length() < 0.5, "it goes down with {now}");
    }
}

#[test]
fn it_goes_down_on_its_way_and_lands() {
    for share in SHARES {
        let mut trial = Trial::new(share, Some(40.0));
        let steer = Steer { aim: NORTH, ahead: 1.0, ..Default::default() };
        trial.go(5.0, steer);
        let (unit, size, from) = (unit(&trial.anatomy), trial.anatomy.size, trial.dragon.position);
        let down = Steer { up: -1.0, ..steer };
        trial.go(2.0, down);
        let lost = (from.y - trial.dragon.position.y) as f32 / size;
        let level = trial.dragon.velocity.with_y(0.0).length() / unit;
        let mut time = 2.0;
        while trial.dragon.mode == Mode::Air {
            trial.tick(down);
            time += DT;
            assert!(time < 25.0, "{:.0} kg never lands", trial.anatomy.mass);
        }
        let hit = trial.dragon.hit / unit;
        println!(
            "{:.0} kg: {lost:.1} sizes lower after 2 s, at {level:.1} units, on the ground after {time:.1} s with {hit:.1}",
            trial.anatomy.mass
        );
        assert!(lost > 4.0 && level > 6.5, "{lost:.1} sizes lower, at {level:.1} units");
        assert!(hit < 2.0, "it hits the ground with {hit:.1} units");
    }
}

#[test]
fn the_keys_move_it_up_down_and_back_from_where_it_stands() {
    for share in SHARES {
        let still = Steer { aim: NORTH, ..Default::default() };
        let ways = [
            ("up", Vec3::Y, Steer { up: 1.0, ..still }),
            ("down", Vec3::NEG_Y, Steer { up: -1.0, ..still }),
            ("back", Vec3::Z, Steer { ahead: -1.0, ..still }),
        ];
        for (name, way, steer) in ways {
            let mut trial = Trial::new(share, Some(300.0));
            trial.stand();
            let from = trial.dragon.position;
            let poses = trial.go(3.0, steer);
            let time = poses.len() as f32 * DT;
            let least = poses.iter().map(|pose| pose.ahead().with_y(0.0).normalize().dot(NORTH)).fold(1.0, f32::min);
            let moved = (trial.dragon.position - from).as_vec3();
            println!("{:.0} kg goes {name} with {:.1} m/s", trial.anatomy.mass, moved.dot(way) / time);
            // On its way back it sinks too, as it does on the spot.
            let straight = if name == "back" { moved.with_y(0.0) } else { moved };
            assert!(straight.dot(way) > 0.98 * straight.length() && straight.length() > unit(&trial.anatomy) * time, "{name}: {moved}");
            assert!(name == "up" || moved.y < 0.0, "{name}: {moved}");
            assert!(least > 0.96, "it turns away when it goes {name}: {least:.2}");
        }
        // Whoever looks around turns there, and stays where it is.
        let mut trial = Trial::new(share, Some(300.0));
        trial.stand();
        let from = trial.dragon.position;
        trial.go(5.0, Steer { aim: Vec3::new(0.2, -0.8, 1.0).normalize(), ..still });
        let turned = trial.dragon.ahead().with_y(0.0).normalize().dot(Vec3::new(0.2, 0.0, 1.0).normalize());
        let far = (trial.dragon.position - from).with_y(0.0).length() / f64::from(trial.anatomy.size);
        assert!(turned > 0.98 && far < 1.0, "{turned:.2} there, {far:.1} sizes away");
    }
}

#[test]
fn a_glide_ends_on_its_feet() {
    for share in SHARES {
        let still = Steer { aim: NORTH, ..Default::default() };
        let mut trial = Trial::new(share, Some(0.0));
        trial.dragon.position.y = f64::from(6.0 * trial.anatomy.size);
        let mut time = 0.0;
        while trial.dragon.mode == Mode::Air {
            trial.tick(still);
            time += DT;
            assert!(time < 40.0 && !trial.dragon.crash.tumbles(), "{:.0} kg doesn't land well", trial.anatomy.mass);
        }
        trial.go(8.0, still);
        let (upright, speed) = ((trial.dragon.turn * Vec3::Y).y, trial.dragon.velocity.length());
        println!("{:.0} kg glides down and walks after {time:.1} s", trial.anatomy.mass);
        assert!(trial.dragon.mode == Mode::Ground && upright > 0.95 && speed < 0.3, "{upright:.2} upright, {speed:.1} m/s");
    }
}

#[test]
fn from_where_it_stands_it_settles_softly_on_the_ground() {
    for share in SHARES {
        let still = Steer { aim: NORTH, ..Default::default() };
        let mut trial = Trial::new(share, Some(0.0));
        trial.dragon.position.y = f64::from(16.0 * trial.anatomy.size);
        trial.stand();
        let mut time = 0.0;
        while trial.dragon.mode == Mode::Air {
            trial.tick(still);
            time += DT;
            assert!(time < 60.0, "{:.0} kg never comes down", trial.anatomy.mass);
        }
        let hit = trial.dragon.hit / unit(&trial.anatomy);
        trial.go(6.0, still);
        let (upright, speed) = ((trial.dragon.turn * Vec3::Y).y, trial.dragon.velocity.length());
        println!("{:.0} kg is on the ground after {time:.1} s, touches it with {hit:.2} units", trial.anatomy.mass);
        assert!(hit < 0.9, "it hits the ground with {hit:.2} units");
        assert!(trial.dragon.mode == Mode::Ground && upright > 0.95 && speed < 0.3, "{upright:.2} upright, {speed:.1} m/s");
    }
}

/// How fast it slides to its right, in units.
fn slides(trial: &Trial) -> f32 {
    let right = trial.dragon.ahead().with_y(0.0).normalize().cross(Vec3::Y);
    trial.dragon.velocity.dot(right) / unit(&trial.anatomy)
}

#[test]
fn it_never_flies_sideways() {
    for share in SHARES {
        for (name, side) in [("right", 1.0), ("left", -1.0)] {
            // Out of a hover and out of flight, the key for a side turns it there, and then it flies ahead.
            for flies in [0.0, 1.0] {
                let mut trial = Trial::new(share, Some(300.0));
                if flies > 0.0 {
                    trial.go(8.0, Steer { aim: NORTH, ahead: flies, ..Default::default() });
                } else {
                    trial.stand();
                }
                let there = Steer { aim: NORTH, walk: Vec3::X * side, ..Default::default() };
                let (mut most, mut time) = (0.0f32, 0.0);
                for _ in 0..trial.ticks(5.0) {
                    trial.tick(there);
                    most = most.max(slides(&trial).abs());
                    if trial.dragon.velocity.with_y(0.0).normalize_or_zero().x * side < 0.95 {
                        time += DT;
                    }
                }
                let (nose, speed) = (trial.dragon.ahead().x * side, trial.dragon.velocity.length() / unit(&trial.anatomy));
                println!("{:.0} kg, {flies}: {name} after {time:.1} s with {speed:.1} units, slides with {most:.2}", trial.anatomy.mass);
                assert!(nose > 0.93 && (6.0..7.5).contains(&speed), "{name}: {nose:.2} there, {speed:.1} units fast");
                assert!(most < 1.6 && time < 3.0 && slides(&trial).abs() < 0.3, "{name}: slides with {most:.2}, there after {time:.1} s");
            }
        }
        // Brakes and a side go back, and not to the side.
        let mut trial = Trial::new(share, Some(300.0));
        trial.stand();
        trial.go(3.0, Steer { aim: NORTH, walk: Vec3::X, ahead: -1.0, ..Default::default() });
        assert!(slides(&trial).abs() < 0.2 && trial.dragon.velocity.z > 0.0, "{:.2}", slides(&trial));
    }
}

#[test]
fn it_answers_at_once() {
    for share in SHARES {
        let mut trial = Trial::new(share, Some(300.0));
        let ahead = Steer { aim: NORTH, ahead: 1.0, ..Default::default() };
        trial.go(5.0, ahead);
        let mut until = |angle: f32| {
            let mut time = 0.0;
            while trial.dragon.velocity.with_y(0.0).normalize().dot(NORTH) > angle.to_radians().cos() {
                trial.tick(Steer { aim: Vec3::X, ..ahead });
                time += DT;
            }
            time
        };
        let (first, most) = (until(5.0), until(80.0));
        println!("{:.0} kg begins to turn after {first:.2} s, and is there {most:.1} s later", trial.anatomy.mass);
        assert!(first < 0.35 && most < 2.0);
    }
}

#[test]
fn beats_are_strong_and_even() {
    for share in SHARES {
        let beat = Steer { aim: NORTH, ahead: 1.0, up: 1.0, burst: true, ..Default::default() };
        let mut trial = Trial::new(share, Some(3000.0));
        trial.go(3.0, beat);
        let ends = ends(&trial.go(8.0, beat));
        let strokes: Vec<f32> = ends.windows(2).skip(1).map(|pair| (pair[0] - pair[1]).abs()).collect();
        let (least, most) = strokes.iter().fold((f32::MAX, 0.0f32), |(a, b), &x| (a.min(x), b.max(x)));
        println!("{:.0} kg: {} strokes of {least:.0} to {most:.0} degrees", trial.anatomy.mass, strokes.len());
        assert!(strokes.len() >= 8 && least > 55.0 && most < least * 1.25, "{strokes:.0?}");
    }
}

#[test]
fn it_works_harder_to_climb_and_the_small_climb_better() {
    let climbs = SHARES.map(|share| {
        let [steady, hard] = [false, true].map(|burst| {
            let mut trial = Trial::new(share, Some(500.0));
            let up = Steer { aim: NORTH, ahead: 1.0, up: 1.0, burst, ..Default::default() };
            trial.go(8.0, up);
            let from = trial.dragon.position.y;
            let ticks = trial.go(6.0, up).len();
            (trial.dragon.position.y - from) as f32 / (ticks as f32 * DT)
        });
        println!("{:.0} kg climbs {steady:.2} m/s, and {hard:.2} m/s with all its strength", share * ADULT);
        assert!(steady > 5.0 && hard > steady + 2.0);
        // Compared with its size.
        steady / share.powf(1.0 / 6.0)
    });
    assert!(climbs.is_sorted_by(|a, b| a > b), "{climbs:?}");
}

#[test]
fn it_starts_to_beat_at_once_and_glides_out() {
    for share in SHARES {
        let mut trial = Trial::new(share, Some(3000.0));
        let glide = glide();
        trial.go(10.0, glide);
        let still = trial.dragon.angles[WING[0]];
        // Half a second for the size of the model is a bit more than half a beat.
        let poses = trial.go(0.5, Steer { aim: NORTH, burst: true, ..glide });
        let moved = poses.iter().map(|pose| (pose.angles[WING[0]] - still).abs().to_degrees()).fold(0.0, f32::max);
        assert!(moved > 20.0, "wings moved by {moved:.0} degrees only");
        trial.go(4.0, Steer { aim: NORTH, burst: true, ..glide });
        trial.go(6.0, glide);
        let off = (trial.dragon.angles[WING[0]] - still).abs().to_degrees();
        assert!(off < 4.0 && trial.dragon.power < 0.05, "{off:.1} degrees from the glide");
    }
}

#[test]
fn it_leans_into_turns_and_comes_out_straight() {
    for share in SHARES {
        for right in [1.0, -1.0] {
            let mut trial = Trial::new(share, Some(3000.0));
            let ahead = Steer { aim: NORTH, ahead: 1.0, ..Default::default() };
            trial.go(6.0, ahead);
            let (fast, high) = (trial.dragon.velocity.length(), trial.dragon.position.y);
            let side = Vec3::X * right;
            let poses = trial.go(5.0, Steer { aim: side, ..ahead });
            let lean = |pose: &Pose| -(pose.turn * Vec3::X).y.asin().to_degrees() * right;
            let most = poses.iter().map(lean).fold(0.0, f32::max);
            let back = poses.iter().map(lean).fold(0.0, f32::min);
            let way = trial.dragon.velocity.with_y(0.0).normalize().dot(side);
            let slower = trial.dragon.velocity.length() / fast;
            let lost = (high - trial.dragon.position.y) as f32 / trial.anatomy.size;
            println!(
                "{:.0} kg leans by {most:.0} degrees, {back:.0} back, keeps {slower:.2} of its speed and loses {lost:.1} sizes",
                share * ADULT
            );
            assert!((35.0..70.0).contains(&most) && back > -8.0, "{most:.0} and {back:.0} degrees");
            assert!(way > 0.99 && slower > 0.85 && lost < 12.0, "{way:.2}, {slower:.2}, {lost:.1}");
        }
    }
}

#[test]
fn it_leaves_the_ground_and_lands_again() {
    for share in SHARES {
        let mut trial = Trial::new(share, None);
        let run = Steer { aim: NORTH, walk: NORTH, ahead: 1.0, up: 0.0, burst: true };
        trial.go(4.0, run);
        for _ in 0..trial.ticks(3.0) {
            if trial.dragon.mode == Mode::Ground {
                trial.tick(Steer { up: 1.0, ..run });
            }
        }
        trial.go(6.0, Steer { up: 1.0, ..run });
        let high = trial.dragon.position.y as f32 / trial.anatomy.size;
        assert!(trial.dragon.mode == Mode::Air && high > 6.0, "{high:.1} sizes above the ground");
        let down = Steer { aim: NORTH, up: -1.0, ..Default::default() };
        let (mut last, mut time) = (Vec3::ZERO, 0.0);
        while trial.dragon.mode == Mode::Air && time < 90.0 {
            last = trial.dragon.velocity;
            trial.tick(down);
            time += DT;
        }
        println!("{:.0} kg lands after {time:.1} s with {last:.1} m/s", trial.anatomy.mass);
        let ahead = last.with_y(0.0).length() / unit(&trial.anatomy);
        assert!(-last.y < 1.3 * unit(&trial.anatomy) && ahead < 4.0, "it hits the ground with {last}");
        trial.go(12.0, Steer { aim: NORTH, ..Default::default() });
        let (upright, speed) = ((trial.dragon.turn * Vec3::Y).y, trial.dragon.velocity.length());
        assert!(trial.dragon.mode == Mode::Ground && upright > 0.95 && speed < 0.3, "{upright:.2} upright, {speed:.1} m/s");
    }
}

#[test]
fn it_walks_level_and_its_feet_do_not_slide() {
    for share in SHARES {
        for (walk, burst) in [(0.4, false), (1.0, false), (1.0, true)] {
            let mut trial = Trial::new(share, None);
            let there = Steer { aim: NORTH, walk: NORTH * walk, burst, ..Default::default() };
            trial.go(5.0, there);
            let (mut most, mut steps) = (0.0f32, 0);
            let ticks = trial.ticks(6.0);
            for _ in 0..ticks {
                let before = trial.dragon.legs.feet;
                trial.tick(there);
                most = most.max(nose(&trial).abs());
                for (before, now) in before.iter().zip(&trial.dragon.legs.feet) {
                    assert!(!before.planted || !now.planted || before.at.distance(now.at) < 1e-3, "a foot slides");
                    steps += u32::from(before.planted && !now.planted);
                }
            }
            let speed = trial.dragon.velocity.length() / unit(&trial.anatomy);
            let pace = steps as f32 / 4.0 / (ticks as f32 * DT) * trial.anatomy.size.sqrt();
            println!("{:.0} kg: {speed:.2} units, {pace:.2} strides, {:.1} degrees", trial.anatomy.mass, most.asin().to_degrees());
            assert!(trial.dragon.mode == Mode::Ground && speed > 0.45 * walk && most < 0.12 && (0.7..2.2).contains(&pace));
        }
    }
}

#[test]
fn it_stops_and_turns_around_on_foot() {
    for share in SHARES {
        let mut trial = Trial::new(share, None);
        trial.go(5.0, Steer { aim: NORTH, walk: NORTH, burst: true, ..Default::default() });
        for _ in 0..trial.ticks(7.0) {
            trial.tick(Steer { aim: NORTH, ..Default::default() });
            assert!(nose(&trial).abs() < 0.12, "it nods with {:.2} when it stops", nose(&trial));
        }
        assert!(trial.dragon.velocity.length() < 0.05 && trial.dragon.legs.planted() == 4);
        // Not straight back, so that it knows which side is shorter.
        trial.go(6.0, Steer { aim: -NORTH, walk: Vec3::new(0.05, 0.0, 1.0), ..Default::default() });
        assert!(trial.dragon.ahead().z > 0.95, "it looks to {}", trial.dragon.ahead());
    }
}

#[test]
fn it_lands_on_its_hind_feet_and_keeps_its_nose_up() {
    for share in SHARES {
        for high in [8.0, 25.0, 60.0] {
            let mut trial = Trial::new(share, Some(0.0));
            trial.dragon.position.y = f64::from(high * trial.anatomy.size);
            let down = Steer { aim: NORTH, up: -1.0, ..Default::default() };
            while trial.dragon.mode == Mode::Air {
                trial.tick(down);
            }
            let feet = trial.dragon.legs.feet;
            let speed = trial.dragon.velocity.with_y(0.0).length() / unit(&trial.anatomy);
            println!(
                "{:.0} kg from {high}: {:?} with {speed:.1} ahead and {:.1} down, nose {:.2}",
                trial.anatomy.mass,
                feet.map(|foot| foot.planted),
                trial.dragon.hit,
                nose(&trial)
            );
            assert!((feet[2].planted || feet[3].planted) && !feet[0].planted && !feet[1].planted && speed < 3.0, "{speed:.1}");
            for _ in 0..trial.ticks(6.0) {
                let before = trial.dragon.velocity;
                trial.tick(Steer { aim: NORTH, ..Default::default() });
                let kick = (trial.dragon.velocity - before).length() / DT / GRAVITY;
                assert!(trial.dragon.mode == Mode::Ground && kick < 3.2 && nose(&trial) > -0.08, "{kick:.1} g");
            }
            assert!(trial.dragon.velocity.length() < 0.05 && trial.dragon.spread < 0.1);
        }
    }
}

#[test]
fn it_dives_and_pulls_up_without_a_somersault() {
    for share in SHARES {
        for i in 0..20 {
            // Spread evenly over all kinds of dives.
            let part = |x: f32| (i as f32 * x).fract();
            let (steep, long) = (0.5 + 1.0 * part(0.618), 3.0 + 5.0 * part(0.414));
            let mut trial = Trial::new(share, Some(8000.0));
            let level = Steer { aim: NORTH, ahead: 1.0, ..Default::default() };
            trial.go(2.0, level);
            trial.go(long, Steer { aim: Vec3::new(0.0, -steep.sin(), -steep.cos()), ..level });
            let way = trial.dragon.velocity;
            let down = (-way.y / way.length()).asin();
            assert!(down > 0.6 * steep && down < steep + 0.15, "dives at {down:.2} and not at {steep:.2}");
            // Half of them look up, and the others let go of everything.
            let out = Steer { ahead: (i % 2) as f32, ..level };
            let least = trial.go(6.0, out).iter().map(|pose| (pose.turn * Vec3::Y).y).fold(1.0, f32::min);
            let sinks = -trial.dragon.velocity.y / unit(&trial.anatomy);
            assert!(least > 0.1 && sinks < 1.2, "{least:.2} upright, sinks with {sinks:.1}");
        }
    }
}

/// Steep hills and valleys, and thin rocks that stand on them.
struct Hills;

impl Hills {
    fn height(p: DVec3) -> f64 {
        let hills = 45.0 * ((p.x * 0.012).sin() + (p.z * 0.015).sin());
        let rock = |x: f64| (x.rem_euclid(230.0) - 115.0).abs() < 4.0;
        hills + if rock(p.x) && rock(p.z) { 60.0 } else { 0.0 }
    }
}

impl Around for Hills {
    fn floor(&self, p: DVec3) -> Floor {
        let at = |x: f64, z: f64| Self::height(p + DVec3::new(x, 0.0, z));
        let up = Vec3::new((at(-0.5, 0.0) - at(0.5, 0.0)) as f32, 1.0, (at(0.0, -0.5) - at(0.0, 0.5)) as f32);
        Floor { height: Self::height(p), up: up.normalize() }
    }
}

#[test]
fn whoever_flies_without_a_player_pulls_out_of_dives_between_hills() {
    let (mut dives, mut hits) = (0, 0);
    for share in SHARES {
        for i in 0..40 {
            let part = |x: f32| (i as f32 * x + 0.1).fract();
            let (yaw, steep) = (part(0.618) * std::f32::consts::TAU, 0.4 + 0.9 * part(0.414));
            let way = |steep: f32| Quat::from_rotation_y(yaw) * Vec3::new(0.0, -steep.sin(), -steep.cos());
            let mut trial = Trial::new(share, Some(260.0));
            trial.dragon.position += DVec3::new(f64::from(part(0.732)) * 500.0, 0.0, f64::from(part(0.325)) * 500.0);
            // Some players never look up again, and others do it after a while.
            let looks_up = if i % 2 == 0 { f32::MAX } else { 2.0 + 3.0 * part(0.255) };
            let (mut hit, mut wary) = (0.0f32, Wary::default());
            for tick in 0..trial.ticks(9.0) {
                let late = tick as f32 * DT > looks_up * trial.anatomy.size.sqrt();
                let mut steer = Steer { aim: way(if late { 0.0 } else { steep }), ahead: 1.0, ..Default::default() };
                wary.past(&trial.poses.feel, &trial.dragon, &trial.anatomy, &Hills, &mut steer);
                trial.tick_over(&Hills, steer);
                hit = hit.max(trial.dragon.hit);
            }
            dives += 1;
            hits += u32::from(hit > unit(&trial.anatomy));
        }
    }
    println!("{hits} of {dives} dives between hills hit something");
    assert!(hits * 25 <= dives, "{hits} of {dives} dives hit something");
}

#[test]
fn it_falls_like_a_falcon_and_opens_its_wings_to_pull_out() {
    for share in SHARES {
        let mut trial = Trial::new(share, Some(8000.0));
        trial.go(2.0, Steer { aim: NORTH, ahead: 1.0, ..Default::default() });
        let down = Steer { aim: Vec3::new(0.0, -0.9, -0.44), ahead: 1.0, ..Default::default() };
        trial.go(1.5, down);
        let entry = -trial.dragon.velocity.normalize().y;
        trial.go(5.0, down);
        let (fast, open) = (trial.dragon.velocity.length() / unit(&trial.anatomy), trial.dragon.open[0]);
        assert!(entry > 0.6 && fast > 17.0 && open < 0.1, "{entry:.2} down, {fast:.1} units fast, {open:.2} open");
        // Looking up, letting go, climbing and braking all end it.
        for (name, steer) in [
            ("looks up", Steer { aim: NORTH, ..down }),
            ("lets go", Steer { ahead: 0.0, ..down }),
            ("climbs", Steer { up: 1.0, ..down }),
            ("brakes", Steer { ahead: -1.0, ..down }),
        ] {
            let mut out = Trial { poses: trial.poses.clone(), anatomy: Anatomy::new(share * ADULT), dragon: trial.dragon.clone() };
            let (from, mut time, mut widest) = (out.dragon.position.y, 0.0, 0.0f32);
            while out.dragon.velocity.normalize().y < -0.2 {
                out.tick(steer);
                time += DT;
                widest = widest.max(out.dragon.open[0]);
                assert!(time < 3.0 * out.anatomy.size.sqrt(), "{name}: it still sinks with {:.1}", out.dragon.velocity.y);
            }
            let lost = (from - out.dragon.position.y) as f32 / out.anatomy.size;
            println!("{:.0} kg, {fast:.1} units: {name}, out after {time:.1} s and {lost:.0} sizes", out.anatomy.mass);
            assert!(lost < 60.0 && widest > 0.8, "{name}: {lost:.0} sizes lost, wings {widest:.2} open");
        }
    }
}

#[test]
fn nothing_stands_in_the_air_above_a_cliff() {
    /// A step of 100 metres.
    struct Cliff;
    impl Around for Cliff {
        fn floor(&self, p: DVec3) -> Floor {
            let height = (-p.z * 50.0).clamp(-100.0, 0.0);
            let up = if height > -100.0 && height < 0.0 { Vec3::new(0.0, 0.02, 1.0).normalize() } else { Vec3::Y };
            Floor { height, up }
        }
    }
    for share in SHARES {
        // It comes from the low side, and flies in high over the edge.
        let mut trial = Trial::new(share, Some(40.0));
        trial.dragon.position.z = 60.0;
        for _ in 0..trial.ticks(4.0) {
            trial.tick_over(&Cliff, Steer { aim: NORTH, ahead: 1.0, ..Default::default() });
            assert!(trial.dragon.hit == 0.0, "it hits the air at {}", trial.dragon.position);
        }
        assert!(trial.dragon.position.z < -20.0);
    }
}

#[test]
fn whoever_flies_without_a_player_never_flies_into_the_ground() {
    for share in SHARES {
        let mut trial = Trial::new(share, Some(0.0));
        trial.dragon.position.y = f64::from(60.0 * trial.anatomy.size);
        let down = Steer { aim: Vec3::new(0.0, -0.9, -0.44), ahead: 1.0, ..Default::default() };
        let mut wary = Wary::default();
        for _ in 0..trial.ticks(25.0) {
            let mut steer = down;
            wary.past(&trial.poses.feel, &trial.dragon, &trial.anatomy, &Plain, &mut steer);
            trial.tick(steer);
            assert!(trial.dragon.hit == 0.0, "{:.0} kg hits the ground with {:.1} m/s", trial.anatomy.mass, trial.dragon.hit);
        }
        let high = trial.dragon.above * trial.anatomy.span / trial.anatomy.size;
        println!("{:.0} kg flies {high:.1} sizes above the ground", trial.anatomy.mass);
        assert!(high < 6.0 && trial.dragon.mode == Mode::Air);
    }
}

#[test]
fn it_can_change_to_its_reflexes_and_back_at_any_time() {
    let mind = Mind::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data/flight.mind")).unwrap();
    for share in SHARES {
        let mut trial = Trial::new(share, Some(3000.0));
        let least = unit(&trial.anatomy);
        for part in 0..24u32 {
            let turn = Quat::from_rotation_y(0.7 * part as f32);
            let steer = Steer { aim: turn * NORTH, ahead: (part % 3) as f32 * 0.5, up: 0.0, burst: part % 5 == 0, ..Default::default() };
            for i in 0..trial.ticks(1.0 + 0.37 * (part % 4) as f32) {
                if part % 2 == 0 {
                    trial.tick(steer);
                    continue;
                }
                let goal = steer.goal(&trial.dragon, &trial.anatomy, &trial.poses.feel);
                if i.is_multiple_of(2) {
                    mind.decide(&mut trial.dragon, &trial.anatomy, &goal);
                }
                trial.dragon.step(&trial.anatomy, &Plain, &goal);
            }
            let up = (trial.dragon.turn * Vec3::Y).y;
            assert!(up > 0.0, "after {part} changes: {up:.2} upright");
        }
        trial.go(5.0, Steer { aim: NORTH, ahead: 1.0, ..Default::default() });
        let speed = trial.dragon.velocity.dot(NORTH) / least;
        assert!(speed > 6.0, "{speed:.1} units fast in the end");
        assert!(trial.dragon.mode == Mode::Air && trial.dragon.position.y > 2000.0);
    }
}

/// Radians that the head points to the right of the trunk.
fn head(trial: &Trial) -> f32 {
    let places = trial.dragon.places(&trial.anatomy);
    let ahead = |body: usize| (places.turn[body] * Vec3A::NEG_Z).with_y(0.0).normalize();
    ahead(PELVIS).cross(ahead(SKULL)).y.asin()
}

#[test]
fn the_young_are_livelier_than_adults() {
    let trot = Steer { aim: NORTH, walk: NORTH, ..Default::default() };
    let still = Steer { aim: NORTH, ..Default::default() };
    // Steps in the time of its size, how far it bounces compared with its legs, and how far it looks around.
    let [grown, old, juvenile, hatchling] = [1.0, 0.5, 0.2, HATCHLING / ADULT].map(|share| {
        let mut trial = Trial::new(share, None);
        trial.go(5.0, trot);
        let steps = trial.dragon.legs.pace * trial.anatomy.pace;
        let highs = trial.go(5.0, trot).into_iter().map(|pose| pose.position.y as f32 / trial.anatomy.stand);
        let (low, high) = highs.fold((f32::MAX, f32::MIN), |(low, high), now| (low.min(now), high.max(now)));
        trial.go(6.0, still);
        let mut looks = 0.0f32;
        for _ in 0..trial.ticks(20.0) {
            trial.tick(still);
            looks = looks.max(head(&trial).abs());
            assert!(trial.dragon.velocity.length() < 0.02 && trial.dragon.legs.planted() == 4, "it can't stand still");
        }
        println!("{:.0} kg: {steps:.2} steps, bounces {:.3}, looks {looks:.2}", trial.anatomy.mass, high - low);
        [steps, high - low, looks]
    });
    for i in 0..3 {
        assert!(grown[i] < old[i] && old[i] < juvenile[i] && juvenile[i] < hatchling[i] * 1.02, "number {i} doesn't change with age");
    }
    assert!(grown[2] < 0.03, "an adult looks where it should");
    assert!(juvenile[0] > 1.1 * grown[0] && juvenile[1] > 1.8 * grown[1] && juvenile[2] > 0.3);
}
