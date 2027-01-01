//! Legs: they reach for their feet, and paws roll over their toes.

use dragon_core::glam::{Mat3, Quat, Vec3, Vec3A};
use dragon_core::{lerp, smoothstep};
use flight::anatomy::{Anatomy, ROOT};
use flight::legs::tucked;

use crate::{Body, Placed, Spring, airborne};

/// Shoulder blade, upper leg, lower leg and paw. Hind legs have no blade of their own.
const FRONT: [&str; 4] = ["clavicle", "upperarm", "forearm", "hand"];
const BACK: [&str; 4] = ["pelvis", "thigh", "shin", "foot"];
const TOES: [&str; 5] = ["dew", "toe1", "toe2", "toe3", "toe4"];
/// Metres from the ground to the joints of the toes, around which a paw rolls.
pub const BALL: f32 = 0.18;
/// How far a paw is rolled when the legs are tucked in, and when they reach for the ground.
const ROLLED: [[f32; 2]; 2] = [[1.45, -0.30], [1.75, -0.15]];
/// The same for a front paw that stretches out to catch something, and for one that holds it. And how far
/// the toes are curled then.
const GRIPS: [f32; 2] = [-0.35, 0.30];
const CURLS: [f32; 2] = [-0.30, 0.62];

#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    started: bool,
    /// Where a paw points on the ground. It stays that way until it lifts.
    heading: f32,
    /// How far the heel is lifted, in radians.
    roll: Spring,
    /// 1 with all toes on the ground.
    flat: f32,
    /// 1 for a leg that belongs to the ground, and 0 for one that hangs in the air.
    stands: f32,
    /// How its three parts were turned, as the body sees them.
    turns: [Quat; 3],
    /// How the toes are turned against the paw.
    toes: Quat,
}

pub struct Leg {
    leg: usize,
    /// Blade, upper leg, lower leg and paw.
    bones: [usize; 4],
    toes: [[usize; 2]; 5],
    /// The middle of the paw on the ground, at rest.
    paw: Vec3A,
}

/// The heading of a turn around the vertical.
fn heading(turn: Quat) -> f32 {
    let ahead = turn * Vec3::NEG_Z;
    (-ahead.x).atan2(-ahead.z)
}

/// Moves a bone so that it points along `now`, with `side` out of the plane in which its leg bends.
fn frame(along: Vec3A, side: Vec3A) -> Quat {
    let along = along.normalize();
    let side = (side - along * side.dot(along)).normalize();
    Quat::from_mat3(&Mat3::from_cols(along.into(), side.into(), along.cross(side).into()))
}

/// How a paw is turned that strikes: its toes point away from the shoulder, and its back is `up`.
fn strikes(away: Vec3A, up: Vec3A) -> Quat {
    let up = up.normalize_or(Vec3A::Y);
    let ahead = (away - up * away.dot(up)).normalize_or(up.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(ahead.cross(up).into(), up.into(), (-ahead).into()))
}

/// The same turn, the short way around.
fn near(turn: Quat) -> Quat {
    if turn.w < 0.0 { -turn } else { turn }
}

impl Leg {
    pub fn new(leg: usize, find: &impl Fn(&str) -> Result<usize, String>) -> Result<Self, String> {
        let letter = ["R", "L"][leg % 2];
        let (names, short) = if leg < 2 { (FRONT, 'f') } else { (BACK, 'h') };
        let named = |name: &str| if name == "pelvis" { find(name) } else { find(&format!("{name}.{letter}")) };
        let toe = |name: &str| Ok::<_, String>([named(&format!("{short}_{name}_a"))?, named(&format!("{short}_{name}_b"))?]);
        let own = [named(names[0])?, named(names[1])?, named(names[2])?, named(names[3])?];
        let model = Anatomy::new(flight::anatomy::MODEL);
        Ok(Self {
            leg,
            bones: own,
            toes: [toe(TOES[0])?, toe(TOES[1])?, toe(TOES[2])?, toe(TOES[3])?, toe(TOES[4])?],
            paw: model.feet[leg] + ROOT,
        })
    }

    /// The bone of the paw, and the middle of its sole at rest.
    pub fn sole(&self) -> (usize, Vec3A) {
        (self.bones[3], self.paw)
    }

    pub fn hip(&self) -> usize {
        self.bones[1]
    }

    /// All bones that hang on the hip.
    pub fn below(&self) -> impl Iterator<Item = usize> + '_ {
        self.bones[2..].iter().chain(self.toes.as_flattened()).copied()
    }

    /// `model` is where the bones of the model start at rest, and `rest` where those of this dragon do, with the hips in the
    /// same place.
    pub fn place(&self, model: &[Vec3A], rest: &[Vec3A], body: &Body, motion: &mut Motion, placed: &mut [Placed]) {
        let (anatomy, seconds) = (body.anatomy, body.seconds);
        let size = anatomy.size;
        let step = body.pose.feet[self.leg];
        let paw = Vec3A::from(step.at);
        let front = self.leg < 2;
        let of = Anatomy::leg_body(self.leg);
        let turn = body.turn(of);
        let [blade, hip, knee, ankle] = self.bones.map(|bone| rest[bone]);
        let sole = self.paw + ankle - model[self.bones[3]];
        // From the line between hip and ankle to the knee.
        let old = (ankle - hip).normalize();
        let bent = (knee - hip) - old * (knee - hip).dot(old);
        let quick = 1.0 / anatomy.pace;
        let ease = |pace: f32| if motion.started { 1.0 - (-pace * quick * seconds).exp() } else { 1.0 };

        // How the paw stands: with the ground, or with the body in the air.
        let air = airborne(body.pose);
        // A paw that strikes belongs to neither of them. It has its palm where it goes.
        let swings = if front { body.pose.swings[self.leg].clamp(0.0, 1.0) } else { 0.0 };
        let stands = if air { step.down } else { 1.0 } * (1.0 - swings);
        motion.stands += (stands - motion.stands) * ease(lerp(3.0, 12.0, swings));
        motion.flat += (step.down - motion.flat) * ease(if step.down > 0.5 { 3.0 } else { 2.0 });
        if step.down < 0.5 || !motion.started {
            motion.heading = heading(turn);
        }
        let ground = Quat::from_rotation_arc(Vec3::Y, step.up.normalize_or(Vec3::Y)) * Quat::from_rotation_y(motion.heading);
        let base = turn.slerp(ground, motion.stands);

        // The angle of the leg, where more is farther ahead than at rest.
        let start = body.carried(of, hip);
        let base = if swings > 0.0 { base.slerp(strikes(paw - start, step.up.into()), smoothstep(0.0, 1.0, swings)) } else { base };
        let ahead = |line: Vec3A| (-line.z).atan2(-line.y);
        let away = turn.inverse() * (paw - start) / size;
        let swing = (ahead(away) - ahead(sole - hip) + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;

        // The heel lifts when the body has passed the paw, and the paw hangs down while it is in the air.
        let [tuck, reach] = [0.0, 1.0].map(|out| tucked(anatomy, self.leg, out) / size);
        let out = ((turn.inverse() * paw / size - tuck).dot(reach - tuck) / (reach - tuck).length_squared()).clamp(0.0, 1.0);
        let [rolled, reaching] = ROLLED[usize::from(!front)];
        let grip = if front { body.pose.grip[self.leg].clamp(-1.0, 1.0) } else { 0.0 };
        let which = usize::from(grip > 0.0);
        let hanging = lerp(lerp(rolled, reaching, out), GRIPS[which], grip.abs());
        let high = ((away.length() / (sole - hip).length()) - 1.0).min(0.0);
        let stepping = (0.10 - 1.5 * high - 0.35 * swing).clamp(-0.1, 0.95);
        let standing = (-0.55 * swing).clamp(-0.10, 0.85);
        let aim = lerp(hanging, lerp(stepping, standing, step.down), motion.stands);
        if !motion.started {
            motion.roll.at = aim;
        }
        let roll = motion.roll.follow(aim, lerp(3.2, 7.0, grip.abs()) * quick, 0.8, seconds);

        // The shoulder blade glides along the ribs with the leg.
        let (blade_turn, hip_at) = if front {
            let glides = turn * Quat::from_rotation_x((0.20 * swing).clamp(-0.16, 0.16));
            (glides, body.carried(of, blade) + glides * ((hip - blade) * size))
        } else {
            (turn, start)
        };
        if front {
            placed[self.bones[0]] = Placed { turn: blade_turn, at: body.carried(of, blade) };
        }

        // From the ball of the paw to the ankle, as far as the leg can reach.
        let ball = sole + Vec3A::Y * BALL;
        let ball_at = paw + base * (Vec3A::Y * BALL * size);
        let heel = (ankle - ball) * size;
        let rolling = base * Quat::from_rotation_x(-roll);
        let (upper, lower) = (hip.distance(knee) * size, knee.distance(ankle) * size);
        let shortest = (upper * upper + lower * lower - 2.0 * upper * lower * 0.62).sqrt();
        // A leg folds softly, and never all the way.
        let give = 0.10 * size;
        let folds = |far: f32| (shortest + give * ((far - shortest) / give).exp().ln_1p()).min((upper + lower) * 0.992);
        let mut ankle_at = ball_at + rolling * heel;
        for _ in 0..6 {
            let line = ankle_at - hip_at;
            ankle_at = hip_at + line.normalize_or(Vec3A::NEG_Y) * folds(line.length());
            ankle_at = ball_at + (ankle_at - ball_at).normalize_or(Vec3A::Y) * heel.length();
        }
        let given = Quat::from_rotation_arc((rolling * heel).normalize().into(), (ankle_at - ball_at).normalize().into());
        let paw_turn = given * rolling;

        // The knee bends the way it does at rest.
        let line = ankle_at - hip_at;
        let far = line.length().clamp(shortest * 0.5, (upper + lower) * 0.999);
        let way = line.normalize_or(Vec3A::NEG_Y);
        let bends = Quat::from_rotation_arc((turn * old).into(), way.into()) * turn * bent;
        let bends = (bends - way * bends.dot(way)).normalize_or(Vec3A::Z);
        let along = (upper * upper + far * far - lower * lower) / (2.0 * far);
        let knee_at = hip_at + way * along + bends * (upper * upper - along * along).max(0.0).sqrt();
        let (side, old_side) = (way.cross(bends), old.cross(bent));
        let moved =
            |from: [Vec3A; 2], to: [Vec3A; 2]| (frame(to[1] - to[0], side) * frame(from[1] - from[0], old_side).inverse()).normalize();
        let turns = [moved([hip, knee], [hip_at, knee_at]), moved([knee, ankle], [knee_at, ankle_at]), paw_turn];

        // No joint is quicker than this, whatever happens to the dragon.
        let new = !motion.started;
        let most = 16.0 * seconds / anatomy.pace.sqrt();
        for (last, now) in motion.turns.iter_mut().zip(turns) {
            let now = turn.inverse() * now;
            *last = if new { now } else { last.rotate_towards(now, most).normalize() };
        }
        motion.started = true;
        let [thigh, shin, paw_turn] = motion.turns.map(|own| turn * own);
        let knee_at = hip_at + thigh * ((knee - hip) * size);
        let ankle_at = knee_at + shin * ((ankle - knee) * size);
        placed[self.bones[1]] = Placed { turn: thigh, at: hip_at };
        placed[self.bones[2]] = Placed { turn: shin, at: knee_at };
        placed[self.bones[3]] = Placed { turn: paw_turn, at: ankle_at };

        // Toes stay on the ground, or curl in the air.
        let curl = lerp((0.15 + 0.30 * roll).clamp(-0.25, 0.60), CURLS[which], grip.abs());
        // Toes only bend so far, and not at all if the paw does not stand on them.
        let level = near(paw_turn.inverse() * ground);
        let much = level.to_scaled_axis().length();
        let flat = motion.flat * smoothstep(2.4, 1.3, much);
        let level = Quat::IDENTITY.rotate_towards(level, 1.1 * flat);
        motion.toes = if new { level } else { motion.toes.rotate_towards(level, most).normalize() };
        for (i, [first, second]) in self.toes.into_iter().enumerate() {
            // The fifth toe points back and curls the other way.
            let curl = if i == 0 { -curl * lerp(0.6, 1.0, grip.max(0.0)) } else { curl };
            let turn = |much: f32| paw_turn * motion.toes * Quat::from_rotation_x(-curl * much * (1.0 - motion.flat));
            let at = ankle_at + paw_turn * ((rest[first] - ankle) * size);
            placed[first] = Placed { turn: turn(1.0), at };
            placed[second] = Placed { turn: turn(1.9), at: at + placed[first].turn * ((rest[second] - rest[first]) * size) };
        }
    }
}
