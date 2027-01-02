//! Eyes for whoever flies without a player: they see the land ahead and steer clear of it.
//!
//! Nothing of this is in the dragon itself. Where a player flies it, it goes where they steer, into the ground too.
//! The mind of an opponent uses this to change what it wants before it sends that, as a careful player would.

use defs::{FlightFeel, OpponentMind};
use dragon_core::glam::{DVec3, Quat, Vec3};
use dragon_core::{TICK, lerp, smoothstep};
use flight::anatomy::NECK;
use flight::pilot::unit;
use flight::soar::bends;
use flight::{Anatomy, Around, Dragon, Mode, Steer};
use serde::{Deserialize, Serialize};

/// The steepest way down that it looks at, in radians. The steepest that anyone flies is in the ontology.
const NADIR: f32 = 1.4; // fixed: what its eyes look at, and not how anyone flies
/// The steepest climb over something, in radians.
const ZENITH: f32 = 1.1; // fixed: the same

/// Sizes below its shoulders that should be free at a speed.
// fixed: from which speed on it is in a fast dive
fn room(rules: &OpponentMind, speed: f32) -> f32 {
    lerp(rules.low_margin, rules.dive_margin, smoothstep(9.0, 12.0, speed))
}

/// What it remembers of the land ahead.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wary {
    /// The steepest way down, in radians, from which it can still pull out above all that lies ahead. More than 0 has
    /// to climb.
    escape: f32,
    /// The side to which it gets around something that is too high for that: 1 is left, -1 is right.
    veer: f32,
}

impl Default for Wary {
    fn default() -> Self {
        Self { escape: -NADIR, veer: 0.0 }
    }
}

impl Wary {
    /// Changes a wish so that it leads past the land: over it, or around it if it is fast and that is too high.
    /// Call it in each tick.
    // fixed: how it looks around and when it turns aside. How much room it wants is in the ontology
    pub fn past(
        &mut self,
        (rules, feel): (&OpponentMind, &FlightFeel),
        dragon: &Dragon,
        anatomy: &Anatomy,
        around: &impl Around,
        steer: &mut Steer,
    ) {
        let now = dragon.velocity / unit(anatomy);
        let speed = now.length();
        if dragon.mode != Mode::Air {
            *self = Self::default();
            return;
        }
        let chest = dragon.position + dragon.places(anatomy).at[NECK].as_dvec3();
        let low = if steer.up < -0.1 { 1.0 } else { steer.ahead.clamp(0.0, 1.0) * smoothstep(0.03, 0.15, -steer.aim.y) };
        let sight = Sight::new((rules, feel), dragon, anatomy, around, chest, low);
        let to = steer.aim.with_y(0.0).normalize_or(sight.way);
        let sees = sight.escape(around, sight.way.cross(to).y.atan2(sight.way.dot(to)));
        // A thin rock slips between the points that it looks at, so it remembers one for a moment.
        self.escape = sees.max(self.escape - 0.45 * TICK as f32 / anatomy.pace);
        if speed < 8.5 || self.escape < VEERS[usize::from(self.veer != 0.0)] {
            self.veer = 0.0;
        } else {
            let [left, right] = [1.0, -1.0].map(|side| if self.veer == -side { ZENITH } else { sight.escape(around, 1.7 * side) });
            let (side, best) = if left < right || (left == right && sight.turns > 0.0) { (1.0, left) } else { (-1.0, right) };
            self.veer = if self.veer != 0.0 || best < self.escape - 0.1 { side } else { 0.0 };
            if self.veer != 0.0 {
                self.escape = self.escape.min(best.max(-0.3));
            }
        }

        // The steeper it has to climb, the slower it gets, so the slow only level off.
        let least = self.escape.min(1.2 * smoothstep(4.0, 7.0, speed));
        if speed > 4.0 && steer.ahead > 0.0 {
            let turn = sight.way.cross(to).y.atan2(sight.way.dot(to));
            let turns = if self.veer == 0.0 { turn } else { self.veer * (self.veer * turn).max(1.2) };
            let slope = steer.aim.y.clamp(-1.0, 1.0).asin().max(least);
            steer.aim = Quat::from_rotation_y(turns - turn) * to * slope.cos() + Vec3::Y * slope.sin();
            if least > -0.3 {
                steer.up = steer.up.max(0.0);
            }
        } else if dragon.above * anatomy.span < rules.beat_room * anatomy.size && steer.up < 0.3 {
            // Its wings need room to beat.
            steer.up = 0.3;
        }
    }
}

/// Points ahead at which it looks for something in its way.
const LOOKS: usize = 48;
/// The steepest climb over something ahead before it turns to the side, in radians, and the one from which on
/// it goes straight again.
const VEERS: [f32; 2] = [0.58, 0.32]; // fixed: what its eyes look at

/// What a fast dragon needs to know to miss the land.
struct Sight {
    chest: DVec3,
    /// The level way that it flies.
    way: Vec3,
    /// Whether it already leans into a turn, and to which side.
    turns: f32,
    /// Metres that it flies on before it pulls out, the radius of its path when it does, and how far it looks.
    straight: f32,
    round: f32,
    far: f32,
    /// Metres that its speed can lift it before it gets too slow.
    lift: f32,
    /// How much of the height of a tree counts, and metres to the side in which trees do.
    trees: f32,
    reach: f32,
    /// Metres that should be free below its shoulders, and those that are.
    margin: f32,
    here: f32,
}

impl Sight {
    // fixed: how far it looks, and that it doesn't count on all it can do
    fn new(
        (rules, feel): (&OpponentMind, &FlightFeel),
        dragon: &Dragon,
        anatomy: &Anatomy,
        around: &impl Around,
        chest: DVec3,
        low: f32,
    ) -> Self {
        let (unit, size) = (unit(anatomy), anatomy.size);
        let flat = dragon.velocity.with_y(0.0);
        let speed = (dragon.velocity.length() / unit).max(3.0);
        // It doesn't count on all of its strength.
        let round = size * speed * speed / (0.72 * bends(feel, speed));
        let straight = 0.8 * anatomy.pace * speed * unit;
        let reach = 4.0 + 1.5 * size;
        // Whoever is deep between the trees already can't stay above them.
        let over = around.tree(chest, reach).is_none_or(|top| top < chest.y + f64::from(4.0 * size));
        let mut this = Self {
            chest,
            way: flat.normalize_or(dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z)),
            turns: dragon.leans(),
            straight,
            round,
            far: (straight + 2.2 * round).min(260.0 * size),
            lift: 0.4 * (speed * speed - 36.0).max(0.0) * size,
            trees: if !over {
                0.0
            } else {
                // Whoever goes down on purpose may fly between trees. Only from a dive it pulls out above them.
                lerp(smoothstep(6.5, 8.5, speed), smoothstep(9.0, 10.5, speed), low)
            },
            reach,
            margin: (room(rules, speed) + (rules.near_margin - rules.low_margin) * (1.0 - low) * smoothstep(12.0, 9.0, speed)) * size,
            here: 0.0,
        };
        this.here = this.below(around, chest)[0];
        this
    }

    /// Metres between the height of its shoulders and what is below a point, and how many should be free
    /// there. On a steep slope the ground is as close to the side as it is below.
    // fixed: a slope so steep that it is a wall
    fn below(&self, around: &impl Around, p: DVec3) -> [f32; 2] {
        let ground = around.floor(p);
        let wet = around.water(p).filter(|level| *level > ground.height);
        let (floor, steep) = wet.map_or((ground.height, ground.up.y.max(0.35)), |level| (level, 1.0));
        let tree = if self.trees > 0.0 { around.tree(p, self.reach) } else { None };
        let top = tree.map_or(floor, |top| floor + (top - floor).max(0.0) * f64::from(self.trees));
        [(self.chest.y - top) as f32, self.margin / steep]
    }

    /// The steepest way down, in radians, from which it can still pull out above ground, water and trees. More
    /// than 0 has to climb. It tries a short way straight on and then the arc of a pull-out, against the land
    /// along its path. Meanwhile it turns to the left by `to` radians.
    // fixed: the points at which it looks, closer together where it is near
    fn escape(&self, around: &impl Around, to: f32) -> f32 {
        let (mut p, mut way, mut last, mut turned) = (self.chest, self.way, 0.0, 0.0f32);
        let seen: [[f32; 2]; LOOKS] = std::array::from_fn(|i| {
            let x = self.far * ((i + 1) as f32 / LOOKS as f32).powf(1.3);
            let step = x - last;
            // It has to lean over first.
            let leans = self.straight * (1.6 - 1.6 * (self.turns * to.signum()).clamp(0.0, 1.0));
            let turn = if x > leans { (step / (1.3 * self.round)).min(to.abs() - turned) } else { 0.0 };
            turned += turn;
            way = Quat::from_rotation_y(turn * to.signum()) * way;
            p += (way * step).as_dvec3();
            last = x;
            // It wants more and more room below, but not at once.
            let [free, margin] = self.below(around, p);
            [x, free - lerp(self.here.min(margin), margin, (x / self.round).min(1.0))]
        });
        let (highest, steepest) = (ZENITH.sin(), ZENITH.tan());
        let clears = |from: f32| {
            let (sin, cos) = from.sin_cos();
            seen.iter().all(|&[x, room]| {
                let before = (self.straight * cos).min(x);
                let bent = (sin + (x - before) / self.round).min(highest);
                let along = self.round * (bent - sin).max(0.0);
                let up = self.round * (cos - (1.0 - bent * bent).sqrt()) + (x - before - along).max(0.0) * steepest;
                (before * sin / cos + up).min(self.lift) + room >= 0.0
            })
        };
        let (mut low, mut high) = (-NADIR, ZENITH);
        if clears(low) {
            return low;
        }
        for _ in 0..9 {
            let middle = 0.5 * (low + high);
            if clears(middle) { high = middle } else { low = middle }
        }
        high
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use flight::anatomy::{ADULT, HATCHLING};
    use flight::{Floor, Poses};

    use super::*;

    /// Dragons of all ages, as shares of the weight of an adult.
    const SHARES: [f32; 4] = [HATCHLING / ADULT, 0.2, 0.5, 1.0];

    struct Plain;

    impl Around for Plain {
        fn floor(&self, _: DVec3) -> Floor {
            Floor { height: 0.0, up: Vec3::Y }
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

    /// A dragon that flies north with careful eyes.
    struct Trial {
        rules: OpponentMind,
        poses: Poses,
        anatomy: Anatomy,
        dragon: Dragon,
        wary: Wary,
    }

    impl Trial {
        /// So many metres high for its size.
        fn new(share: f32, high: impl Fn(&Anatomy) -> f32) -> Self {
            let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/data");
            let defs = defs::Definitions::read(&data).unwrap();
            let anatomy = Anatomy::new(share * ADULT);
            let dragon = Dragon::flying(DVec3::Y * f64::from(high(&anatomy)), Vec3::NEG_Z * (7.0 * unit(&anatomy)), Quat::IDENTITY);
            Self { rules: defs.opponent_mind, poses: Poses::new(&defs), anatomy, dragon, wary: Wary::default() }
        }

        fn tick(&mut self, around: &impl Around, mut steer: Steer) {
            let Self { rules, poses, anatomy, dragon, wary } = self;
            wary.past((rules, &poses.feel), dragon, anatomy, around, &mut steer);
            let goal = steer.goal(dragon, anatomy, &poses.feel);
            dragon.soar(anatomy, poses, around, &goal);
        }

        /// Smaller ones do everything faster.
        fn ticks(&self, seconds: f32) -> usize {
            (seconds * self.anatomy.size.sqrt() / TICK as f32) as usize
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
                let mut trial = Trial::new(share, |_| 260.0);
                trial.dragon.position += DVec3::new(f64::from(part(0.732)) * 500.0, 0.0, f64::from(part(0.325)) * 500.0);
                // Some never look up again, and others do it after a while.
                let looks_up = if i % 2 == 0 { f32::MAX } else { 2.0 + 3.0 * part(0.255) };
                let mut hit = 0.0f32;
                for tick in 0..trial.ticks(9.0) {
                    let late = tick as f32 * TICK as f32 > looks_up * trial.anatomy.size.sqrt();
                    trial.tick(&Hills, Steer { aim: way(if late { 0.0 } else { steep }), ahead: 1.0, ..Default::default() });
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
    fn whoever_flies_without_a_player_never_flies_into_the_ground() {
        for share in SHARES {
            let mut trial = Trial::new(share, |anatomy| 60.0 * anatomy.size);
            let down = Steer { aim: Vec3::new(0.0, -0.9, -0.44), ahead: 1.0, ..Default::default() };
            for _ in 0..trial.ticks(25.0) {
                trial.tick(&Plain, down);
                assert!(trial.dragon.hit == 0.0, "{:.0} kg hits the ground with {:.1} m/s", trial.anatomy.mass, trial.dragon.hit);
            }
            let high = trial.dragon.above * trial.anatomy.span / trial.anatomy.size;
            println!("{:.0} kg flies {high:.1} sizes above the ground", trial.anatomy.mass);
            assert!(high < 6.0 && trial.dragon.mode == Mode::Air);
        }
    }
}
