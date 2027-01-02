//! Room for the wings: they keep out of ground, water and rock.
//!
//! A wing is much longer than the body is high, so whoever leans over close to the ground, or flies along a
//! cliff, would cut through it. This looks at the land beside the dragon, and beside where it is a moment
//! later. From that follow how far it may lean, how low each wing may go, and how far it may reach out. The
//! path stays as the player wants it, but for one thing: to stand in the air it needs both wings.

use dragon_core::glam::{DVec3, Quat, Vec3, Vec3A};
use dragon_core::{lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{ACROSS, ARM, Anatomy, CHEST, ELBOW, ELBOW_FOLD, FINGERS, HAND, NECK, SHOULDER, WING, WRIST, mirror, mirror_axis};
use crate::dragon::{Around, Dragon};
use crate::poses::Key;
use crate::soar::{RAISED, Spring};
use crate::tree::{Places, turned};

/// Sizes from the shoulder to the tip of a wide wing, and those behind it where the skin ends.
const LONG: f32 = 7.2;
const BEHIND: f32 = 3.3;
/// Sizes that the tip and the skin behind the arm hang below the line of the arm.
const DROOPS: [f32; 2] = [0.9, 1.3];
/// Sizes that stay free around a wing.
const FREE: f32 = 0.55;
/// Shares of the length of a wing at which it looks at the land.
const STATIONS: [f32; 4] = [0.30, 0.58, 0.84, 1.10];
/// When it looks there, in the time of its pace.
const SOON: [f32; 3] = [0.7, 1.5, 2.6];
/// Degrees that an arm points up from the back at least and at most, and those that still look at ease.
const LOWEST: f32 = -60.0;
const HIGHEST: f32 = 56.0;
const EASY: f32 = 24.0;
/// How far the wing still reaches when it is folded for this, as a share of its length.
const SHORTEST: f32 = 0.22;
/// How steep the land beside it has to be until it folds a wing as soon as it lifts it, as metres up for each metre
/// to the side. Above level ground a closed wing would only hang down behind it.
const WALLS: [f32; 2] = [0.6, 1.6];
/// Sizes from the shoulder at which a wing is so close to the body that lifting it changes nothing.
const ROOTS: f32 = 1.7;
/// Sizes that stay free around the points of a wing as they are now, and how much later it looks there again.
const CLOSE: f32 = 0.55;
const NEXT: f32 = 0.25;
/// How steep the way to its shoulders may rise until it can't go there, as metres up for each metre ahead.
const STEEP: f32 = 0.9;
/// Radians that it leans away from what is beside it at most.
const AWAY: f32 = 0.22;
/// How far a wing reaches out that has hit something.
const SHUT: f32 = 0.38;
/// The lowest point of a strong beat, in degrees. How much of the way from the highest one down to it a wide wing needs
/// beside a cliff for its beat to hold anything up, and to hold up its side as well as ever. And the same for how far it
/// reaches out.
const DEEPEST: f32 = -26.0;
const BEATS: [f32; 2] = [0.12, 0.30];
const HOLDS: [f32; 2] = [0.40, 0.65];

/// What the land beside it leaves to its wings. The right one comes first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Room {
    /// Degrees that each arm has to point up from the back.
    least: [Spring; 2],
    /// How far each wing may reach out, up to 1.
    reach: [Spring; 2],
    /// Radians that it may lean to its left, less than 0, and to its right.
    leans: [Spring; 2],
}

impl Default for Room {
    fn default() -> Self {
        Self { least: [Spring::still(LOWEST); 2], reach: [Spring::still(1.0); 2], leans: [Spring::still(-1.6), Spring::still(1.6)] }
    }
}

/// The land beside one wing: how high it is at each station, in sizes above the shoulder.
type Slope = [f32; STATIONS.len()];

/// How high the land is so many sizes away from the shoulder.
fn high(land: &Slope, out: f32) -> f32 {
    let at = out / LONG;
    let next = STATIONS.iter().position(|&station| station > at).unwrap_or(STATIONS.len() - 1).max(1);
    let (a, b) = (STATIONS[next - 1], STATIONS[next]);
    lerp(land[next - 1], land[next], ((at - a) / (b - a)).clamp(0.0, 1.0))
}

/// How much the land beside a wing is like a wall, from 0 to 1.
fn walls(land: &Slope) -> f32 {
    let steepest = (1..land.len()).map(|i| (land[i] - land[i - 1]) / ((STATIONS[i] - STATIONS[i - 1]) * LONG)).fold(0.0, f32::max);
    smoothstep(WALLS[0], WALLS[1], steepest)
}

/// The first of all shares from 0 to 1 from which on something fits.
fn least(fits: impl Fn(f32) -> bool) -> f32 {
    let (mut low, mut most) = (0.0, 1.0);
    for _ in 0..8 {
        let middle = 0.5 * (low + most);
        if fits(middle) { most = middle } else { low = middle }
    }
    most
}

/// What a wing does: degrees that the arm points up from the back, and how far it reaches out.
#[derive(Clone, Copy)]
struct Bent {
    up: f32,
    reach: f32,
}

impl Bent {
    const FREE: Self = Self { up: LOWEST, reach: 1.0 };

    /// A share of all that it can do. `wall` says how much it folds for it, from 0 to 1.
    fn new(share: f32, wall: f32) -> Self {
        let up = if share < 0.5 { lerp(LOWEST, EASY, share / 0.5) } else { lerp(EASY, HIGHEST, (share - 0.5) / 0.5) };
        Self { up, reach: lerp(1.0, SHORTEST, smoothstep(lerp(0.85, 0.5, wall), 1.0, share)) }
    }

    /// Whether a wing like this is out of the land. `lean` is how far its side of the back points down, in radians, and
    /// `hangs` how many sizes its skin hangs below the line of the arm.
    fn clears(self, land: &Slope, lean: f32, hangs: [f32; 2]) -> bool {
        let (sin, cos) = (self.up.to_radians() - lean).sin_cos();
        (1..=8).map(|i| LONG * self.reach * i as f32 / 8.0).filter(|&along| along > ROOTS).all(|along| {
            let hangs = hangs[0] + hangs[1] * along / LONG;
            along * sin - hangs - FREE >= high(land, along * cos.max(0.0) + FREE)
        })
    }

    /// The least that a wing has to do to stay out of the land.
    fn over(land: &Slope, lean: f32, hangs: [f32; 2]) -> Self {
        if Self::FREE.clears(land, lean, hangs) {
            return Self::FREE;
        }
        let wall = walls(land);
        Self::new(least(|share| Self::new(share, wall).clears(land, lean, hangs)), wall)
    }

    /// How well a wing can beat beside this land, from 0 to 1. Only a wall takes that away: it leaves no way down for a
    /// wide wing, which reaches out the farthest when it is level. How it leans doesn't count, or whoever tips over
    /// towards a wall would never get up again.
    fn beats(land: &Slope, hangs: [f32; 2]) -> f32 {
        let wall = walls(land);
        let passes = |share: f32| {
            let up = lerp(DEEPEST, HIGHEST, share);
            [up, up.max(0.0)].into_iter().all(|up| Self { up, reach: 1.0 }.clears(land, 0.0, hangs))
        };
        if wall == 0.0 || passes(0.0) {
            return 1.0;
        }
        lerp(1.0, smoothstep(BEATS[0], BEATS[1], 1.0 - least(passes)), wall)
    }

    fn and(self, other: Self) -> Self {
        Self { up: self.up.max(other.up), reach: self.reach.min(other.reach) }
    }
}

impl Room {
    /// Looks at the land beside it. `turns` is how fast its path turns to the left, `lean` how far it wants to
    /// lean to the right, and `low` how many sizes its shoulders are above the ground at least. Gives how well each wing
    /// can hold up its side of a dragon that stands in the air, from 0 to 1.
    #[allow(clippy::too_many_arguments)]
    pub fn look(&mut self, dragon: &Dragon, anatomy: &Anatomy, around: &impl Around, turns: f32, lean: f32, low: f32, dt: f32) -> [f32; 2] {
        let (size, pace) = (anatomy.size, anatomy.pace);
        let places = dragon.places(anatomy);
        let chest = dragon.position + places.at[NECK].as_dvec3();
        let trunk = places.turn[CHEST];
        let right = Vec3::from(trunk.x_axis).with_y(0.0).normalize_or(Vec3::X);
        let back = Vec3::Y.cross(right) * -1.0;
        let flat = dragon.velocity.with_y(0.0);

        // Where its shoulders are at some time, how far behind them it looks, and how it is turned there.
        let mut lines = [(chest, 0.0, 0.0); 2 + SOON.len()];
        lines[1].1 = BEHIND;
        let mut count = 2;
        for soon in SOON {
            let time = soon * pace;
            let half = 0.5 * turns * time;
            // Whoever stands in the air has the front of its wings there.
            let ahead = Quat::from_rotation_y(half) * (flat * time);
            let ahead = if ahead.length() < 1.6 * size { back * (-1.6 * size) } else { ahead };
            let p = chest + ahead.as_dvec3();
            let ground = around.surface(p.with_y(p.y + f64::from(size)));
            // It never gets to where a wall is in front of it.
            if (ground - chest.y) as f32 > STEEP * ahead.length() - low * size {
                break;
            }
            // And it will not fly into the ground there.
            let level = (p.y + f64::from(dragon.velocity.y * time)).min(p.y).max(ground + f64::from(low * size));
            lines[count] = (p.with_y(level), 0.0, 2.0 * half);
            count += 1;
        }

        let down = trunk.x_axis.y.clamp(-1.0, 1.0).asin();
        let mut wants = [Bent::FREE; 2];
        let mut flats = [f32::MIN; 2];
        let mut holds = [1.0f32; 2];
        for side in 0..2 {
            let out = [1.0, -1.0][side];
            // Right down is more than 0. It is on its way from the present lean to the one that it wants.
            let leans = (-down * out).max(lean * out);
            // The skin behind the arm hangs lower when the nose is up.
            let tips = (-trunk.z_axis.y).clamp(-1.0, 1.0).asin() + 0.7 * dragon.angles[WING[side] + ARM].max(0.0);
            let behind_it = [DROOPS[1] + BEHIND * tips.max(0.0).sin(), 0.0];
            for &(p, behind, turn) in &lines[..count] {
                let along = Quat::from_rotation_y(turn) * right * out;
                let land: Slope = STATIONS.map(|station| {
                    let far = station * LONG * size;
                    let up = f64::from(0.9 * far);
                    let q = p + (along * far + back * (behind * size)).as_dvec3() + DVec3::Y * up;
                    let above = (around.surface(q) - p.y) as f32 / size;
                    // Nobody can see the top of a rock from inside of it.
                    if above > 0.9 * far / size - 0.05 { above.max(3.0 * far / size) } else { above }
                });
                let hangs = if behind > 0.0 { behind_it } else { [0.0, DROOPS[0]] };
                wants[side] = wants[side].and(Bent::over(&land, leans, hangs));
                holds[side] = holds[side].min(Bent::beats(&land, hangs));
                let steepest = STATIONS
                    .iter()
                    .zip(&land)
                    .map(|(station, high)| (high + FREE + DROOPS[0]).atan2(station * LONG))
                    .fold(f32::MIN, f32::max);
                flats[side] = flats[side].max(steepest);
            }
            // That is a guess. This is where the wing is.
            let shoulder = places.at[WING[side]];
            let arm = (dragon.angles[WING[side]] + RAISED).to_degrees();
            for end in outline(dragon, anatomy, &places, side) {
                let q = dragon.position + (Vec3::from(end) + dragon.velocity * (NEXT * pace)).as_dvec3();
                let deep = (around.surface(q + DVec3::Y * f64::from(1.5 * size)) - q.y) as f32 / size + CLOSE;
                let far = (end - shoulder).dot(right.into()) * out / size;
                if deep > 0.0 && far > ROOTS {
                    let up = (arm + (deep / far).atan().to_degrees()).min(HIGHEST);
                    let reach = lerp(1.0, self.reach[side].at - 0.25, smoothstep(1.2, 2.2, deep)).max(SHORTEST);
                    wants[side] = wants[side].and(Bent { up, reach });
                }
            }
        }

        for side in 0..2 {
            let Bent { up, reach } = wants[side];
            // A blow shuts it all at once.
            let shut = dragon.crash.shut[side] > 0.0;
            let reach = if shut { reach.min(SHUT) } else { reach };
            // At once out of the way, and back with ease.
            let quick = if up > self.least[side].at { 12.0 } else { 1.8 };
            self.least[side].follow(up, quick / pace, 1.0, dt);
            let quick = if shut {
                14.0
            } else if reach < self.reach[side].at {
                7.0
            } else {
                1.6
            };
            self.reach[side].follow(reach, quick / pace, 1.0, dt);
        }
        // The lower wing may still point up from the back a little.
        let [mut most, mut least] = flats.map(|high| (EASY.to_radians() - high).max(-AWAY));
        least = -least;
        if least > most {
            (least, most) = (0.5 * (least + most), 0.5 * (least + most));
        }
        for (spring, aim, closer) in [(1usize, most, -1.0f32), (0, least, 1.0)] {
            let spring = &mut self.leans[spring];
            let quick = if (aim - spring.at) * closer > 0.0 { 6.0 } else { 2.0 };
            spring.follow(aim, quick / pace, 1.0, dt);
        }
        // One that is still folded from a blow can't beat either.
        std::array::from_fn(|side| holds[side] * smoothstep(HOLDS[0], HOLDS[1], self.reach[side].at))
    }

    /// How far it may lean to the right, for one that wants to lean so far.
    pub fn leans(&self, lean: f32) -> f32 {
        let [least, most] = [self.leans[0].at, self.leans[1].at];
        lean.min(most.max(least)).max(least.min(most))
    }

    /// Lifts and folds a wing as far as it has to.
    pub fn fit(&self, side: usize, key: &mut Key) {
        // A closed wing is beside the body.
        let wide = smoothstep(0.08, 0.45, key.open);
        const SOFT: f32 = 6.0;
        let least = self.least[side].at;
        let off = (key.up - least) / SOFT;
        let up = if off > 12.0 { key.up } else { least + SOFT * off.exp().ln_1p() };
        let lifted = smoothstep(0.0, 14.0, up - key.up) * wide;
        key.up = lerp(key.up, up, wide);
        // The hand hangs down on its way up. Not here.
        key.hand = lerp(key.hand, key.hand.max(2.0), lifted);
        key.pitch = lerp(key.pitch, key.pitch.min(6.0), lifted);
        let fold = folds(self.reach[side].at.clamp(SHORTEST, 1.0));
        key.elbow = key.elbow.min(fold);
        key.open = key.open.min(fold);
    }
}

/// How far a wing is open that reaches out so far.
fn folds(reach: f32) -> f32 {
    if reach < 0.86 { 0.93 * reach } else { lerp(0.80, 1.0, (reach - 0.86) / 0.14) }
}

/// The wrist and the tips of the four fingers of a wing, from the position of the dragon, as they are drawn.
pub(crate) fn outline(dragon: &Dragon, anatomy: &Anatomy, places: &Places, side: usize) -> [Vec3A; 5] {
    let across = mirror_axis(ACROSS.normalize(), side);
    let size = anatomy.size;
    let part = |from: Vec3A, to: Vec3A| mirror(to - from, side) * size;
    let fold = turned(across, ELBOW_FOLD * (1.0 - dragon.elbow[side]));
    let arm = places.turn[WING[side] + ARM];
    let wrist = places.at[WING[side]] + arm * part(SHOULDER, ELBOW) + arm * (fold * part(ELBOW, WRIST));
    let hand = places.turn[WING[side] + HAND] * fold;
    std::array::from_fn(|i| {
        let Some(finger) = i.checked_sub(1) else { return wrist };
        wrist + hand * (turned(across, anatomy.finger_fold(finger, dragon.open[side])) * part(WRIST, FINGERS[finger][2]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anatomy::{ADULT, HATCHLING};
    use crate::pilot::unit;
    use crate::{Floor, Steer};

    const NORTH: Vec3 = Vec3::NEG_Z;
    /// How many sizes a player flies above the ground who wants to be low.
    const LOWEST: f32 = 2.4;

    /// A plain, with a cliff that rises to the east of a place if there is one.
    struct Land(Option<f64>);

    impl Around for Land {
        fn floor(&self, p: DVec3) -> Floor {
            Floor { height: if self.0.is_some_and(|cliff| p.x > cliff) { 500.0 } else { 0.0 }, up: Vec3::Y }
        }
    }

    /// Flies for a while. Gives the deepest that a point of a wing was in the land, in sizes, and how far it leaned
    /// and how far its left and right wings were open, on average.
    fn flies(share: f32, land: &Land, at: DVec3, steer: impl Fn(f32, &Dragon) -> Steer) -> (f32, f32, [f32; 2], Dragon) {
        let poses = crate::poses::tests::poses();
        let anatomy = Anatomy::new(share * ADULT);
        let size = anatomy.size;
        let mut dragon = Dragon::flying(at * f64::from(size), NORTH * (8.0 * unit(&anatomy)), Quat::IDENTITY);
        let (mut deepest, mut leans, mut open) = (0.0f32, 0.0, [0.0; 2]);
        let ticks = (12.0 * anatomy.size.sqrt() * 60.0) as usize;
        for i in 0..ticks {
            let goal = steer(i as f32 / 60.0 / size.sqrt(), &dragon).goal(&dragon, &anatomy, &poses.feel);
            dragon.soar(&anatomy, &poses, land, &goal);
            assert!(dragon.mode == crate::Mode::Air && dragon.hit == 0.0);
            let places = dragon.places(&anatomy);
            for side in 0..2 {
                for end in outline(&dragon, &anatomy, &places, side) {
                    let p = dragon.position + Vec3::from(end).as_dvec3();
                    let deep = match land.0 {
                        Some(cliff) if p.x > cliff => p.x - cliff,
                        _ => -p.y,
                    };
                    deepest = deepest.max(deep as f32 / size);
                }
                open[side] += dragon.open[side] / ticks as f32;
            }
            leans += (dragon.turn * Vec3::X).y.abs().asin().to_degrees() / ticks as f32;
        }
        (deepest, leans, open, dragon)
    }

    #[test]
    fn its_wings_stay_above_the_ground_when_it_turns_low() {
        for share in [HATCHLING / ADULT, 0.5, 1.0] {
            for long in [1.0, 2.0, 12.0] {
                // Low over the plain, and around to one side and the other as sharply as it can.
                let size = Anatomy::new(share * ADULT).size;
                let steer = |t: f32, dragon: &Dragon| {
                    let side = if ((t / long) as usize).is_multiple_of(2) { 1.0 } else { -1.0 };
                    let yaw = side * (t % long) * 1.2;
                    let sinks = 0.12 * (LOWEST - dragon.position.y as f32 / size).clamp(-1.0, 1.0);
                    Steer { aim: (Quat::from_rotation_y(yaw) * NORTH + Vec3::Y * sinks).normalize(), ahead: 1.0, ..Default::default() }
                };
                let (deepest, leans, open, _) = flies(share, &Land(None), DVec3::Y * 7.0, steer);
                println!("{share:.2}, {long}: {deepest:.2} deep, leans {leans:.0} degrees, {open:.2?} open");
                assert!(deepest < 0.15 && leans > 6.0 && open.iter().all(|open| *open > 0.75), "{share}, {long}: {deepest}, {leans}");
            }
        }
    }

    /// Dodges so many sizes above a plain. Gives the deepest that a point of a wing was in it, how far it was turned over, how
    /// far it got and how hard it hit something.
    fn dodges(share: f32, high: f32, way: Vec3) -> (f32, f32, f32, f32) {
        let poses = crate::poses::tests::poses();
        let anatomy = Anatomy::new(share * ADULT);
        let size = anatomy.size;
        let mut dragon = Dragon::flying(DVec3::Y * f64::from((high + 4.0) * size), NORTH * (8.0 * unit(&anatomy)), Quat::IDENTITY);
        let (mut deepest, mut over, mut hardest) = (f32::MIN, 1.0f32, 0.0f32);
        let long = |paces: f32| (paces * anatomy.pace * 60.0) as i32;
        for tick in -long(14.0)..long(4.0) {
            // It finds its height, and then the player flies level.
            let sinks = if tick < 0 { 0.12 * (high - dragon.position.y as f32 / size).clamp(-1.0, 1.0) } else { 0.0 };
            let steer = Steer { aim: (NORTH + Vec3::Y * sinks).normalize(), ahead: 1.0, ..Default::default() };
            let goal = steer.goal(&dragon, &anatomy, &poses.feel);
            if tick == 0 {
                assert!(
                    dragon.dodges(&poses.dodging, &anatomy, way) && (dragon.position.y as f32 / size - high).abs() < 0.7,
                    "{}",
                    dragon.position.y
                );
            }
            dragon.soar(&anatomy, &poses, &Land(None), &goal);
            if tick >= 0 {
                let places = dragon.places(&anatomy);
                let ends = [0, 1].map(|side| outline(&dragon, &anatomy, &places, side)).concat();
                let low = ends.iter().map(|end| end.y).fold(f32::MAX, f32::min) + dragon.position.y as f32;
                deepest = deepest.max(-low / size);
                over = over.min((dragon.turn * Vec3::Y).y);
                hardest = hardest.max(dragon.hit / unit(&anatomy));
            }
        }
        (deepest, over, dragon.position.x.abs() as f32 / size, hardest)
    }

    #[test]
    fn its_wings_stay_above_the_ground_in_a_dodge() {
        for share in [HATCHLING / ADULT, 1.0] {
            for high in [2.0, 2.6, 3.5, 4.5, 5.5, 7.0, 9.0, 12.0] {
                for way in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z] {
                    let (deepest, over, far, hit) = dodges(share, high, way);
                    println!("{share:.2}, {high} high to {way}: {deepest:+.2} deep, turned to {over:+.2}, {far:.1} aside, hit {hit:.1}");
                    // Down goes five sizes deep. Whoever does that has to know how low it is.
                    if way.y >= 0.0 || high > 8.0 {
                        assert!(deepest < 0.15 && hit < 0.5, "{share}, {high} to {way}: {deepest} deep, hit {hit}");
                    }
                    let side = way.x != 0.0;
                    assert!((over < -0.9) == side && (!side || (5.0..6.0).contains(&far)) || way.y < 0.0, "{over} {far}");
                }
            }
        }
    }

    #[test]
    fn its_wing_stays_out_of_a_cliff_beside_it() {
        for share in [HATCHLING / ADULT, 0.5, 1.0] {
            // Along it, and the player keeps a little away from it, or less.
            for near in [4.5, 3.2, 2.4] {
                let size = Anatomy::new(share * ADULT).size;
                let steer = |_: f32, dragon: &Dragon| {
                    let into = 0.15 * (-dragon.position.x as f32 / size - near).clamp(-1.5, 1.5);
                    Steer { aim: Quat::from_rotation_y(-into) * NORTH, ahead: 1.0, ..Default::default() }
                };
                let (deepest, _, [right, left], dragon) = flies(share, &Land(Some(0.0)), DVec3::new(-9.0, 40.0, 0.0), steer);
                let far = -dragon.position.x as f32 / Anatomy::new(share * ADULT).size;
                let fast = dragon.velocity.dot(NORTH) / unit(&Anatomy::new(share * ADULT));
                println!("{share:.2}, {near}: {deepest:.2} deep, {right:.2} and {left:.2} open, {far:.1} away, {fast:.1} fast");
                assert!(deepest < 0.5 && right <= left && left > 0.8, "{share}, {near}: {deepest}, {right} {left}");
                // It goes on its way.
                assert!(far < 9.5 && fast > 4.0, "{share}, {near}: {far} away, {fast} fast");
            }
        }
    }
}
