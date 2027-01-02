//! An animal that hangs in a paw or in jaws, falls, or lies somewhere: nothing carries it, so neck and legs
//! give way. They swing after the trunk, one part after the other. While it lives it kicks.
//!
//! All of this comes on top of an animal that stands, and takes over within a moment.

use std::f32::consts::TAU;

use dragon_core::glam::{Affine3A, DVec3, Mat3, Quat, Vec3};
use dragon_core::{lerp, smoothstep};
use protocol::Animal;
use protocol::animal::ENDS;

use crate::Spring;
use crate::hoofed::{Form, HEAD, NECK, Placed, Rig, waver};

/// How it hangs when a claw has its back, as in the pose `Limp` of the model. From the hips to the head, in
/// degrees nose down as differences from the model at rest, and the same for one that still lives.
const HANGS: [f32; 8] = [-24.0, -10.0, 6.0, 24.0, 50.0, 76.0, 96.0, 110.0];
const LIVES: [f32; 8] = [-14.0, -8.0, 2.0, 10.0, 4.0, 4.0, 6.0, 14.0];
/// Where the parts of its legs point: outwards, down and back. In front and behind.
const LEGS: [[Vec3; 4]; 2] = [
    [Vec3::new(0.02, -1.0, 0.10), Vec3::new(0.06, -1.0, 0.16), Vec3::new(0.0, -1.0, -0.02), Vec3::new(0.0, -1.0, 0.25)],
    [Vec3::new(0.05, -1.0, -0.30), Vec3::new(0.06, -1.0, 0.30), Vec3::new(0.0, -1.0, 0.06), Vec3::new(0.0, -1.0, 0.18)],
];
/// Neck, front legs and hind legs swing as quickly as this, in radians per second.
const SWINGS: [f32; 3] = [6.5, 9.0, 8.0];

/// How far a paw or the jaws that hold it are drawn from where the simulation has them, and the jaws if it is those.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    pub shift: Vec3,
    pub jaws: Option<Jaws>,
}

/// Jaws around something, as they are drawn.
#[derive(Clone, Copy, Debug)]
pub struct Jaws {
    /// The bite, and the joint of the jaws.
    pub at: DVec3,
    pub joint: DVec3,
    /// The way out of the mouth, and the way to the upper jaw.
    pub out: Vec3,
    pub up: Vec3,
    /// How far the lower jaw is turned up from the model at rest, where the mouth is a little open.
    pub shut: f32,
    /// The size of the dragon, and how much of a hatchling it is.
    pub size: f32,
    pub young: f32,
}

impl Jaws {
    /// How high the lower gums and the palate are above the line that goes out of the mouth from the joint, so many
    /// metres from there. The tongue gives way.
    fn room(&self, out: f32) -> [f32; 2] {
        // Measured on the model.
        let out = (out / self.size).clamp(0.15, 1.1);
        let gums = lerp(-0.05, -0.10, self.young) + out * self.shut.tan();
        [gums * self.size, (0.02 + 0.21 * out).min(0.195) * self.size]
    }
}

#[derive(Clone, Debug, Default)]
pub struct Motion {
    /// 1 for one that hangs loose, and 0 for one on its feet. And how much it still kicks.
    loose: Spring,
    lives: Spring,
    /// Its speed a moment ago. What hangs on it lags behind that.
    speed: Option<Vec3>,
    /// How far neck, front legs and hind legs swing back and to the right.
    swings: [[Spring; 2]; 3],
    kicks: f32,
    /// How it is turned, and what is left of a sudden turn.
    turn: Option<Quat>,
    left: Quat,
    was: bool,
    /// From where the simulation has it to where it is drawn.
    shift: Vec3,
    /// The jaws that have it or had it last, and how much of their grip there is, from 0 to 1.
    jaws: Option<Jaws>,
    grip: f32,
    /// How far it lies along the mouth with its legs behind, from 0 to 1.
    pub(crate) along: f32,
}

impl Motion {
    /// Follows the drawn paw or jaws, without a jump when they take hold or let go.
    pub fn shifted(&mut self, held: Option<Held>, seconds: f32) -> Vec3 {
        let jaws = held.and_then(|held| held.jaws);
        // Jaws move quickly, and what they hold goes with them.
        let quick = if jaws.is_some() { 24.0 } else { 9.0 };
        self.shift += (held.map_or(Vec3::ZERO, |held| held.shift) - self.shift) * (1.0 - (-quick * seconds).exp());
        self.grip += (f32::from(jaws.is_some()) - self.grip) * (1.0 - (-14.0 * seconds).exp());
        self.jaws = jaws.or(self.jaws);
        self.shift
    }

    /// How it is turned. Getting up is no jump either.
    pub fn turned(&mut self, animal: &Animal, seconds: f32) -> Quat {
        let now = animal.turned();
        if self.was != animal.loose.is_some() {
            self.was = !self.was;
            self.left = self.turn.map_or(Quat::IDENTITY, |before| before * now.inverse());
        }
        self.left = self.left.slerp(Quat::IDENTITY, 1.0 - (-6.0 * seconds).exp());
        let turn = (self.left * now).normalize();
        self.turn = Some(turn);
        turn
    }
}

impl Rig {
    /// Lets neck and legs of an animal that stands give way as far as it is loose. Gives how large each bone is:
    /// what has slid into a throat gets thin.
    pub(crate) fn hang_loose(
        &self,
        form: &Form,
        animal: &Animal,
        turn: Quat,
        motion: &mut Motion,
        seconds: f32,
        placed: &mut [Placed],
    ) -> Vec<f32> {
        let size = form.size;
        let quick = 1.0 / size.sqrt();
        let loose = motion.loose.follow(f32::from(animal.loose.is_some()), 11.0 * quick, 1.0, seconds).clamp(0.0, 1.0);
        let mut scales = vec![1.0; placed.len()];
        let Some(own) = animal.loose.or((loose > 1e-3).then_some(protocol::animal::Loose {
            turn,
            velocity: Vec3::ZERO,
            held: None,
            alive: true,
            gone: 0.0,
        })) else {
            (motion.speed, motion.swings) = (None, Default::default());
            return scales;
        };
        let lives = motion.lives.follow(f32::from(own.alive), 5.0 * quick, 1.0, seconds).clamp(0.0, 1.0);

        // What pulls at its legs: its weight, how it speeds up, and the wind of its way.
        let before = motion.speed.get_or_insert(own.velocity);
        *before += (own.velocity - *before) * (1.0 - (-6.0 * seconds).exp());
        let gains = ((own.velocity - *before) * 6.0).clamp_length_max(25.0);
        let wind = own.velocity * (own.velocity.length() * 0.006);
        let pull = turn.inverse() * (Vec3::NEG_Y * 9.81 - gains - wind);
        let far = |way: f32| 1.15 * (way.atan2((-pull.y).max(0.25 * pull.length())) / 1.15).tanh();
        let aims = [far(pull.z), far(pull.x)];
        for (swing, quickly) in motion.swings.iter_mut().zip(SWINGS) {
            for (own, aim) in swing.iter_mut().zip(aims) {
                own.follow(aim, quickly * quick, 0.32, seconds);
            }
        }
        motion.kicks = (motion.kicks + 2.7 * quick * seconds).fract();
        let kick = |i: usize| (TAU * (motion.kicks + [0.0, 0.42, 0.55, 0.13][i])).sin();
        let wild = lives * loose * (0.75 + 0.25 * waver(motion.kicks * 0.5 + animal.id.0 as f32));

        // Its head goes down a throat first. What is still outside follows it in a line, with the legs behind.
        let depth = lerp(ENDS[0], ENDS[1], own.gone) * size;
        let inside = |z: f32| smoothstep(depth + 0.10 * size, depth - 0.12 * size, z);
        let (enters, long) = match motion.jaws.filter(|_| own.held.is_some()) {
            Some(jaws) => (smoothstep(0.15, 0.85, (turn * Vec3::Z).dot(jaws.out)) * motion.grip, 1.11 * jaws.size),
            None => (smoothstep(0.0, 0.18, own.gone), 0.8 * size),
        };
        let folds = |z: f32| enters * smoothstep(depth + long + 0.20 * size, depth + long - 0.16 * size, z);
        // Legs that hang over the edge of the lower jaw cannot swing back through it.
        let leans = |z: f32| enters * smoothstep(depth + long + 0.75 * size, depth + long + 0.30 * size, z);
        // They lie on the lower jaw, which is lower the farther the mouth is open.
        let opens = motion.jaws.map_or(0.0, |jaws| (-jaws.shut).max(0.0));
        motion.along = enters;
        // The throat of an adult has room for a whole animal.
        let tight = motion.jaws.map_or(0.45, |jaws| (1.0 - 0.15 * jaws.size / form.thick).clamp(0.0, 0.45));
        let narrows = |z: f32| if own.gone > 0.0 { tight * enters * smoothstep(depth + 0.50 * size, depth + 0.08 * size, z) } else { 0.0 };

        let [neck, front, hind] = motion.swings.map(|swing| swing.map(|own| own.at));
        let mut down = [0.0; 8];
        let mut right = [0.0; 8];
        for i in 0..8 {
            down[i] = lerp(HANGS[i], LIVES[i], lives).to_radians();
            if i >= NECK {
                down[i] += self.higher[i];
                let share = [0.25, 0.5, 0.8, 1.0][i - NECK];
                down[i] += share * (0.8 * neck[0] + 0.16 * wild * kick(1));
                right[i] = share * (0.7 * neck[1] + 0.35 * wild * kick(3));
            } else {
                // The trunk bends with its kicks.
                down[i] += wild * 0.10 * (i as f32 - 1.5) * kick(0);
                right[i] = wild * 0.12 * (i as f32 - 1.5) * kick(2);
            }
        }
        if enters > 0.0 {
            for i in 0..8 {
                // Along the throat, as far as the neck of an animal gets straight.
                let along = [0.0, 0.0, 0.0, 0.0, 28.0, 36.0, 40.0, -30.0f32][i].to_radians() + if i >= NECK { self.higher[i] } else { 0.0 };
                (down[i], right[i]) = (lerp(down[i], along, enters), lerp(right[i], 0.0, enters));
            }
        }
        let mut hangs = self.trunk(form, &down, &right, 0.0);
        self.hang(form, &mut hangs, self.jaw, Quat::from_rotation_x(-lerp(0.22, 0.30 + 0.12 * kick(1), lives)));
        for ear in self.ears {
            let side = form.rest[ear].x.signum();
            self.hang(form, &mut hangs, ear, Quat::from_rotation_z(-side * lerp(0.9, 0.35, lives)));
        }
        self.hang(form, &mut hangs, self.tail, Quat::from_rotation_x(-0.3 + 0.4 * hind[0]));
        for (i, leg) in self.legs.iter().enumerate() {
            let [back, right] = if i < 2 { front } else { hind };
            let side = form.rest[leg[0]].x.signum();
            let hip = hangs[leg[0]].at;
            let (folded, leant) = (folds(hip.z), leans(hip.z));
            for (k, &bone) in leg.iter().enumerate() {
                if k > 0 {
                    let from = hangs[leg[k - 1]];
                    hangs[bone].at = from.at + from.turn * (form.rest[bone] - form.rest[leg[k - 1]]);
                }
                let way = LEGS[usize::from(i >= 2)][k] * Vec3::new(side, 1.0, 1.0);
                // The lower parts swing farther and later. A kick folds them.
                let swings = [0.75, 1.0, 1.15, 1.3][k];
                let late = (TAU * (motion.kicks + [0.0, 0.42, 0.55, 0.13][i] - 0.13 * k as f32)).sin();
                let kicks = wild * [0.65, 0.75, 0.6, 0.5][k] * late;
                let bends = wild * [-0.35, 0.55, 0.75, 0.4][k] * if i < 2 { 1.0 } else { -0.6 };
                let back = back * swings + kicks + bends;
                let back = lerp(lerp(back, 0.45 + 0.35 * back.tanh(), leant), 1.45 - opens, folded);
                let way = Quat::from_rotation_z(right * swings * (1.0 - folded)) * Quat::from_rotation_x(-back) * way;
                let rest = leg.get(k + 1).map_or(Vec3::NEG_Y, |&next| form.rest[next] - form.rest[bone]);
                hangs[bone].turn = Quat::from_rotation_arc(rest.normalize(), way.normalize());
            }
        }

        // From standing to hanging, joint by joint.
        let stands = placed.to_vec();
        for i in 0..placed.len() {
            let turn = stands[i].turn.slerp(hangs[i].turn, loose);
            let hips = i == self.chain[0];
            let at = match self.parents[i].filter(|_| !hips) {
                Some(parent) => placed[parent].at + placed[parent].turn * (form.rest[i] - form.rest[parent]),
                None => stands[i].at.lerp(hangs[i].at, loose),
            };
            placed[i] = Placed { turn, at };
        }
        if own.gone > 0.0 {
            let axis = Vec3::Y * form.middle;
            // A leg slides in after its hip.
            for leg in &self.legs {
                let hip = placed[leg[0]].at;
                let thin = smoothstep(hip.z - 0.10 * size, hip.z + 0.45 * size, depth);
                let hip = hip.with_z(hip.z.max(depth));
                for &bone in &leg[1..] {
                    placed[bone].at = placed[bone].at.lerp(hip, thin);
                    scales[bone] = 1.0 - 0.97 * thin;
                }
            }
            // The mouth gets narrow at the back, so horns and ears lie down.
            let skull = self.chain[HEAD];
            let tight = 1.0 - 0.45 * enters * smoothstep(depth + 0.60 * size, depth + 0.25 * size, placed[skull].at.z);
            for i in skull..placed.len() {
                if i == skull || self.parents[i] == Some(skull) {
                    scales[i] = tight;
                }
            }
            for (bone, scale) in placed.iter_mut().zip(&mut scales) {
                let thin = inside(bone.at.z);
                *scale = scale.min(1.0 - 0.97 * thin);
                // What is not inside yet already gets narrower, and nothing goes on straight through the neck.
                let near = narrows(bone.at.z);
                let z = lerp(bone.at.z, bone.at.z.max(depth), thin);
                bone.at = bone.at.lerp(axis.with_z(z), thin.max(near));
            }
        }
        scales
    }
}

impl Motion {
    /// Lays what is in the jaws on the lower one. It only gives way where the palate reaches it, and then a bit to the
    /// sides. `thick` is how far each bone is from the skin, from the middle of the trunk for those of the trunk, `own`
    /// is 1 for one that lies there for itself and 0 for one that goes with the trunk, and `place` is where the
    /// simulation has the prey.
    pub(crate) fn press(
        &self,
        place: DVec3,
        bones: &mut [Affine3A],
        thick: impl Fn(usize) -> f32,
        own: impl Fn(usize) -> f32,
        joints: impl Fn(usize) -> Vec3,
    ) {
        let Some(jaws) = self.jaws.filter(|_| self.grip > 0.01) else { return };
        let (out, up, right) = (jaws.out, jaws.up, jaws.out.cross(jaws.up));
        let joint = (jaws.joint - place).as_vec3() - self.shift;
        // How far something fits in there, and where its middle lies then.
        let lies = |along: f32, thick: f32| {
            let [gums, palate] = jaws.room(along);
            let fits = (0.5 * (palate - gums) / thick).clamp(0.35, 1.0);
            (fits, gums + thick * fits)
        };
        let wide = lerp(0.22, 0.45, jaws.young) * jaws.size + 0.12;
        for (i, bone) in bones.iter_mut().enumerate() {
            let off = joints(i) - joint;
            let (along, aside) = (off.dot(out), off.dot(right));
            let within = self.grip * smoothstep(1.40 * jaws.size, 1.10 * jaws.size, along) * (-(aside / wide).powi(2)).exp();
            // The middle of the trunk is on a line through the bite.
            let thick = thick(i);
            let middle = lerp((jaws.at - jaws.joint).as_vec3().dot(up), off.dot(up), own(i));
            let (fits, high) = lies(along, thick);
            let (flat, lifts) = ((1.0 - fits) * within, (high - middle) * within);
            // The mouth is a wedge.
            let step = 0.05 * jaws.size;
            let slope = (lies(along + step, thick).1 - lies(along - step, thick).1) / (2.0 * step) * within;
            let outer = |a: Vec3, b: Vec3| Mat3::from_cols(a * b.x, a * b.y, a * b.z);
            let press = Mat3::IDENTITY - outer(up, up) * flat + outer(right, right) * (0.15 * flat) + outer(up, out) * slope;
            let fixed = joint + up * middle + right * aside + out * along;
            *bone = Affine3A::from_mat3_translation(press, fixed - press * fixed + up * lifts) * *bone;
        }
    }
}
