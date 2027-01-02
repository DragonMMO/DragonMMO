//! Fire that dragons breathe. Drops of burning liquid come from outside, and they decide where the fire goes.
//! Each jet is a chain of a few pieces that follow them, so it bends with every turn of the head. The card looks
//! through them as through the flames on land, so many of them cost little. A piece ends where the next one
//! begins, at the plane halfway between their ways.

use bytemuck::{Pod, Zeroable};
use defs::FireBreath;
use glam::{DVec3, Quat, Vec2, Vec3, Vec4};
use rayon::prelude::*;

use crate::balls::Balls;
use crate::blaze::Blazes;
use crate::burn::{Flames, JET, TRAIL};
use crate::fumes::Fumes;
use crate::gpu::Gpu;

/// Fire of one dragon.
#[derive(Clone, Debug)]
pub struct Fire {
    /// Stays the same from frame to frame.
    pub id: u64,
    /// How large the dragon is next to an adult.
    pub size: f32,
    pub mouth: DVec3,
    /// Metres per second of the dragon.
    pub velocity: Vec3,
    /// Whether it breathes now. If not, old drops still burn.
    pub on: bool,
    /// The oldest one is the first.
    pub drops: Vec<Drop>,
    /// The numbers that its drops fly and burn by.
    pub spray: FireBreath,
}

/// A drop of burning liquid.
#[derive(Clone, Copy, Debug)]
pub struct Drop {
    pub at: DVec3,
    pub velocity: Vec3,
    /// From 0 in the mouth to 1 when it has burned up.
    pub age: f32,
    pub fate: Fate,
}

/// What has become of a drop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fate {
    #[default]
    Flies,
    /// It has landed on a dragon and burns there.
    Landed,
    /// It has glanced off a dragon, and no longer belongs to the jet.
    Lost,
}

/// Metres inside the mouth of an adult where the jet begins, and how wide it is there. `flames.wgsl` lets it begin softly.
const THROAT: [f32; 2] = [1.6, 0.10];

/// Where the pieces end, from the youngest drop to the oldest one.
const AGES: [f32; 11] = [0.0, 0.04, 0.10, 0.18, 0.27, 0.37, 0.48, 0.60, 0.73, 0.86, 1.0];
/// Drops that are older than this don't make a jet longer.
const LAST: f32 = 0.98;
/// Each end lies between the drops that are at most so much older or younger.
const NEAR: f32 = 0.04;
const MOST_ENDS: usize = 8192;
/// How far flames reach out of a piece, next to how wide it is.
const REACH: f32 = 1.5;
/// How fast flames move along the jet, next to its drops. The outside of a jet is slower than its middle.
const PACE: f32 = 0.5;
/// Metres after which both noises of the flames repeat, see `flames.wgsl`.
const REPEATS: f64 = 26.0;
/// Where lamps are, how many square metres of flames each of them stands for, and how far those reach around it.
type Lamps = Vec<(Vec3, f32, f32)>;
/// The boxes of all flames, with their distance, and their lamps.
pub type Breath = (Vec<(f32, Flames)>, Lamps);

/// How many numbers the sparks of a jet need. `shader.rs` tells `sparks.wgsl`.
pub(crate) const SPARK_NUMBERS: usize = 3;
/// Lamps along each jet.
const LAMPS: usize = 3;
/// Light of a square metre of the side of a jet.
const BRIGHT: f32 = 3.2;

/// Where one piece of a jet ends and the next one begins.
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct End {
    pub at: Vec3,
    /// Metres from the middle of the jet to its edge.
    pub wide: f32,
    /// Stands on the plane between both pieces, and points along the jet.
    pub along: Vec3,
    /// From 0 in the mouth to 1 when it has burned up.
    pub age: f32,
    pub velocity: Vec3,
    /// How much of the jet is there.
    pub much: f32,
    /// Points to the side. With `along` it says how the noise is turned, so that it moves with the jet.
    pub side: Vec3,
    /// How large the dragon is. Less than 0 at the last end, which is round.
    pub size: f32,
    /// Where old gas is left behind, next to how wide the jet is.
    pub behind: Vec3,
    /// Metres along the noise.
    pub flown: f32,
}

pub(crate) struct Jets {
    ends: wgpu::Buffer,
    fumes: Fumes,
    /// How far away each jet is, and what its sparks need: where its ends begin, a number of its own, and the bits of the
    /// seconds that its drops burn.
    pub begin: Vec<(f32, [u32; SPARK_NUMBERS])>,
    /// How many there are in this frame, and how many of them there is room for.
    pub wanted: usize,
    pub count: usize,
}

impl Jets {
    pub fn new(gpu: &Gpu) -> Self {
        Self {
            ends: gpu.buffer("jets", (MOST_ENDS * size_of::<End>()) as u64, wgpu::BufferUsages::STORAGE),
            fumes: Fumes::default(),
            begin: Vec::new(),
            wanted: 0,
            count: 0,
        }
    }

    pub fn ends(&self) -> &wgpu::Buffer {
        &self.ends
    }

    /// The boxes of all jets and their smoke and of balls of fire, and their lamps with how many square metres of flames each
    /// of them stands for.
    pub fn show(&mut self, gpu: &Gpu, fires: &[Fire], (balls, blazes): (&Balls, &Blazes), time: f64, eye: Vec3, wind: Vec2) -> Breath {
        let (mut boxes, mut lights, mut all) = (Vec::new(), Lamps::new(), Vec::<End>::new());
        (self.wanted, self.count) = (0, 0);
        self.begin.clear();
        self.fumes.pass(time);
        let balls = balls.show(eye, wind);
        let blazes = blazes.show(eye);
        // Each jet has about a hundred drops, which takes longer than all that comes after.
        let shapes: Vec<Vec<End>> = fires.par_iter().with_min_len(4).map(|fire| pieces(fire, time)).collect();
        for (fire, ends) in fires.iter().zip(shapes) {
            if ends.len() < 2 {
                continue;
            }
            self.wanted += 1;
            if all.len() + ends.len() + balls.ends.len() > MOST_ENDS {
                continue;
            }
            self.count += 1;
            let far = ends.iter().map(|end| end.at.distance(eye)).fold(f32::MAX, f32::min);
            self.fumes.rise(fire.id, &ends, far, fires.len());
            self.begin.push((far, [all.len() as u32, (fire.id % 97) as u32, lasts(fire).to_bits()]));
            lights.extend(lamps(&ends));
            for (i, two) in ends.windows(2).enumerate() {
                let [a, b] = [two[0], two[1]];
                if a.much.max(b.much) < 0.01 {
                    continue;
                }
                let out = Vec3::splat(a.wide.max(b.wide) * REACH);
                let (low, high) = (a.at.min(b.at) - out, a.at.max(b.at) + out);
                let middle = (a.at + b.at) / 2.0;
                let first = (all.len() + i) as f32;
                boxes.push((
                    middle.distance(eye),
                    Flames { low, page: JET, high, a: Vec4::new(first, 0.0, 0.0, 0.0), ..Zeroable::zeroed() },
                ));
            }
            all.extend(ends);
        }
        let burning = blazes.smokes.len();
        for smoke in blazes.smokes {
            self.fumes.leave(&smoke, eye, burning);
        }
        boxes.extend(self.fumes.show(eye, wind));
        boxes.extend(blazes.boxes);
        let first = all.len() as f32;
        boxes.extend(balls.boxes.into_iter().map(|(far, mut one)| {
            if one.page == TRAIL {
                one.a.x += first;
            }
            (far, one)
        }));
        all.extend(balls.ends);
        lights.extend(balls.lamps);
        lights.extend(blazes.lamps);
        gpu.write(&self.ends, &all);
        (boxes, lights)
    }
}

/// Lamps that fly with a jet. Each piece shines through the two that are next to it, so none of them jumps.
fn lamps(ends: &[End]) -> impl Iterator<Item = (Vec3, f32, f32)> {
    let mouth = ends[0].at;
    // Places, how far those are spread, and light.
    let mut sums = [(Vec3::ZERO, 0.0, 0.0); LAMPS];
    for two in ends.windows(2) {
        let [a, b] = [two[0], two[1]];
        let (wide, age) = ((a.wide + b.wide) / 2.0, (a.age + b.age) / 2.0);
        // A short piece is as long as it is wide.
        let size = a.at.distance(b.at).max(wide) * wide * BRIGHT * (1.0 - 0.6 * age) * (a.much + b.much) / 2.0;
        let place = age.clamp(0.0, 1.0) * (LAMPS - 1) as f32;
        for (i, sum) in sums.iter_mut().enumerate() {
            let share = size * (1.0 - (place - i as f32).abs()).max(0.0);
            let at = (a.at + b.at) / 2.0 - mouth;
            *sum = (sum.0 + at * share, sum.1 + (at.length_squared() + wide * wide) * share, sum.2 + share);
        }
    }
    sums.into_iter().filter(|(.., size)| *size > 0.05).map(move |(sum, spread, size)| {
        let at = sum / size;
        (mouth + at, size, (spread / size - at.length_squared()).max(0.0).sqrt())
    })
}

/// Seconds that the drops of a fire burn.
fn lasts(fire: &Fire) -> f32 {
    fire.spray.drop_burns_seconds * fire.size.sqrt()
}

/// The ends of all pieces of a jet, from the mouth on. There are always equally many, and they only slide along
/// the jet, because it would jump with each one that comes or goes.
fn pieces(fire: &Fire, time: f64) -> Vec<End> {
    let (Some(oldest), Some(youngest)) = (fire.drops.first(), fire.drops.last()) else { return Vec::new() };
    // The last drops go out one by one.
    let (first, last) = (if fire.on { 0.0 } else { youngest.age }, oldest.age.min(LAST));
    if last - first < 0.01 {
        return Vec::new();
    }
    let (slow, lasts, speed) = (fire.size.sqrt(), lasts(fire), fire.spray.drop_speed);
    let ages = AGES.map(|part| first + (last - first) * part);
    let mouth = fire.mouth.as_vec3();
    let ahead = (youngest.velocity - fire.velocity).normalize_or(Vec3::NEG_Z);
    // Each dragon has its own part of the noise. Large numbers would make it tremble.
    let begun = ((time / f64::from(slow) * f64::from(speed * PACE) + (fire.id % 97) as f64 * 31.7) % REPEATS) as f32;
    // Gas stays where it is in the air while the dragon flies on, and rises.
    let behind = (Vec3::Y * 0.5 - fire.velocity / (40.0 * slow)).clamp_length_max(1.0);
    // A jet that has just begun has a pointed front.
    let front = 0.5 + 0.5 * smoothstep(0.6, 0.95, last);
    let mut ends: Vec<End> = Vec::with_capacity(ages.len());
    // What lands on a dragon ends there. It still counts for where that is.
    let mut free: Vec<f32> = Vec::with_capacity(ages.len());
    for (i, &age) in ages.iter().enumerate() {
        let throat = fire.on && i == 0;
        // The drops around this age, as if they all had just this one.
        let near = (ages[(i + 1).min(ages.len() - 1)] - ages[i.max(1) - 1]).max(NEAR);
        let from = fire.drops.partition_point(|drop| drop.age > age + near);
        let (mut at, mut velocity, mut weight) = (Vec3::ZERO, Vec3::ZERO, 0.0);
        let (mut landed, mut there, mut lost) = (0.0, Vec3::ZERO, 0.0);
        for drop in fire.drops[from..].iter().take_while(|drop| drop.age > age - near) {
            let much = 1.0 - (drop.age - age).abs() / near;
            match drop.fate {
                Fate::Flies => {
                    at += ((drop.at - fire.mouth).as_vec3() + drop.velocity * (age - drop.age) * lasts) * much;
                    velocity += drop.velocity * much;
                    weight += much;
                }
                Fate::Landed => {
                    there += (drop.at - fire.mouth).as_vec3() * much;
                    landed += much;
                }
                Fate::Lost => lost += much,
            }
        }
        let share = weight / (weight + landed + lost).max(1e-3);
        // What only passes by is too little for a jet.
        let flies = smoothstep(0.3, 1.0, share);
        if weight + landed < 1e-3 {
            // The dragon has stopped for a moment. Nothing burns there.
            let Some(before) = ends.last() else { return Vec::new() };
            (at, velocity) = (before.at - mouth, before.velocity);
        } else {
            let before = ends.last().map_or(ahead, |end| end.velocity);
            (at, velocity) = if weight < 1e-3 { (Vec3::ZERO, before) } else { (at / weight, velocity / weight) };
            if landed > 1e-3 {
                at = (there / landed).lerp(at, flies);
            }
        }
        free.push(if weight + landed < 1e-3 { 0.0 } else { flies });
        // The first end where nothing flies on is the place where it lands, so the jet goes that far.
        let whole = free[i].max(if i > 0 { free[i - 1] } else { 1.0 });
        ends.push(End {
            // Gas slows down before the drops do.
            at: mouth + if throat { -ahead * THROAT[0] * fire.size } else { at - velocity * (0.12 * age * age * slow * share) },
            wide: fire.size * if throat { THROAT[1] } else { width(&fire.spray, age) } * if i + 1 == ages.len() { front } else { 1.0 },
            along: ahead,
            // Without new fire behind it, it cools sooner.
            age: age + if fire.on { 0.0 } else { 0.4 * first },
            velocity: fire.velocity.lerp(velocity, PACE),
            // The last of the jet leaves the mouth as a thread.
            much: match fire.on {
                _ if weight + landed < 1e-3 => 0.0,
                true => whole,
                false => ((age - first) / 0.2).min(1.0).min(whole),
            },
            side: Vec3::X,
            size: fire.size,
            behind,
            flown: if throat { -THROAT[0] } else { age * fire.spray.drop_burns_seconds * speed } - begun,
        });
    }
    // The head swings, but gas has no sharp bends.
    for _ in 0..2 {
        let before: Vec<Vec3> = ends.iter().map(|end| end.at).collect();
        for ((end, near), free) in ends.iter_mut().skip(1).zip(before.windows(3)).zip(&free[1..]) {
            end.at = near[1].lerp((near[0] + near[2]) / 2.0, smoothstep(0.03, 0.3, end.age) * 0.6 * free);
        }
    }
    // Drops that lie on the ground are one heap. A piece still needs some length, and a way to go.
    let mut way = ahead;
    let mut moved = Vec3::ZERO;
    for i in 1..ends.len() {
        let on = ends[i].at + moved - ends[i - 1].at;
        // Where it lands, it needs enough of that to get round.
        let least = (0.2 + 0.7 * smoothstep(0.3, 0.8, ends[i - 1].much - ends[i].much)) * ends[i].wide;
        let more = way * (least - on.length()).max(0.0);
        moved += more;
        ends[i].at = ends[i - 1].at + on + more;
        way = (on + more).normalize_or(way);
    }
    for i in 0..ends.len() {
        let way = |a: usize, b: usize| (ends[b].at - ends[a].at).normalize_or(ahead);
        ends[i].along = match i {
            0 => way(0, 1),
            _ if i + 1 == ends.len() => way(i - 1, i),
            _ => (way(i - 1, i) + way(i, i + 1)).normalize_or(ahead),
        };
        // Only a jet that goes straight up could be turned either way.
        ends[i].side = Quat::from_rotation_arc(Vec3::NEG_Y, ends[i].along) * Vec3::X;
    }
    if let Some(end) = ends.last_mut() {
        end.size = -end.size;
    }
    ends
}

/// Metres from the middle of the jet of an adult to its edge.
pub(crate) fn width(spray: &FireBreath, age: f32) -> f32 {
    // The air slows it down.
    let far = spray.drop_speed * (1.0 - (-spray.drop_drag * spray.drop_burns_seconds * age).exp()) / spray.drop_drag;
    0.26 + 0.09 * far + 0.07 * (far - 4.0).clamp(0.0, 14.0)
}

pub(crate) fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEED: f32 = 46.0;
    const BURNS: f32 = 1.5;

    fn fire(on: bool, ages: impl Iterator<Item = f32>) -> Fire {
        let data = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"));
        // What a jet looks like doesn't depend on how somebody tunes it.
        let spray = FireBreath { drop_speed: SPEED, drop_burns_seconds: BURNS, ..defs::Definitions::read(data).unwrap().fire_breath };
        let velocity = Vec3::new(0.0, 0.0, -SPEED);
        // The oldest one is the first.
        let mut drops: Vec<Drop> = ages
            .map(|age| Drop { at: DVec3::new(100.0, 50.0, f64::from(-SPEED * BURNS * age)), velocity, age, fate: Fate::Flies })
            .collect();
        drops.sort_by(|a, b| b.age.total_cmp(&a.age));
        Fire { id: 3, size: 1.0, mouth: DVec3::new(100.0, 50.0, 0.0), velocity: Vec3::ZERO, on, drops, spray }
    }

    #[test]
    fn a_jet_begins_in_the_throat_and_ends_at_its_last_drop() {
        let ends = pieces(&fire(true, (0..90).map(|i| i as f32 / 90.0)), 5.0);
        assert_eq!(ends.len(), AGES.len());
        assert!(ends[0].at.distance(Vec3::new(100.0, 50.0, THROAT[0])) < 1e-3);
        assert!(ends[10].at.distance(Vec3::new(100.0, 50.0, -SPEED * BURNS * 89.0 / 90.0)) < 6.0);
        assert!(ends.windows(2).all(|two| two[0].wide < two[1].wide && two[0].age < two[1].age));
        assert!(ends.iter().all(|end| end.along.distance(Vec3::NEG_Z) < 1e-3) && ends[10].size < 0.0);
    }

    #[test]
    fn the_end_of_a_breath_leaves_the_mouth() {
        let ends = pieces(&fire(false, (40..90).map(|i| i as f32 / 90.0)), 5.0);
        // Gas is a little behind the drops.
        assert!((-30.5..-28.0).contains(&ends[0].at.z) && ends[0].much == 0.0 && ends.last().unwrap().much == 1.0);
        assert!(pieces(&fire(false, [0.5].into_iter()), 5.0).is_empty());
    }

    #[test]
    fn a_jet_ends_where_it_lands() {
        let there = DVec3::new(100.0, 50.0, -14.0);
        let ends = |share: usize| {
            let mut fire = fire(true, (0..90).map(|i| i as f32 / 90.0));
            for (i, drop) in fire.drops.iter_mut().enumerate().filter(|(_, drop)| drop.at.z < there.z) {
                (drop.at, drop.fate) = match i % 10 {
                    i if i >= share => continue,
                    // Some of them glance off.
                    0 => (drop.at + DVec3::X * 5.0, Fate::Lost),
                    _ => (there, Fate::Landed),
                };
            }
            pieces(&fire, 5.0)
        };
        // Even if some drops fly past, there is no fire behind it.
        for share in [8, 10] {
            for end in ends(share) {
                let before = end.at.z - there.z as f32;
                assert!(before < 1.0 || end.much > 0.9, "{share}: only {} is left {before} m before it", end.much);
                assert!(before > -3.0 || end.much < 0.01, "{share}: {} is left {} m behind it", end.much, -before);
            }
        }
        // What only grazes somebody goes on.
        assert!(ends(1).iter().all(|end| end.much > 0.7));
    }

    #[test]
    fn a_trembling_head_does_not_change_the_pattern() {
        // After hours of play, too.
        let time = 40_000.0;
        let still = fire(true, (0..90).map(|i| i as f32 / 90.0));
        let mut other = still.clone();
        other.drops.iter_mut().for_each(|drop| drop.velocity += Vec3::new(0.5, 0.3, 0.0));
        let [a, b] = [(&still, time), (&other, time + 1.0 / 60.0)].map(|(fire, time)| pieces(fire, time));
        for (a, b) in a.iter().zip(&b) {
            let moved = (a.flown - b.flown).rem_euclid(REPEATS as f32);
            assert!((moved - SPEED * PACE / 60.0).abs() < 0.02, "{moved}");
            assert!(a.side.distance(b.side) < 0.03 && a.side.dot(a.along).abs() < 1e-3);
        }
    }

    #[test]
    fn lamps_fly_with_the_jet() {
        let ends = pieces(&fire(true, (0..90).map(|i| i as f32 / 90.0)), 5.0);
        let lamps: Vec<_> = lamps(&ends).collect();
        assert_eq!(lamps.len(), LAMPS);
        assert!(lamps.windows(2).all(|two| two[1].0.z < two[0].0.z - 5.0), "{lamps:?}");
    }

    #[test]
    fn other_numbers_make_another_jet() {
        let usual = fire(true, (0..90).map(|i| i as f32 / 90.0));
        let with = |change: fn(&mut FireBreath)| {
            let mut other = usual.clone();
            change(&mut other.spray);
            other
        };
        let wide = |fire: &Fire| pieces(fire, 5.0)[5].wide;
        assert!(wide(&with(|spray| spray.drop_speed *= 2.0)) > wide(&usual));
        assert!(wide(&with(|spray| spray.drop_drag *= 4.0)) < wide(&usual));
        assert!(wide(&with(|spray| spray.drop_burns_seconds *= 2.0)) > wide(&usual));
        assert_eq!(lasts(&with(|spray| spray.drop_burns_seconds *= 2.0)), 2.0 * lasts(&usual));
    }

    #[test]
    fn no_number_that_is_allowed_breaks_a_jet() {
        for (speed, drag, burns) in
            [1.0, 200.0].into_iter().flat_map(|s| [0.001, 10.0].into_iter().flat_map(move |d| [0.1, 10.0].map(|b| (s, d, b))))
        {
            let mut fire = fire(true, (0..90).map(|i| i as f32 / 90.0));
            (fire.spray.drop_speed, fire.spray.drop_drag, fire.spray.drop_burns_seconds) = (speed, drag, burns);
            for end in pieces(&fire, 40_000.0) {
                assert!(
                    end.at.is_finite() && end.flown.is_finite() && end.wide.is_finite() && end.wide > 0.0,
                    "{speed} {drag} {burns}: {end:?}"
                );
            }
        }
    }

    #[test]
    fn numbers_for_the_card_fit_the_shader() {
        assert_eq!(size_of::<End>(), 80);
    }
}
