//! Lets the model of a fish swim where the simulation has one.
//!
//! The simulation only knows where a fish is, how fast it goes and what it does. Its strokes follow from that
//! here: a wave runs along its body to the tail and gets wider on its way. It gets as far with each stroke as a
//! real one, so it beats faster when it is faster, harder when it speeds up, and glides while it slows down.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

use dragon_core::glam::{Affine3A, DVec3, Mat3A, Quat, Vec3, Vec3A};
use dragon_core::{EntityId, lerp, smoothstep};
use protocol::animal::turn;
use protocol::fish::{Doing, Fish, NOSE};
use world::skin::Skin;

use crate::Spring;
use crate::cast::Shown;
use crate::creatures::Stable;
use crate::hoofed::{bend, waver};

/// Farther away than this, one is too small to see.
pub const SEEN: f64 = 150.0;
/// From here on, what is needed to draw it gets ready.
pub const SOON: f64 = 300.0;
/// Metres from the nose to the end of the tail of the model.
pub const LENGTH: f32 = 0.5;
/// The bone in the middle of its body.
pub const MIDDLE: &str = "root";
/// The paired fins: in front left and right, and then behind.
pub const FINS: [&str; 4] = ["pectoral_L", "pectoral_R", "pelvic_L", "pelvic_R"];

/// The parts of its body from the head to the tail, and how much each one turns when it bends.
const BODY: [(&str, f32); 6] =
    [("head", 0.36), ("body_front", 0.20), ("body_mid", -0.10), ("body_rear", -0.28), ("tail_base", -0.48), ("tail_joint", -0.64)];
/// How many of them are ahead of the middle.
const AHEAD: usize = 2;
/// Fins that stand upright: their names, and how far their ends stay behind when they are moved to a side. Not every fish
/// has all of them.
const UPRIGHT: [(&str, f32); 5] = [("caudal_upper", 0.42), ("caudal_lower", 0.50), ("anal", 0.28), ("adipose", 0.22), ("dorsal", 0.10)];
const DORSAL: usize = 4;
/// Lengths of its body between two crests of the wave, and that it gets ahead with each stroke.
const WAVE: f32 = 1.0;
const STROKE: f32 = 0.62;

/// The small movements of one fish that only its looks have.
#[derive(Clone, Debug, Default)]
pub struct Motion {
    started: bool,
    /// Seconds that it was seen so far, from another start for each of them.
    time: f32,
    /// Strokes of its tail and of its front fins so far. Only the part behind the point counts.
    stroke: f32,
    /// The tail completed a stroke in this frame.
    pub beat: bool,
    scull: f32,
    yaw: f32,
    pitch: f32,
    pace: Spring,
    /// How it speeds up, how fast it turns, and how fast its nose goes up.
    gains: Spring,
    spin: Spring,
    nods: Spring,
    /// How wide and how often it beats.
    wide: Spring,
    often: Spring,
    /// How far each part of its body is bent to the right, and all of it up.
    bent: [Spring; BODY.len()],
    arch: Spring,
    roll: Spring,
    fins: [Spring; FINS.len()],
    upright: [Spring; UPRIGHT.len()],
    folded: Spring,
    air: Spring,
}

/// The bones of the model, by their jobs.
pub struct Rig {
    parents: Vec<Option<usize>>,
    rest: Vec<Vec3>,
    body: [usize; BODY.len()],
    fins: [usize; FINS.len()],
    upright: [Option<usize>; UPRIGHT.len()],
}

/// How far a point of its body is to the side, in lengths. `along` is 0 at the nose and 1 at the end of the tail.
fn wave(along: f32, stroke: f32) -> f32 {
    (0.020 - 0.0825 * along + 0.1625 * along * along) * ((stroke - along / WAVE) * TAU).sin()
}

impl Rig {
    pub fn new(skin: &Skin) -> Result<Self, String> {
        let find = |name: &str| skin.bones.iter().position(|bone| bone.name == name).ok_or_else(|| format!("the bone {name} is missing"));
        let all = |names: &[&str]| names.iter().map(|name| find(name)).collect::<Result<Vec<_>, _>>();
        let body = all(&BODY.map(|part| part.0))?;
        let fins = all(&FINS)?;
        Ok(Self {
            parents: skin.bones.iter().map(|bone| bone.parent.map(|parent| parent as usize)).collect(),
            rest: skin.bones.iter().map(|bone| bone.at).collect(),
            body: std::array::from_fn(|i| body[i]),
            fins: std::array::from_fn(|i| fins[i]),
            upright: UPRIGHT.map(|(name, _)| find(name).ok()),
        })
    }

    /// One as the renderer needs it, some seconds after the last time.
    pub fn show(&self, fish: &Fish, motion: &mut Motion, seconds: f32) -> Shown {
        let bones = self.bones(fish, motion, seconds);
        Shown { id: fish.id.0, at: fish.position, young: 0.0, female: false, dress: None, toasted: 0.0, bones }
    }

    /// For each bone of the model, the way from there at rest to metres around the place of the fish.
    pub fn bones(&self, fish: &Fish, motion: &mut Motion, seconds: f32) -> Vec<Affine3A> {
        self.follow(fish, motion, seconds);
        let luck = fish.id.0 as f32 * 1.7;
        let (time, wide, stroke) = (motion.time, motion.wide.at.max(0.0), motion.stroke);

        // How far each part of the body is turned to the right: along the line that the wave gives it, and bent.
        let place = |i: usize| self.rest[self.body[i]].z / LENGTH + NOSE;
        let mut right = [0.0; BODY.len()];
        for (i, right) in right.iter_mut().enumerate() {
            let (ahead, behind) = match i {
                0 => (0.0, place(0)),
                _ if i < AHEAD => (place(i - 1), place(i)),
                _ => (place(i), if i + 1 < BODY.len() { place(i + 1) } else { 1.0 }),
            };
            let slope = wide * (wave(ahead, stroke) - wave(behind, stroke)) / (behind - ahead);
            *right = slope.atan() + motion.bent[i].at;
        }
        let mut turns = vec![Quat::IDENTITY; self.rest.len()];
        for (i, &bone) in self.body.iter().enumerate() {
            let inner = if i < AHEAD { i + 1 } else { i.wrapping_sub(1) };
            // The first parts on both sides of the middle turn against that.
            let from = if inner == AHEAD || i == AHEAD { 0.0 } else { right[inner] };
            let up = motion.arch.at * if i < AHEAD { 0.5 } else { -0.25 };
            turns[bone] = bend(-up, right[i] - from);
        }

        // The front fins are oars, brakes and wings. The ones behind them move less, and later.
        for (i, &bone) in self.fins.iter().enumerate() {
            let side = self.rest[bone].x.signum();
            let front = i < 2;
            let open = motion.fins[i].at;
            let slow = smoothstep(0.25, 0.8, open);
            let beat = (motion.scull + if side > 0.0 { 0.42 } else { 0.0 } - if front { 0.0 } else { 0.22 }) * TAU;
            let much = if front { 1.0 } else { 0.35 } * slow * (0.8 + 0.3 * waver(time * 0.6 + luck + i as f32));
            let out = lerp(-0.22, if front { 0.75 } else { 0.35 }, open) + 0.30 * much * beat.sin();
            let up = lerp(0.0, 0.30, open) * f32::from(front) + 0.26 * much * (beat + 1.3).sin();
            let twist = 0.32 * much * (beat + 2.4).sin();
            turns[bone] = Quat::from_rotation_y(side * out) * Quat::from_rotation_z(side * up) * Quat::from_rotation_x(twist);
        }
        for (i, bone) in self.upright.iter().enumerate().filter_map(|(i, bone)| Some((i, (*bone)?))) {
            let down = match i {
                DORSAL => 0.24 * motion.folded.at - 0.05,
                2 => -0.16 * motion.folded.at,
                _ => 0.0,
            };
            // Never quite still, not even in still water.
            let flutter = 0.03 * waver(time * 2.1 + luck + i as f32 * 1.9);
            turns[bone] = bend(-down, motion.upright[i].at + flutter);
        }

        let size = fish.length / LENGTH;
        let facing = fish.turned() * Quat::from_rotation_z(-motion.roll.at);
        let aside = wide * wave(NOSE, stroke) * LENGTH;
        let mut placed: Vec<(Quat, Vec3)> = Vec::with_capacity(self.rest.len());
        for (i, &rest) in self.rest.iter().enumerate() {
            let (turn, at) = match self.parents[i] {
                Some(parent) => (placed[parent].0, placed[parent].1 + placed[parent].0 * (rest - self.rest[parent])),
                None => (Quat::IDENTITY, rest + Vec3::X * aside),
            };
            placed.push((turn * turns[i], at));
        }
        let out = placed.iter().zip(&self.rest).map(|((turn, at), rest)| {
            let matrix3 = Mat3A::from_quat(facing * *turn) * size;
            Affine3A { matrix3, translation: Vec3A::from(facing * *at * size) - matrix3 * Vec3A::from(*rest) }
        });
        out.collect()
    }

    /// Lets everything that takes time go on.
    fn follow(&self, fish: &Fish, motion: &mut Motion, seconds: f32) {
        let luck = fish.id.0 as f32;
        // In lengths of its body per second.
        let pace = fish.pace / fish.length;
        if !motion.started {
            *motion = Motion { started: true, time: (luck * 7.31) % 100.0, yaw: fish.yaw, pitch: fish.pitch, ..Motion::default() };
            (motion.stroke, motion.scull) = ((luck * 0.618).fract(), (luck * 0.382).fract());
            motion.pace.at = pace;
            motion.fins.iter_mut().for_each(|fin| fin.at = 0.5);
        }
        motion.time += seconds;
        let time = motion.time;
        let flees = fish.doing == Doing::Flee;
        let quick = if flees { 2.2 } else { 1.0 };
        let air = motion.air.follow(f32::from(fish.deep < 0.0 && fish.doing == Doing::Leap), 14.0, 1.0, seconds).clamp(0.0, 1.0);

        let before = motion.pace.at;
        motion.pace.follow(pace, 26.0, 1.0, seconds);
        let long = seconds.max(1e-4);
        let gains = motion.gains.follow((motion.pace.at - before) / long, 22.0, 1.0, seconds);
        let spin = motion.spin.follow(turn(motion.yaw, fish.yaw) / long, 24.0 * quick, 1.0, seconds);
        let nods = motion.nods.follow((fish.pitch - motion.pitch) / long, 14.0, 1.0, seconds);
        (motion.yaw, motion.pitch) = (fish.yaw, fish.pitch);
        let pace = motion.pace.at.max(0.0);

        // It beats as fast as it swims. To speed up, it beats more, and to slow down, it lets itself glide.
        let calm = lerp(0.42, 1.0, smoothstep(0.4, 5.0, pace)) * smoothstep(0.1, 0.7, pace);
        let wide = calm + if gains > 0.0 { (gains * 0.16).min(0.8) } else { (gains * 0.30).max(-0.85 * calm) };
        let wide = lerp(wide.clamp(0.15, 1.5) * (1.0 + 0.15 * waver(time * 0.9 + luck)), 1.25, air);
        let often = (pace / STROKE + (gains * 0.35).clamp(0.0, 3.5)).max(0.75 + 0.2 * waver(time * 0.7 + luck));
        motion.wide.follow(wide, 11.0 * quick, 1.0, seconds);
        let often = motion.often.follow(lerp(often.min(12.0), 5.5, air), 12.0 * quick, 1.0, seconds).max(0.0);
        let stroke = motion.stroke + often * seconds;
        motion.beat = stroke >= 1.0;
        motion.stroke = stroke.fract();
        motion.scull = (motion.scull + (1.25 + 0.35 * waver(time * 0.5 + luck * 2.0)) * seconds).fract();

        // It bends to where it turns: first the head, and last the tail.
        let round = (spin / pace.max(1.1)).clamp(-1.0, 1.0) * if flees { 1.6 } else { 1.0 };
        for (i, (bent, (_, share))) in motion.bent.iter_mut().zip(BODY).enumerate() {
            bent.follow(round * share, (15.0 - 1.7 * i as f32) * quick, 0.85, seconds);
        }
        motion.arch.follow((nods * 0.16).clamp(-0.35, 0.35), 9.0, 0.9, seconds);
        // Fish fall back on their side.
        let side = if fish.id.0.is_multiple_of(2) { 1.0 } else { -1.0 };
        let lean = (spin * 0.11).clamp(-0.5, 0.5) + 0.05 * waver(time * 0.8 + luck);
        motion.roll.follow(lerp(lean, side * 1.15, air), lerp(7.0, 4.5, air) * quick, 0.8, seconds);

        // Open fins hold it and brake. Whoever is fast lays them against its body.
        let slow = 1.0 - smoothstep(0.5, 2.6, pace);
        let brakes = smoothstep(-0.8, -3.0, gains);
        for (i, fin) in motion.fins.iter_mut().enumerate() {
            let side = self.rest[self.fins[i]].x.signum();
            let open = (0.12 + 0.62 * slow).max(0.9 * brakes) + 0.30 * side * round * (1.0 - 0.5 * f32::from(flees));
            fin.follow(lerp(open, 0.8, air).clamp(0.0, 1.0), if i < 2 { 9.0 } else { 6.0 } * quick, 0.8, seconds);
        }
        motion.folded.follow(lerp(smoothstep(1.2, 5.0, pace), 0.2, air) - 0.3 * brakes, 6.0 * quick, 0.9, seconds);

        // The water pushes upright fins against the way that their part of the body goes to the side.
        for (i, (fin, (_, soft))) in motion.upright.iter_mut().zip(UPRIGHT).enumerate() {
            let Some(bone) = self.upright[i] else { continue };
            let along = self.rest[bone].z / LENGTH + NOSE + if i < 2 { 0.12 } else { 0.05 };
            let step = 0.02;
            let aside = motion.wide.at * (wave(along, motion.stroke + step) - wave(along, motion.stroke - step)) / (2.0 * step);
            // To the right they trail to the left, which is a turn to the right.
            let late = (soft * aside * smoothstep(0.0, 1.5, often)).clamp(-0.45, 0.45) * (1.0 - 0.7 * air);
            fin.follow(late, 40.0, 0.9, seconds);
        }
    }
}

/// The skeletons of all sorts of fish, by their numbers. Each is only read when such a fish comes near.
pub struct Rigs(Stable<Rig>);

impl Rigs {
    pub fn new(assets: &Path, fish: &[defs::Fish]) -> Self {
        Self(Stable::new(fish.iter().map(|fish| (fish.folder(assets), Arc::new(Rig::new) as _))))
    }

    /// The skeleton of a sort, if it has one. This waits for it.
    pub fn of(&mut self, fish: u32) -> Option<&Rig> {
        self.0.of(fish)
    }

    /// All fish that one can see from a place, as the renderer needs them, by the number of their sort. One that is only near
    /// enough to come into sight soon is there without any. `motions` remembers each of them until the next time.
    pub fn show(&mut self, all: &[Fish], motions: &mut HashMap<EntityId, Motion>, eye: DVec3, seconds: f32) -> Vec<(u32, Vec<Shown>)> {
        let near = |far: f64| all.iter().filter(move |fish| fish.position.distance(eye) < far);
        motions.retain(|id, _| near(SEEN).any(|fish| fish.id == *id));
        let sorts = self.0.all_soon(near(SOON).map(|fish| fish.fish));
        let mut show = |sort: u32| {
            let Some(rig) = self.0.of(sort) else { return (sort, Vec::new()) };
            let own = near(SEEN).filter(|fish| fish.fish == sort);
            (sort, own.map(|fish| rig.show(fish, motions.entry(fish.id).or_default(), seconds)).collect())
        };
        sorts.into_iter().map(&mut show).collect()
    }
}

/// Where it moves the surface of the water, about how many metres it is wide there, and how strong that is. It is 1
/// for the lips of a dragon that drinks.
pub fn ripples(fish: &Fish) -> Option<(DVec3, f32, f32)> {
    let (at, much) = fish.breaks()?;
    let (wide, strong) = if fish.doing == Doing::Leap { (0.62, 1.15) } else { (0.36, 0.75) };
    Some((at, wide * fish.length, strong * smoothstep(0.0, 0.6, much)))
}

#[cfg(test)]
mod tests {
    use dragon_core::{EntityId, TICK};

    use super::*;

    fn model() -> (Skin, Rig) {
        let skin = Skin::load("../../assets/creatures/trout/model.skin").unwrap();
        let rig = Rig::new(&skin).unwrap();
        (skin, rig)
    }

    fn fish(id: u64, length: f32) -> Fish {
        Fish { id: EntityId(id), fish: 0, length, position: DVec3::ZERO, yaw: 0.0, pitch: 0.0, pace: 0.0, doing: Doing::Cruise, deep: 1.0 }
    }

    fn joints(rig: &Rig, bones: &[Affine3A]) -> Vec<Vec3> {
        bones.iter().zip(&rig.rest).map(|(bone, rest)| bone.transform_point3(*rest)).collect()
    }

    /// The end of the tail, which is behind the last joint.
    fn end(rig: &Rig, bones: &[Affine3A]) -> Vec3 {
        bones[rig.body[BODY.len() - 1]].transform_point3(Vec3::new(0.0, 0.0, (1.0 - NOSE) * LENGTH))
    }

    #[test]
    fn it_is_as_long_as_it_should_be_and_its_nose_is_ahead() {
        let (skin, rig) = model();
        // Simpler shapes are a little longer or shorter.
        let full = &skin.indices[..skin.parts[0].count as usize];
        let along = |ends: fn(f32, f32) -> f32, from: f32| full.iter().map(|&i| skin.corners[i as usize].position[2]).fold(from, ends);
        let (nose, tail) = (along(f32::min, f32::MAX), along(f32::max, f32::MIN));
        println!("nose {nose:.4}, tail {tail:.4}");
        assert!((nose + NOSE * LENGTH).abs() < 0.003 && (tail - nose - LENGTH).abs() < 1e-3);
        assert!(rig.rest[rig.body[0]].z < -0.1 && rig.rest[rig.body[5]].z > 0.1);
        assert!(rig.rest[rig.fins[0]].x < 0.0 && rig.rest[rig.fins[1]].x > 0.0, "left and right are swapped");
    }

    #[test]
    fn the_wave_runs_to_the_tail_and_gets_wider_and_faster_with_its_pace() {
        let (_, rig) = model();
        let mut beats = Vec::new();
        for pace in [0.4, 1.2, 3.0] {
            let fish = Fish { pace, ..fish(4, 0.5) };
            let mut motion = Motion::default();
            let (mut nose, mut tail) = (0.0f32, 0.0f32);
            let (mut crossed, mut last) = (0, 0.0);
            for tick in 0..600 {
                let bones = rig.bones(&fish, &mut motion, TICK as f32);
                if tick < 120 {
                    continue;
                }
                let end = end(&rig, &bones).x;
                nose = nose.max(bones[rig.body[0]].transform_point3(Vec3::new(0.0, 0.0, -NOSE * LENGTH)).x.abs());
                tail = tail.max(end.abs());
                crossed += u32::from(end > 0.0 && last <= 0.0);
                last = end;
            }
            let often = crossed as f32 / 8.0;
            println!("{pace} m/s: {often:.2} beats a second, tail {:.3} and nose {:.3} of its length to a side", tail / 0.5, nose / 0.5);
            assert!((0.02..0.17).contains(&(tail / 0.5)) && nose < 0.6 * tail, "{nose} {tail}");
            // Each stroke takes it ahead by a good part of its length.
            assert!((0.4..0.8).contains(&(pace / 0.5 / often)), "{often}");
            beats.push(often);
        }
        assert!(beats.is_sorted());
    }

    #[test]
    fn it_bends_to_where_it_turns_and_the_tail_comes_last() {
        let (_, rig) = model();
        let mut fish = Fish { pace: 0.8, ..fish(6, 0.5) };
        let mut motion = Motion::default();
        for _ in 0..120 {
            rig.bones(&fish, &mut motion, TICK as f32);
        }
        let mut most = [(0.0, 0); 2];
        for tick in 0..60 {
            fish.yaw += if tick < 12 { 2.5 * TICK as f32 } else { 0.0 };
            rig.bones(&fish, &mut motion, TICK as f32);
            for (most, now) in most.iter_mut().zip([motion.bent[0].at, -motion.bent[5].at]) {
                if now > most.0 {
                    *most = (now, tick);
                }
            }
        }
        println!("head {:.2} rad after {} ticks, tail {:.2} rad after {}", most[0].0, most[0].1, most[1].0, most[1].1);
        assert!(most[0].0 > 0.05 && most[1].0 > 0.05 && most[1].1 > most[0].1);
    }

    #[test]
    fn nothing_comes_apart_and_nothing_jumps() {
        let (skin, rig) = model();
        for (id, length) in [(3, 0.28), (8, 0.5), (11, 0.6)] {
            let mut motion = Motion::default();
            let mut fish = fish(id, length);
            let mut last: Option<Vec<Vec3>> = None;
            let mut fastest = 0.0f32;
            for tick in 0..1500 {
                let (doing, wish, spin) = match tick / 300 {
                    0 => (Doing::Hold, 0.0, 0.0),
                    1 => (Doing::Cruise, 0.5, 0.6),
                    2 => (Doing::Flee, 3.4, if tick < 612 { 13.0 } else { 0.4 }),
                    3 => (Doing::Leap, 3.5, 0.0),
                    _ => (Doing::Hide, 0.0, -0.8),
                };
                fish.doing = doing;
                fish.pace += (wish - fish.pace).clamp(-0.1, 0.36);
                fish.yaw += spin * TICK as f32;
                fish.deep = if (950..990).contains(&tick) { -0.3 } else { 0.4 };
                let bones = rig.bones(&fish, &mut motion, TICK as f32);
                assert!(bones.iter().all(|bone| bone.is_finite()));
                let now = joints(&rig, &bones);
                for (i, bone) in skin.bones.iter().enumerate() {
                    let Some(parent) = bone.parent.map(|parent| parent as usize) else { continue };
                    let long = rig.rest[i].distance(rig.rest[parent]) * length / LENGTH;
                    assert!((now[i].distance(now[parent]) - long).abs() < 1e-4, "{} comes off in tick {tick}", bone.name);
                }
                if let Some(last) = &last {
                    let fast = now.iter().zip(last).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max) / TICK as f32;
                    // As fast as a tail is that beats, and not more.
                    fastest = fastest.max(fast / length);
                    assert!(fast < 12.0 * length, "in tick {tick} something moves at {fast:.1} m/s");
                }
                last = Some(now);
            }
            println!("{length} m: at most {fastest:.1} lengths a second around its middle");
        }
    }

    #[test]
    fn it_moves_the_same_at_every_frame_rate_and_never_stands_still() {
        let (_, rig) = model();
        let fish = Fish { doing: Doing::Hold, ..fish(5, 0.5) };
        let after = |rate: u32| {
            let mut motion = Motion::default();
            (0..rate * 4).map(|_| end(&rig, &rig.bones(&fish, &mut motion, 1.0 / rate as f32))).collect::<Vec<_>>()
        };
        let (slow, fast) = (after(60), after(240));
        let apart = slow.iter().skip(60).zip(fast.iter().skip(243).step_by(4)).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
        println!("{:.1} mm apart", apart * 1000.0);
        assert!(apart < 0.006);
        let moves = slow.windows(30).skip(60).all(|part| part.iter().any(|at| at.distance(part[0]) > 0.0015));
        assert!(moves, "its tail stood still for half a second");
    }
}
