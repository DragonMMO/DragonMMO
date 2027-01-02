//! Wings: they open and close like fans, and their fingers bend like bows.

use dragon_core::glam::{Mat3, Quat, Vec3, Vec3A};
use dragon_core::smoothstep;
use flight::anatomy::{ACROSS, ARM, CHEST, ELBOW_FOLD, HAND, WING, mirror, mirror_axis};
use world::skin::Bone;

use crate::{Bearing, Body, Placed, Spring, airborne};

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

/// The ways to fold them: the usual one, and then those in the order of [`Bearing::fold`]. Of all small turns of each bone these
/// let the skin cut through itself the least, tried on many looks. A test measures that.
const FOLDS: [Fold; 7] = [
    // The usual one: wrists beside the neck, and the skin stands out like boards.
    Fold {
        arm: [
            [Vec3::new(0.46, 0.58, 0.67), Vec3::new(0.22, 0.66, -0.72)],
            [Vec3::new(0.24, -0.14, -0.96), Vec3::new(0.78, 0.62, 0.11)],
            [Vec3::new(-0.01, -0.41, 0.91), Vec3::new(0.29, 0.87, 0.39)],
            [Vec3::new(0.11, -0.05, 0.99), Vec3::new(0.32, 0.95, 0.02)],
        ],
        fingers: [
            [[Vec3::new(0.18, -0.22, 0.96), Vec3::new(0.97, 0.18, -0.14)], [Vec3::new(0.04, -0.72, 0.70), Vec3::new(0.98, -0.09, -0.15)]],
            [[Vec3::new(0.06, -0.07, 1.00), Vec3::new(0.96, 0.27, -0.04)], [Vec3::new(-0.10, -0.26, 0.96), Vec3::new(0.99, 0.03, 0.12)]],
            [[Vec3::new(-0.14, -0.04, 0.99), Vec3::new(0.69, 0.71, 0.13)], [Vec3::new(-0.13, 0.15, 0.98), Vec3::new(0.96, -0.22, 0.16)]],
        ],
    },
    // Tucked: elbows low at the back, and all fingers together along the flanks, like a bird.
    Fold {
        arm: [
            [Vec3::new(0.58, 0.32, 0.75), Vec3::new(0.69, 0.31, -0.66)],
            [Vec3::new(0.07, -0.63, -0.78), Vec3::new(0.80, 0.50, -0.33)],
            [Vec3::new(-0.08, -0.10, 0.99), Vec3::new(0.47, 0.87, 0.13)],
            [Vec3::new(-0.05, 0.13, 0.99), Vec3::new(0.41, 0.91, -0.10)],
        ],
        fingers: [
            [[Vec3::new(0.22, 0.27, 0.94), Vec3::new(0.97, 0.06, -0.25)], [Vec3::new(0.10, -0.25, 0.96), Vec3::new(0.92, -0.34, -0.18)]],
            [[Vec3::new(0.02, 0.30, 0.95), Vec3::new(0.95, 0.29, -0.11)], [Vec3::new(-0.12, 0.03, 0.99), Vec3::new(0.98, -0.15, 0.12)]],
            [[Vec3::new(-0.20, 0.31, 0.93), Vec3::new(0.63, 0.77, -0.12)], [Vec3::new(-0.18, 0.27, 0.94), Vec3::new(0.98, -0.07, 0.21)]],
        ],
    },
    // Raised: wrists high above the shoulders, and the fingers hang down behind them.
    Fold {
        arm: [
            [Vec3::new(0.29, 0.72, 0.64), Vec3::new(-0.07, 0.68, -0.73)],
            [Vec3::new(0.24, 0.43, -0.87), Vec3::new(0.71, 0.54, 0.46)],
            [Vec3::new(0.16, -0.28, 0.95), Vec3::new(-0.01, 0.96, 0.29)],
            [Vec3::new(0.16, -0.36, 0.92), Vec3::new(0.06, 0.93, 0.36)],
        ],
        fingers: [
            [[Vec3::new(0.37, -0.53, 0.77), Vec3::new(0.86, 0.50, -0.08)], [Vec3::new(0.06, -0.96, 0.27), Vec3::new(0.90, -0.06, -0.44)]],
            [[Vec3::new(0.08, -0.47, 0.88), Vec3::new(0.96, 0.28, 0.06)], [Vec3::new(-0.13, -0.84, 0.53), Vec3::new(0.99, -0.17, -0.03)]],
            [[Vec3::new(-0.23, -0.43, 0.87), Vec3::new(0.73, 0.52, 0.45)], [Vec3::new(0.10, -0.05, 0.99), Vec3::new(0.98, -0.15, -0.11)]],
        ],
    },
    // Draped: fingers far apart and low, so the wings hang over the flanks like a cloak.
    Fold {
        arm: [
            [Vec3::new(0.54, 0.44, 0.72), Vec3::new(0.60, 0.39, -0.70)],
            [Vec3::new(0.33, -0.25, -0.91), Vec3::new(0.85, 0.50, 0.17)],
            [Vec3::new(-0.13, -0.16, 0.98), Vec3::new(0.61, 0.77, 0.21)],
            [Vec3::new(-0.29, -0.40, 0.87), Vec3::new(0.47, 0.73, 0.49)],
        ],
        fingers: [
            [[Vec3::new(-0.20, -0.32, 0.93), Vec3::new(0.68, 0.63, 0.37)], [Vec3::new(0.07, -0.80, 0.60), Vec3::new(0.97, 0.19, 0.14)]],
            [[Vec3::new(-0.10, -0.05, 0.99), Vec3::new(0.89, 0.43, 0.11)], [Vec3::new(-0.02, 0.02, 1.00), Vec3::new(0.94, -0.34, 0.02)]],
            [[Vec3::new(-0.22, 0.12, 0.97), Vec3::new(0.90, 0.41, 0.15)], [Vec3::new(-0.23, -0.18, 0.95), Vec3::new(0.77, -0.63, 0.07)]],
        ],
    },
    // Arched: elbows high, and the wings stand over the back like those of an angry swan.
    Fold {
        arm: [
            [Vec3::new(0.41, 0.83, 0.38), Vec3::new(0.19, 0.33, -0.92)],
            [Vec3::new(0.40, -0.40, -0.83), Vec3::new(0.60, 0.80, -0.10)],
            [Vec3::new(0.08, -0.26, 0.96), Vec3::new(0.19, 0.95, 0.24)],
            [Vec3::new(-0.05, -0.02, 1.00), Vec3::new(-0.11, 0.99, 0.02)],
        ],
        fingers: [
            [[Vec3::new(0.20, 0.22, 0.95), Vec3::new(0.86, 0.43, -0.28)], [Vec3::new(0.11, -0.41, 0.90), Vec3::new(0.99, -0.04, -0.13)]],
            [[Vec3::new(0.00, 0.29, 0.96), Vec3::new(0.84, 0.52, -0.16)], [Vec3::new(-0.31, 0.05, 0.95), Vec3::new(0.91, -0.26, 0.32)]],
            [[Vec3::new(-0.29, 0.34, 0.89), Vec3::new(0.77, 0.63, 0.01)], [Vec3::new(-0.27, 0.43, 0.86), Vec3::new(0.88, -0.25, 0.40)]],
        ],
    },
    // Flat: the wings lie on the back with their upper side up, like a roof.
    Fold {
        arm: [
            [Vec3::new(0.15, 0.47, 0.87), Vec3::new(-0.21, 0.87, -0.44)],
            [Vec3::new(0.43, -0.16, -0.89), Vec3::new(-0.15, 0.96, -0.24)],
            [Vec3::new(0.23, -0.25, 0.94), Vec3::new(-0.53, 0.78, 0.33)],
            [Vec3::new(-0.19, 0.04, 0.98), Vec3::new(-0.23, 0.97, -0.08)],
        ],
        fingers: [
            [[Vec3::new(0.17, 0.18, 0.97), Vec3::new(0.38, 0.89, -0.23)], [Vec3::new(0.41, -0.37, 0.83), Vec3::new(0.86, 0.46, -0.21)]],
            [[Vec3::new(-0.04, 0.12, 0.99), Vec3::new(0.35, 0.93, -0.10)], [Vec3::new(0.08, -0.12, 0.99), Vec3::new(0.70, 0.72, 0.03)]],
            [[Vec3::new(-0.22, 0.00, 0.97), Vec3::new(-0.02, 1.00, -0.01)], [Vec3::new(-0.23, 0.04, 0.97), Vec3::new(0.81, 0.56, 0.17)]],
        ],
    },
    // Low: wrists down beside the front legs, like those of a bat that walks.
    Fold {
        arm: [
            [Vec3::new(0.60, 0.43, 0.67), Vec3::new(0.47, 0.49, -0.73)],
            [Vec3::new(0.15, -0.77, -0.62), Vec3::new(0.92, 0.34, -0.20)],
            [Vec3::new(-0.20, -0.06, 0.98), Vec3::new(0.53, 0.83, 0.16)],
            [Vec3::new(-0.04, 0.11, 0.99), Vec3::new(0.27, 0.96, -0.10)],
        ],
        fingers: [
            [[Vec3::new(0.14, 0.37, 0.92), Vec3::new(0.99, 0.02, -0.16)], [Vec3::new(0.12, -0.11, 0.99), Vec3::new(0.99, -0.01, -0.12)]],
            [[Vec3::new(-0.13, 0.34, 0.93), Vec3::new(0.96, 0.28, 0.03)], [Vec3::new(-0.09, -0.05, 1.00), Vec3::new(0.99, 0.06, 0.09)]],
            [[Vec3::new(-0.28, 0.33, 0.90), Vec3::new(0.85, 0.52, 0.07)], [Vec3::new(-0.24, 0.37, 0.90), Vec3::new(0.97, 0.14, 0.21)]],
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

/// Radians that a closed wing turns if it is held high behind, or away from the flank. And how much closer together its fingers
/// are if they are held tight, and how much farther apart if they stay open.
const HIGH: f32 = 0.24;
const OUT: f32 = 0.30;
const OPEN: [f32; 2] = [0.10, 0.75];
/// The least that the wings are held away from the flanks, as a share of `OUT`, for each of [`FOLDS`]. Raised and draped ones
/// would have strong hind legs in them.
const LEAST_OUT: [f32; 7] = [0.1, 0.1, 0.4, 0.4, -0.2, -0.2, 0.1];
/// The least of that. Fingers that are closer run through each other.
const CLOSEST: f32 = 0.85;
/// How far above the ground a closed wing stays, for a dragon of the size of the model.
const CLEAR: f32 = 0.50;
/// How long the last part of a finger usually is, compared with the one before.
const LAST: f32 = 1.07;

/// Bones of a wing that have their own way to lie when it is closed: those of [`Fold::arm`], and three of each finger.
const LAID: usize = 16;

impl Fold {
    /// The way that a dragon has with this bearing.
    fn of(bearing: &Bearing) -> Self {
        let usual = 1.0 - bearing.fold.iter().sum::<f32>();
        let much = |i: usize| if i == 0 { usual } else { bearing.fold[i - 1] };
        // Ways are mixed by where bones point. All of them have the upper side of the skin up or outside, so none cancel out.
        let mix = |of: &dyn Fn(&Self) -> [Vec3; 2]| {
            let sum = |k: usize| (0..FOLDS.len()).map(|i| of(&FOLDS[i])[k] * much(i)).sum::<Vec3>();
            [sum(0), sum(1)]
        };
        let least: f32 = LEAST_OUT.iter().enumerate().map(|(i, least)| least * much(i)).sum();
        let turn = Quat::from_rotation_z(OUT * bearing.out.max(least)) * Quat::from_rotation_x(-HIGH * bearing.high);
        Self {
            arm: std::array::from_fn(|i| mix(&|fold| fold.arm[i]).map(|v| turn * v)),
            fingers: std::array::from_fn(|j| std::array::from_fn(|i| mix(&|fold| fold.fingers[j][i]).map(|v| turn * v))),
        }
    }

    /// Where a bone points, and out of its upper side. `apart` is how far apart the fingers are, compared with the fold.
    fn way(&self, bone: usize, apart: f32) -> [Vec3; 2] {
        if bone < 4 {
            return self.arm[bone];
        }
        let (finger, part) = ((bone - 4) / 3, (bone - 4) % 3);
        let [inner, leading] = self.fingers[part];
        [0, 1].map(|k| inner[k].lerp(leading[k], 0.5 + (finger as f32 / 3.0 - 0.5) * apart))
    }
}

/// All that decides how a closed wing lies.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Folded {
    bearing: Bearing,
    /// How high the shoulder is above the ground, and the way at rest along the bones of the arm and of each finger. Traits
    /// move the joints, so a bone needn't point to the next one.
    high: f32,
    arm: [Vec3; 2],
    web: Vec3,
    fingers: [[Vec3; 3]; 4],
}

impl Folded {
    /// The way along a bone at rest, by its place in [`LAID`]. That is not where the one in the model points if traits moved the
    /// next joint.
    fn along(&self, which: usize) -> Option<Vec3> {
        match which {
            0 | 1 => Some(self.arm[which]),
            2 => Some(self.web),
            3 => None,
            _ => Some(self.fingers[(which - 4) / 3][(which - 4) % 3]),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    /// How the bones lie when the wing is closed, compared with one that closes like a plain fan. It stays as long as the
    /// bearing of the dragon does.
    closed: Option<(Folded, [Quat; LAID])>,
    bend: Spring,
    /// The last angle of the flap, and how fast it changed.
    flap: Option<[f32; 2]>,
}

struct Part {
    bone: usize,
    /// Its place in [`LAID`], and its way and upper side at rest.
    which: usize,
    rest: [Vec3; 2],
    /// From the chest to how it lies in a wing that closes like a plain fan.
    plain: Quat,
    /// Turning around this one lifts its end out of the wing.
    lift: Vec3,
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
        let part = |name: &str, which: usize, plain: Quat| {
            let bone = named(name)?;
            let rest = [bones[bone].turn * Vec3::Y, bones[bone].turn * Vec3::Z];
            let up = Vec3::from(mirror(ACROSS, side));
            Ok::<_, String>(Part { bone, which, rest, plain: plain.inverse() * chest, lift: rest[0].cross(up).normalize() })
        };
        let plain = [fan.arm, fan.forearm, fan.webs[0], fan.webs[1]];
        let arm = |i: usize| part(ARM_BONES[i], i, plain[i]);
        let finger = |i: usize| {
            let part = |j: usize| part(&format!("wing_f{}_0{}", i + 1, j + 1), 4 + 3 * i + j, fan.fingers[i]);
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

    /// `bones` is where the bones of this dragon start at rest.
    fn folded(&self, body: &Body, bones: &[Vec3A]) -> Folded {
        let along = |from: usize, to: usize| Vec3::from(bones[to] - bones[from]);
        let fingers = std::array::from_fn(|i| {
            let [first, second, third] = &self.fingers[i];
            let middle = along(second.bone, third.bone);
            let usual = || between(second.rest, third.rest) * middle * LAST;
            let tip = Some(body.tips[i]).filter(|tip| *tip != Vec3::ZERO).map_or_else(usual, |tip| mirror(tip.into(), self.side).into());
            [along(first.bone, second.bone), middle, tip]
        });
        let arm = [along(self.upper.bone, self.forearm.bone), along(self.forearm.bone, self.hand)];
        let web = along(self.webs[0].bone, self.webs[1].bone);
        Folded { bearing: *body.bearing, high: bones[self.upper.bone].y - body.ground, arm, web, fingers }
    }

    /// See [`Motion::closed`].
    fn closed(&self, folded: &Folded) -> [Quat; LAID] {
        let mut fold = Fold::of(&folded.bearing);
        let [less, more] = OPEN;
        let mut apart = 1.0 + folded.bearing.open * if folded.bearing.open < 0.0 { less } else { more };
        // Long fingers that would reach the ground turn up behind and come closer to each other.
        let way = |fold: &Fold, apart: f32, part: &Part| fold.way(part.which, apart).map(|v| Vec3::from(mirror(v.into(), self.side)));
        // Each bone turns from where it points in this dragon, so fingers of all shapes lie side by side.
        let turned = |fold: &Fold, apart: f32, part: &Part| {
            let along = folded.along(part.which).and_then(Vec3::try_normalize).unwrap_or(part.rest[0]);
            between([along, part.rest[1]], way(fold, apart, part))
        };
        for _ in 0..24 {
            let down = |part: &Part, along: Vec3| (turned(&fold, apart, part) * along).y;
            let wrist = folded.high + down(&self.upper, folded.arm[0]) + down(&self.forearm, folded.arm[1]);
            // The lowest joint of a finger, which may be one in its middle.
            let lowest = |(finger, along): (&[Part; 3], &[Vec3; 3])| {
                let joints = finger.iter().zip(along).scan(wrist, |high, (part, along)| {
                    *high += down(part, *along);
                    Some(*high)
                });
                joints.fold(f32::MAX, f32::min)
            };
            if self.fingers.iter().zip(&folded.fingers).map(lowest).fold(f32::MAX, f32::min) > CLEAR {
                break;
            }
            apart = (0.94 * apart).max(apart.min(CLOSEST));
            let up = Quat::from_rotation_x(-0.04);
            fold.fingers.as_flattened_mut().as_flattened_mut().iter_mut().for_each(|way| *way = up * *way);
        }
        let mut all = [Quat::IDENTITY; LAID];
        for part in [&self.upper, &self.forearm].into_iter().chain(&self.webs).chain(self.fingers.iter().flatten()) {
            all[part.which] = (part.plain * turned(&fold, apart, part)).normalize();
        }
        all
    }

    /// `own` is where the bones of this dragon start at rest, and `rest` where those of the model do.
    pub fn place(&self, rest: &[Vec3A], own: &[Vec3A], body: &Body, motion: &mut Motion, placed: &mut [Placed]) {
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
        let folded = self.folded(body, own);
        let closed = match motion.closed {
            Some((last, closed)) if last == folded => closed,
            _ => motion.closed.insert((folded, self.closed(&folded))).1,
        };
        let laid = |part: &Part, turn: Quat| turn * Quat::IDENTITY.slerp(closed[part.which], shut);
        // Heads of the young sit between their closed wings, so these point a little outwards.
        let [wider, along] = WIDER.map(|angle| {
            let angle = shut * anatomy.young() * [-angle, angle][side];
            chest * Quat::from_rotation_y(angle) * chest.inverse()
        });
        // A bone that hangs on another one.
        let hangs = |parent: Placed, start: usize, bone: usize| parent.at + parent.turn * ((rest[bone] - rest[start]) * anatomy.size);

        let upper = Placed { turn: laid(&self.upper, fan.arm), at: body.carried(CHEST, rest[self.upper.bone]) };
        placed[self.upper.bone] = upper;
        // The skin of the shoulder turns half as far as the arm, around the same joint.
        let turn = chest.slerp(upper.turn, 0.5);
        placed[self.shoulder] = Placed { turn, at: upper.at + turn * ((rest[self.shoulder] - rest[self.upper.bone]) * anatomy.size) };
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
