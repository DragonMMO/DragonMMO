//! Wings: they open and close like fans, and their fingers bend like bows.

use dragon_core::glam::{Mat3, Quat, Vec3, Vec3A};
use dragon_core::smoothstep;
use flight::anatomy::{ACROSS, ARM, CHEST, ELBOW_FOLD, HAND, WING, mirror, mirror_axis};
use world::skin::Bone;

use crate::{Body, Placed, Spring, airborne};

/// How a closed wing lies along the body: the way of each bone, and out of its upper side. These are for the right wing.
struct Fold {
    /// Upper arm, forearm, and the two bones of the skin behind the elbow.
    arm: [[Vec3; 2]; 4],
    /// The three parts of the innermost finger and of the leading one. Those between lie in between. All of them hang below
    /// the forearm, and the leading one is the lowest. In any other order the skin between them turns inside out and cuts
    /// through itself.
    fingers: [[[Vec3; 2]; 2]; 3],
}

/// The bones of [`Fold::arm`].
const ARM_BONES: [&str; 4] = ["wing_upper", "wing_forearm", "wing_web_01", "wing_web_02"];

/// The ways to fold them, in the order of [`Body::fold`].
const FOLDS: [Fold; 4] = [
    // The usual one: wrists beside the neck, and the skin stands out like boards.
    Fold {
        arm: [
            [Vec3::new(0.55, 0.45, 0.70), Vec3::new(0.74, 0.61, -0.28)],
            [Vec3::new(0.09, -0.01, -1.00), Vec3::new(0.99, 0.10, 0.07)],
            [Vec3::new(-0.16, -0.35, 0.92), Vec3::new(0.71, 0.69, 0.11)],
            [Vec3::new(-0.09, -0.21, 0.97), Vec3::new(0.73, 0.68, 0.06)],
        ],
        fingers: [
            [[Vec3::new(0.17, -0.31, 1.00), Vec3::new(0.94, 0.33, 0.09)], [Vec3::new(0.11, -0.82, 1.00), Vec3::new(0.98, 0.17, 0.01)]],
            [[Vec3::new(0.04, -0.15, 1.00), Vec3::new(0.94, 0.33, 0.09)], [Vec3::new(0.04, -0.18, 1.00), Vec3::new(0.98, 0.17, 0.01)]],
            [[Vec3::new(-0.11, -0.13, 1.00), Vec3::new(0.94, 0.33, 0.09)], [Vec3::new(-0.14, 0.08, 1.00), Vec3::new(0.98, 0.17, 0.01)]],
        ],
    },
    // Tucked: elbows low at the back, and all fingers together along the flanks, like a bird.
    Fold {
        arm: [
            [Vec3::new(0.50, 0.18, 0.85), Vec3::new(0.75, 0.48, -0.45)],
            [Vec3::new(0.17, -0.38, -0.91), Vec3::new(0.98, 0.22, 0.05)],
            [Vec3::new(-0.11, -0.09, 0.99), Vec3::new(0.65, 0.73, 0.18)],
            [Vec3::new(-0.08, -0.03, 1.00), Vec3::new(0.57, 0.81, 0.11)],
        ],
        fingers: [
            [[Vec3::new(0.06, 0.12, 1.00), Vec3::new(0.88, 0.47, -0.07)], [Vec3::new(-0.01, -0.28, 0.96), Vec3::new(0.99, 0.10, 0.07)]],
            [[Vec3::new(0.02, 0.02, 1.00), Vec3::new(0.97, 0.24, -0.08)], [Vec3::new(-0.08, -0.16, 0.98), Vec3::new(0.92, 0.38, 0.01)]],
            [[Vec3::new(-0.13, -0.06, 0.99), Vec3::new(0.77, 0.64, -0.01)], [Vec3::new(-0.12, -0.08, 0.99), Vec3::new(0.95, 0.26, 0.12)]],
        ],
    },
    // Raised: the wrists are the highest point, and the fingers sweep down from there.
    Fold {
        arm: [
            [Vec3::new(0.54, 0.57, 0.61), Vec3::new(0.68, 0.60, -0.41)],
            [Vec3::new(0.15, 0.29, -0.95), Vec3::new(0.97, 0.25, 0.08)],
            [Vec3::new(0.09, -0.44, 0.89), Vec3::new(0.76, 0.57, 0.33)],
            [Vec3::new(0.02, -0.14, 0.99), Vec3::new(0.78, 0.62, 0.10)],
        ],
        fingers: [
            [[Vec3::new(0.26, -0.53, 0.81), Vec3::new(0.93, 0.38, 0.01)], [Vec3::new(0.08, -0.97, 0.23), Vec3::new(0.99, 0.12, -0.01)]],
            [[Vec3::new(0.21, -0.34, 0.92), Vec3::new(0.95, 0.29, 0.14)], [Vec3::new(-0.25, -0.68, 0.69), Vec3::new(0.96, 0.27, -0.08)]],
            [[Vec3::new(-0.10, -0.40, 0.92), Vec3::new(0.92, 0.39, 0.11)], [Vec3::new(-0.31, -0.18, 0.93), Vec3::new(1.00, 0.04, 0.06)]],
        ],
    },
    // Draped: the elbows are the highest point, and the skin hangs from them like a cloak.
    Fold {
        arm: [
            [Vec3::new(0.58, 0.53, 0.62), Vec3::new(0.66, 0.47, -0.58)],
            [Vec3::new(0.25, -0.50, -0.83), Vec3::new(0.98, 0.21, -0.03)],
            [Vec3::new(0.07, -0.32, 0.94), Vec3::new(0.68, 0.67, 0.31)],
            [Vec3::new(-0.04, -0.38, 0.92), Vec3::new(0.84, 0.50, 0.20)],
        ],
        fingers: [
            [[Vec3::new(-0.05, 0.08, 1.00), Vec3::new(0.93, 0.37, 0.02)], [Vec3::new(0.25, -0.39, 0.89), Vec3::new(0.91, 0.32, 0.25)]],
            [[Vec3::new(-0.09, -0.09, 0.99), Vec3::new(0.96, 0.29, 0.02)], [Vec3::new(0.01, -0.22, 0.97), Vec3::new(0.99, 0.10, -0.04)]],
            [[Vec3::new(-0.18, -0.08, 0.98), Vec3::new(0.93, 0.36, -0.08)], [Vec3::new(-0.07, -0.04, 0.99), Vec3::new(1.00, 0.04, 0.04)]],
        ],
    },
];

/// How much of the twist of the wing each finger takes.
const TWIST: [f32; 4] = [0.45, 0.55, 0.70, 0.90];
/// Radians that the closed wings of a hatchling point farther outwards than those of an adult: the forearm,
/// and the fingers with the skin behind the elbow. More of these gets in the way of its hind legs.
const WIDER: [f32; 2] = [0.22, 0.13];
/// Radians that the second and third part of a finger bend for a push as strong as the weight.
const BEND: [f32; 2] = [0.22, 0.16];

#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    bend: Spring,
    /// The last angle of the flap, and how fast it changed.
    flap: Option<[f32; 2]>,
}

struct Part {
    bone: usize,
    /// How it lies when the wing is closed, compared with a wing that closes like a plain fan, for each way to fold it.
    closed: [Quat; 4],
    /// Turning around this one lifts its end out of the wing.
    lift: Vec3,
}

impl Part {
    /// The same for a dragon with a bit of each way.
    fn closed(&self, fold: &[f32; 4]) -> Quat {
        let most = (0..4).max_by(|&a, &b| fold[a].total_cmp(&fold[b])).unwrap_or(0);
        let sum = (0..4).fold(Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), |sum, i| {
            let near = if self.closed[i].dot(self.closed[most]) < 0.0 { -fold[i] } else { fold[i] };
            sum + self.closed[i] * near
        });
        sum.normalize()
    }
}

pub struct Wing {
    side: usize,
    shoulder: usize,
    hand: usize,
    thumb: usize,
    upper: Part,
    forearm: Part,
    webs: [Part; 2],
    fingers: [[Part; 3]; 4],
}

/// How the parts of a wing are turned that opens and closes in its own plane.
struct Fan {
    arm: Quat,
    forearm: Quat,
    hand: Quat,
    fingers: [Quat; 4],
    webs: [Quat; 2],
}

impl Fan {
    fn new(body: &Body, side: usize) -> Self {
        let (anatomy, open, elbow) = (body.anatomy, body.pose.open[side], body.pose.elbow[side]);
        let across = Vec3::from(mirror_axis(ACROSS.normalize(), side));
        let along = Vec3::from(anatomy.hinges[WING[side] + ARM].axis);
        let twisted = |share: f32| Quat::from_axis_angle(along, body.pose.twist[side] * share);
        let arm = body.turn(WING[side] + ARM);
        let hand = body.turn(WING[side] + HAND);
        let fold = Quat::from_axis_angle(across, ELBOW_FOLD * (1.0 - elbow));
        let chest = body.turn(CHEST);
        Self {
            arm,
            forearm: arm * twisted(0.2) * fold,
            hand: hand * twisted(0.45) * fold,
            fingers: std::array::from_fn(|i| hand * twisted(TWIST[i]) * fold * Quat::from_axis_angle(across, anatomy.finger_fold(i, open))),
            webs: [0.8, 0.6].map(|share| chest.slerp(arm, share)),
        }
    }
}

/// The turn from one way and side to another.
fn between(from: [Vec3; 2], to: [Vec3; 2]) -> Quat {
    let frame = |[along, up]: [Vec3; 2]| {
        let along = along.normalize();
        let up = (up - along * up.dot(along)).normalize();
        Quat::from_mat3(&Mat3::from_cols(along, up, along.cross(up)))
    };
    (frame(to) * frame(from).inverse()).normalize()
}

/// How the names of bones of each wing end.
pub const SIDES: [&str; 2] = ["R", "L"];

impl Wing {
    /// `standing` is a dragon of the size of the model that stands with closed wings.
    pub fn new(bones: &[Bone], side: usize, find: &impl Fn(&str) -> Result<usize, String>, standing: &Body) -> Result<Self, String> {
        let letter = SIDES[side];
        let named = |name: &str| find(&format!("{name}.{letter}"));
        let (fan, chest) = (Fan::new(standing, side), standing.turn(CHEST));
        let part = |name: &str, closed: &dyn Fn(&Fold) -> [Vec3; 2], plain: Quat| {
            let bone = named(name)?;
            let rest = [bones[bone].turn * Vec3::Y, bones[bone].turn * Vec3::Z];
            let up = Vec3::from(mirror(ACROSS, side));
            let closed = std::array::from_fn(|i| {
                let closed = closed(&FOLDS[i]).map(|v| Vec3::from(mirror(v.into(), side)));
                (plain.inverse() * chest * between(rest, closed)).normalize()
            });
            Ok::<_, String>(Part { bone, closed, lift: rest[0].cross(up).normalize() })
        };
        let plain = [fan.arm, fan.forearm, fan.webs[0], fan.webs[1]];
        let arm = |i: usize| part(ARM_BONES[i], &|fold| fold.arm[i], plain[i]);
        let finger = |i: usize| {
            let closed = |fold: &Fold, j: usize| {
                let [inner, leading] = fold.fingers[j];
                [0, 1].map(|k| inner[k].lerp(leading[k], i as f32 / 3.0))
            };
            let part = |j: usize| part(&format!("wing_f{}_0{}", i + 1, j + 1), &|fold| closed(fold, j), fan.fingers[i]);
            Ok::<_, String>([part(0)?, part(1)?, part(2)?])
        };
        Ok(Self {
            side,
            shoulder: named("wing_shoulder")?,
            hand: named("wing_hand")?,
            thumb: named("wing_thumb")?,
            upper: arm(0)?,
            forearm: arm(1)?,
            webs: [arm(2)?, arm(3)?],
            fingers: [finger(0)?, finger(1)?, finger(2)?, finger(3)?],
        })
    }

    pub fn place(&self, rest: &[Vec3A], body: &Body, motion: &mut Motion, placed: &mut [Placed]) {
        let (anatomy, pose, side) = (body.anatomy, body.pose, self.side);
        let shut = smoothstep(0.62, 0.04, pose.open[side]);
        let chest = body.turn(CHEST);

        // Tips stay behind when the arm changes its speed, and the push of the air bends them up.
        let angle = pose.angles[WING[side]];
        let [last, speed] = motion.flap.unwrap_or([angle, 0.0]);
        let quick = (angle - last) / body.seconds.max(1e-4);
        let share = 1.0 - (-body.seconds * 40.0 * anatomy.beat).exp();
        let now = if body.seconds > 1e-4 { speed + (quick - speed) * share } else { speed };
        let behind = -(now - speed) / body.seconds.max(1e-3) * anatomy.pace * anatomy.pace;
        let load = if airborne(pose) { pose.load } else { pose.load.min(0.6) };
        let aim = (load + 0.22 * behind).clamp(-1.2, 2.4) * (1.0 - shut);
        if motion.flap.is_none() {
            motion.bend.at = aim;
        }
        motion.flap = Some([angle, now]);
        let bend = motion.bend.follow(aim, 26.0 * anatomy.beat, 0.45, body.seconds);

        let fan = Fan::new(body, side);
        let laid = |part: &Part, turn: Quat| turn * Quat::IDENTITY.slerp(part.closed(&body.fold), shut);
        // Heads of the young sit between their closed wings, so these point a little outwards.
        let [wider, along] = WIDER.map(|angle| {
            let angle = shut * anatomy.young() * [-angle, angle][side];
            chest * Quat::from_rotation_y(angle) * chest.inverse()
        });
        // A bone that hangs on another one.
        let hangs = |parent: Placed, start: usize, bone: usize| parent.at + parent.turn * ((rest[bone] - rest[start]) * anatomy.size);

        let upper = Placed { turn: laid(&self.upper, fan.arm), at: body.carried(CHEST, rest[self.upper.bone]) };
        placed[self.upper.bone] = upper;
        placed[self.shoulder] = Placed { turn: chest.slerp(upper.turn, 0.25), at: body.carried(CHEST, rest[self.shoulder]) };
        let forearm = Placed { turn: wider * laid(&self.forearm, fan.forearm), at: hangs(upper, self.upper.bone, self.forearm.bone) };
        placed[self.forearm.bone] = forearm;
        let (mut parent, mut start) = (upper, self.upper.bone);
        for (part, turn) in self.webs.iter().zip(fan.webs) {
            let turn = along * laid(part, turn * Quat::from_axis_angle(part.lift, 0.12 * bend));
            parent = Placed { turn, at: hangs(parent, start, part.bone) };
            start = part.bone;
            placed[part.bone] = parent;
        }

        // The wrist gives a little when the hand bends.
        let turn = forearm.turn.slerp(fan.hand, 0.5 * (1.0 - shut));
        let wrist = Placed { turn, at: hangs(forearm, self.forearm.bone, self.hand) };
        for bone in [self.hand, self.thumb] {
            placed[bone] = Placed { turn, at: hangs(wrist, self.hand, bone) };
        }
        for (finger, mut turn) in self.fingers.iter().zip(fan.fingers) {
            let (mut parent, mut start) = (wrist, self.hand);
            for (j, part) in finger.iter().enumerate() {
                if j > 0 {
                    turn *= Quat::from_axis_angle(part.lift, BEND[j - 1] * bend);
                }
                parent = Placed { turn: along * laid(part, turn), at: hangs(parent, start, part.bone) };
                start = part.bone;
                placed[part.bone] = parent;
            }
        }
    }
}
