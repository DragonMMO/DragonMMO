//! Dragons that drink from a level pool, at its shore, in it, and while they swim.

use dragon_core::glam::{DVec3, Vec3};
use flight::anatomy::{ADULT, HATCHLING, NECK};
use flight::drink::{reach, root};
use flight::pilot::unit;
use flight::{Anatomy, Around, Dragon, Drink, Floor, Mode, Pose, Poses, Steer};

const NORTH: Vec3 = Vec3::NEG_Z;
const DT: f32 = 1.0 / 60.0;
/// Dragons of all ages, as shares of the weight of an adult.
const SHARES: [f32; 4] = [HATCHLING / ADULT, 0.2, 0.5, 1.0];

/// Land in the south, and water in the north. The ground goes down evenly, and is as high as the water at z = 0.
struct Shore(f64);

impl Around for Shore {
    fn floor(&self, p: DVec3) -> Floor {
        Floor { height: p.z * self.0, up: Vec3::new(0.0, 1.0, -self.0 as f32).normalize() }
    }
    fn water(&self, p: DVec3) -> Option<f64> {
        (p.z < 0.0).then_some(0.0)
    }
}

struct Play {
    poses: Poses,
    anatomy: Anatomy,
    shore: Shore,
    dragon: Dragon,
    drink: Drink,
    time: f32,
    /// The fastest joint of neck and head in radians, and how quickly that changes, in the pace of the dragon.
    quick: f32,
    jerks: f32,
    before: [f32; 7],
    rates: [f32; 7],
    /// How high the lips are above its position before it drinks.
    high: f64,
}

impl Play {
    /// It stands so many sizes away from the water, on ground that rises so much for each metre.
    fn new(share: f32, away: f32, steep: f64) -> Self {
        let poses =
            Poses::new(&defs::Definitions::read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"))).unwrap());
        let anatomy = Anatomy::new(share * ADULT);
        let shore = Shore(steep);
        let back = f64::from(away * anatomy.size + root(&anatomy)[1]);
        let dragon = Dragon::standing(&anatomy, DVec3::new(0.0, back * steep, back), NORTH);
        let mut play = Self {
            poses,
            anatomy,
            shore,
            dragon,
            drink: Drink::default(),
            time: 0.0,
            quick: 0.0,
            jerks: 0.0,
            before: [0.0; 7],
            rates: [0.0; 7],
            high: 0.0,
        };
        play.wait(3.0, None, Vec3::ZERO);
        play.high = play.lips().y - play.dragon.position.y;
        (play.time, play.quick, play.jerks) = (0.0, 0.0, 0.0);
        play
    }

    fn tick(&mut self, pool: Option<DVec3>, walk: Vec3) {
        let mut goal = Steer { aim: NORTH, walk, ..Default::default() }.goal(&self.dragon, &self.anatomy, &self.poses.feel);
        self.dragon.drink(&self.anatomy, &mut self.drink, pool, &mut goal);
        self.dragon.soar(&self.anatomy, &self.poses, &self.shore, &goal);
        self.time += DT;
        let pace = self.anatomy.pace;
        for i in 0..7 {
            let angle = self.dragon.angles[NECK + i];
            let rate = (angle - self.before[i]) / DT * pace;
            self.quick = self.quick.max(rate.abs());
            self.jerks = self.jerks.max((rate - self.rates[i]).abs() / DT * pace);
            (self.before[i], self.rates[i]) = (angle, rate);
        }
    }

    fn wait(&mut self, paces: f32, pool: Option<DVec3>, walk: Vec3) {
        for _ in 0..(paces * self.anatomy.pace / DT) as usize {
            self.tick(pool, walk);
        }
    }

    fn lips(&self) -> DVec3 {
        self.dragon.position + self.dragon.lips(&self.anatomy).as_dvec3()
    }

    /// The place on the water that is at ease in front of it, or the first one that is deep enough.
    fn pool(&self) -> DVec3 {
        let neck = self.dragon.position.z - f64::from(root(&self.anatomy)[1]);
        let high = (self.dragon.position.y as f32 - self.anatomy.stand).min(0.2 * self.anatomy.size) + root(&self.anatomy)[0];
        let easy = reach(&self.anatomy, high).expect("it can't get down there")[0];
        DVec3::new(0.0, 0.0, (neck - f64::from(easy)).min(-0.6 * f64::from(self.anatomy.size)))
    }
}

/// Runs a test for dragons of all ages.
fn each(test: impl Fn(f32) + Sync) {
    std::thread::scope(|s| {
        for share in SHARES {
            let test = &test;
            s.spawn(move || test(share));
        }
    });
}

#[test]
fn all_ages_get_their_lips_into_the_water_and_drink_in_dips() {
    each(|share| {
        // The young look around now and then, and that is quicker.
        let mut idle = Play::new(share, 0.6, 0.15);
        idle.wait(40.0, None, Vec3::ZERO);
        for (away, steep, side) in
            [(0.6, 0.15, 0.0), (3.0, 0.15, 0.0), (0.6, 0.3, 0.0), (-1.5, 0.12, 0.0), (0.6, 0.15, 1.6), (2.0, 0.15, -3.0)]
        {
            let mut play = Play::new(share, away, steep);
            let pool = play.pool() + DVec3::X * f64::from(side * play.anatomy.size);
            let (size, pace) = (f64::from(play.anatomy.size), play.anatomy.pace);
            let (mut first, mut wet) = (0.0, 0);
            while play.time < 40.0 * pace {
                play.tick(Some(pool), Vec3::ZERO);
                if !play.drink.drinks() {
                    continue;
                }
                if wet == 0 {
                    first = play.time / pace;
                }
                wet += 1;
                let lips = play.lips();
                assert!((-0.12..-0.02).contains(&(lips.y / size)), "{share} {away}: lips at {:.3}", lips.y / size);
                assert!((lips - pool).length() < 0.35 * size, "{share} {away}: {lips} and not {pool}");
                let mut pose = play.dragon.pose();
                play.drink.show(&mut pose);
                assert!(pose.gulps[1] > 0.3 && pose.gape < 0.3);
            }
            let wet = wet as f32 * DT / play.time;
            println!(
                "{share:.2} {away} {side}: {first:.1} pace, {wet:.2} wet, {} dips, quick {:.2}, jerks {:.1}",
                play.drink.dips(),
                play.quick,
                play.jerks
            );
            assert!(play.quick < idle.quick.max(0.9) + 0.1 && play.jerks < idle.jerks.max(4.0) + 0.5, "{share} {away} {side} isn't smooth");
            assert!(first < 7.0 && wet > 0.35 && (2..=6).contains(&play.drink.dips()));
            assert!(play.dragon.mode == Mode::Ground && play.dragon.velocity.length() < 0.05 * unit(&play.anatomy));
        }
    });
}

/// What the whole body did in one tick, compared with the one before, in the pace of the dragon.
fn moves(play: &Play, before: &Pose, now: &Pose) -> f32 {
    let far = |a: f32, b: f32| (a - b).abs() / DT * play.anatomy.pace;
    now.angles.iter().zip(&before.angles).map(|(a, b)| far(*a, *b)).fold(0.0, f32::max)
}

#[test]
fn whoever_walks_away_or_has_enough_lifts_the_head_without_a_jump() {
    each(|share| {
        // At any moment: on its way down, with the first gulp, in the middle of it, and with its head up.
        for (i, after) in [1.2, 2.6, 5.0, 9.0, 12.0].into_iter().enumerate() {
            for walk in [Vec3::ZERO, Vec3::Z] {
                let mut play = Play::new(share, 0.6, 0.15);
                let pool = play.pool();
                play.wait(after, Some(pool), Vec3::ZERO);
                let mut before = play.dragon.pose();
                let (mut most, start) = (0.0f32, play.time);
                while play.time < start + 12.0 * play.anatomy.pace {
                    play.tick(None, walk);
                    let now = play.dragon.pose();
                    most = most.max(moves(&play, &before, &now));
                    before = now;
                }
                println!("{share:.2} stops {i} {}: {most:.2}", walk.z);
                assert!(!play.drink.busy(), "{share} {after} {walk}: {:?}", play.drink);
                // Legs that walk are quicker than that.
                assert!(walk != Vec3::ZERO || most < 2.4, "{share} {after}: {most}");
                let head = play.lips().y - play.dragon.position.y;
                let size = f64::from(play.anatomy.size);
                assert!(head > play.high - 0.35 * size, "{share} {after} {walk}: the head stays at {head:.2} and not {:.2}", play.high);
            }
        }
    });
}

#[test]
fn it_drinks_while_it_swims() {
    each(|share| {
        let mut play = Play::new(share, -12.0, 0.5);
        play.dragon = Dragon::flying(DVec3::new(0.0, 0.4, -14.0 * f64::from(play.anatomy.size)), NORTH, Default::default());
        play.wait(14.0, None, Vec3::ZERO);
        assert_eq!(play.dragon.mode, Mode::Water);
        let size = f64::from(play.anatomy.size);
        let [high, ahead] = root(&play.anatomy);
        let mut wet = 0;
        (play.time, play.quick, play.jerks) = (0.0, 0.0, 0.0);
        while play.time < 30.0 * play.anatomy.pace {
            // As the simulation finds it: straight ahead of where it floats now.
            let way = play.dragon.ahead().with_y(0.0).normalize();
            let neck = play.dragon.position + (way * ahead).as_dvec3();
            let above = play.dragon.position.y as f32 - play.anatomy.stand + high;
            let pool = reach(&play.anatomy, above).map(|[easy, _]| (neck + (way * easy).as_dvec3()).with_y(0.0));
            play.tick(pool, Vec3::ZERO);
            if play.drink.drinks() {
                wet += 1;
                let low = play.lips().y / size;
                assert!((-0.20..0.02).contains(&low), "{share}: lips at {low:.3}");
            }
            assert_eq!(play.dragon.mode, Mode::Water);
        }
        let wet = wet as f32 * DT / play.time;
        println!("{share:.2} swims: {wet:.2} wet, {} dips, quick {:.2}, jerks {:.1}", play.drink.dips(), play.quick, play.jerks);
        assert!(wet > 0.35 && play.drink.dips() >= 2 && play.quick < 0.8 && play.jerks < 5.0);
    });
}
