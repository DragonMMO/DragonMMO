//! Eyes for whoever flies without a player: they see the land ahead and steer clear of it.
//!
//! Nothing of this is in the dragon itself. Where a player flies it, it goes where they steer, into the ground too.
//! The mind of an opponent uses this to change what it wants before it sends that, as a careful player would.

use dragon_core::glam::{DVec3, Quat, Vec3};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{Anatomy, NECK};
use crate::dragon::{Around, Dragon, Mode};
use crate::pilot::{Steer, unit};
use crate::soar::{NADIR, bends};

/// The steepest climb over something, in radians.
const ZENITH: f32 = 1.1;
/// How far below its shoulders nothing should be when it pulls out of a fast dive, when it flies on level, and when
/// it wants to be low, in sizes.
const MARGIN: f32 = 3.8;
const NEAR: f32 = 3.2;
const LOW: f32 = 2.9;

fn room(speed: f32) -> f32 {
    lerp(LOW, MARGIN, smoothstep(9.0, 12.0, speed))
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
    pub fn past(&mut self, dragon: &Dragon, anatomy: &Anatomy, around: &impl Around, steer: &mut Steer) {
        let now = dragon.velocity / unit(anatomy);
        let speed = now.length();
        if dragon.mode != Mode::Air {
            *self = Self::default();
            return;
        }
        let chest = dragon.position + dragon.places(anatomy).at[NECK].as_dvec3();
        let low = if steer.up < -0.1 { 1.0 } else { steer.ahead.clamp(0.0, 1.0) * smoothstep(0.03, 0.15, -steer.aim.y) };
        let sight = Sight::new(dragon, anatomy, around, chest, low);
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
        } else if dragon.above * anatomy.span < 3.4 * anatomy.size && steer.up < 0.3 {
            // Its wings need room to beat.
            steer.up = 0.3;
        }
    }
}

/// Points ahead at which it looks for something in its way.
const LOOKS: usize = 48;
/// The steepest climb over something ahead before it turns to the side, in radians, and the one from which on
/// it goes straight again.
const VEERS: [f32; 2] = [0.58, 0.32];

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
    fn new(dragon: &Dragon, anatomy: &Anatomy, around: &impl Around, chest: DVec3, low: f32) -> Self {
        let (unit, size) = (unit(anatomy), anatomy.size);
        let flat = dragon.velocity.with_y(0.0);
        let speed = (dragon.velocity.length() / unit).max(3.0);
        // It doesn't count on all of its strength.
        let round = size * speed * speed / (0.72 * bends(speed));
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
            margin: (room(speed) + (NEAR - LOW) * (1.0 - low) * smoothstep(12.0, 9.0, speed)) * size,
            here: 0.0,
        };
        this.here = this.below(around, chest)[0];
        this
    }

    /// Metres between the height of its shoulders and what is below a point, and how many should be free
    /// there. On a steep slope the ground is as close to the side as it is below.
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
