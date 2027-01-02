//! What a dragon is made of: where its joints are, how its weight is spread, and how strong it is.
//!
//! All positions are those of the model in its rest pose, in metres. x is to its right, y up and z to
//! its back, and the feet stand at 0. Dragons of every size have the same shape, so one length scales
//! it all.

use dragon_core::glam::{Mat3A, Quat, Vec3, Vec3A};

/// Metres per second squared.
pub const GRAVITY: f32 = 9.81;
/// Kilograms per cubic metre. Ours is 1.5 times as thick as on Earth.
pub const AIR: f32 = 1.84;
/// How many times as long as the model an adult is, and as strong for its weight: twice as long means
/// eight times as heavy, but only four times the muscle. With that strength all sizes fly alike, only
/// slower, so the reflexes don't have to learn it again. A new dragon weighs what `NewDragon` in the ontology says.
pub const SCALE: f32 = 1.7;
/// The weight of a dragon that has the size of the model.
pub const MODEL: f32 = 1000.0;
/// Kilograms of an adult.
pub const ADULT: f32 = MODEL * SCALE * SCALE * SCALE;
/// Kilograms of a dragon that just hatched.
pub const HATCHLING: f32 = 625.0;

/// Bodies of the skeleton. Each hangs on its parent by one hinge, and has the number of that hinge.
/// Joints that turn several ways are several hinges in the same place.
pub const BODIES: usize = 27;
pub const PELVIS: usize = 0;
/// Pitch, yaw and roll of the chest against the hips.
pub const SPINE: usize = 1;
pub const CHEST: usize = 3;
/// Pitch and yaw of the lower and of the upper half of the neck.
pub const NECK: usize = 4;
/// Pitch, yaw and roll.
pub const HEAD: usize = 8;
pub const SKULL: usize = 10;
/// Pitch and yaw of four parts.
pub const TAIL: usize = 11;
/// Flap, sweep and twist of the arm, and bend of the hand. The right wing comes first.
pub const WING: [usize; 2] = [19, 23];
pub const ARM: usize = 2;
pub const HAND: usize = 3;

pub const LEGS: usize = 4;
/// Pieces of one wing that the air pushes on.
pub const PANELS: usize = 8;

const fn v(x: f32, y: f32, z: f32) -> Vec3A {
    Vec3A::new(x, y, z)
}

/// Turns the numbers of the right side into those of the left.
pub fn mirror(p: Vec3A, side: usize) -> Vec3A {
    if side == 0 { p } else { v(-p.x, p.y, p.z) }
}

/// The same for the axis of a turn.
pub fn mirror_axis(a: Vec3A, side: usize) -> Vec3A {
    if side == 0 { a } else { v(a.x, -a.y, -a.z) }
}

/// The root of the tail, which is the position of a dragon.
pub const ROOT: Vec3A = v(0.0, 2.019, 1.403);

/// Between the front teeth, where breath leaves the skull.
pub const MOUTH: Vec3A = v(0.0, 3.13, -4.15);

/// Parent and axis of each hinge, and where it is.
const HINGES: [(usize, Vec3A, Vec3A); BODIES] = {
    const PITCH: Vec3A = v(1.0, 0.0, 0.0);
    const YAW: Vec3A = v(0.0, -1.0, 0.0);
    const ROLL: Vec3A = v(0.0, 0.0, -1.0);
    const UP: Vec3A = v(-1.0, 0.0, 0.0);
    const RIGHT: Vec3A = v(0.0, 1.0, 0.0);
    const MIDDLE: Vec3A = v(0.0, 2.045, 0.151);
    const N1: Vec3A = v(0.0, 2.125, -1.129);
    const N2: Vec3A = v(0.0, 2.916, -2.200);
    const H: Vec3A = v(0.0, 3.550, -3.220);
    const T1: Vec3A = ROOT;
    const T2: Vec3A = v(0.0, 1.606, 2.749);
    const T3: Vec3A = v(0.0, 1.205, 3.935);
    const T4: Vec3A = v(0.0, 0.940, 5.290);
    const S: Vec3A = v(0.290, 2.290, -0.500);
    const L: Vec3A = v(-0.290, 2.290, -0.500);
    const WR: Vec3A = v(3.050, 3.500, -0.720);
    const WL: Vec3A = v(-3.050, 3.500, -0.720);
    [
        (0, PITCH, ROOT),
        (PELVIS, PITCH, MIDDLE),
        (1, YAW, MIDDLE),
        (2, ROLL, MIDDLE),
        (CHEST, PITCH, N1),
        (4, YAW, N1),
        (5, PITCH, N2),
        (6, YAW, N2),
        (7, PITCH, H),
        (8, YAW, H),
        (9, ROLL, H),
        (PELVIS, UP, T1),
        (11, RIGHT, T1),
        (12, UP, T2),
        (13, RIGHT, T2),
        (14, UP, T3),
        (15, RIGHT, T3),
        (16, UP, T4),
        (17, RIGHT, T4),
        (CHEST, v(0.0, 0.0, 1.0), S),
        (19, v(0.0, -1.0, 0.0), S),
        (20, v(0.913, 0.400, -0.073), S),
        (21, v(0.075, -0.075, 0.994), WR),
        (CHEST, v(0.0, 0.0, -1.0), L),
        (23, v(0.0, 1.0, 0.0), L),
        (24, v(0.913, -0.400, 0.073), L),
        (25, v(0.075, 0.075, -0.994), WL),
    ]
};

/// A part of the body with weight: share of the mass, the ends of its middle line, and its radius.
struct Limb {
    body: usize,
    share: f32,
    from: Vec3A,
    to: Vec3A,
    radius: f32,
}

const fn limb(body: usize, share: f32, from: Vec3A, to: Vec3A, radius: f32) -> Limb {
    Limb { body, share, from, to, radius }
}

/// The chest is heavy because the muscles of the wings sit there. The wings are extra.
const LIMBS: [Limb; 12] = [
    limb(PELVIS, 0.160, v(0.0, 2.02, 1.40), v(0.0, 2.05, 0.15), 0.42),
    limb(PELVIS, 0.090, v(0.0, 1.65, 1.15), v(0.0, 0.75, 1.15), 0.50),
    limb(CHEST, 0.345, v(0.0, 2.00, 0.15), v(0.0, 1.98, -1.05), 0.52),
    limb(CHEST, 0.055, v(0.0, 1.70, -0.95), v(0.0, 0.80, -0.85), 0.50),
    limb(5, 0.075, v(0.0, 2.12, -1.13), v(0.0, 2.92, -2.20), 0.33),
    limb(7, 0.025, v(0.0, 2.92, -2.20), v(0.0, 3.55, -3.22), 0.21),
    limb(SKULL, 0.035, v(0.0, 3.50, -3.15), v(0.0, 3.25, -4.35), 0.22),
    limb(12, 0.060, v(0.0, 2.02, 1.40), v(0.0, 1.61, 2.75), 0.31),
    limb(14, 0.022, v(0.0, 1.61, 2.75), v(0.0, 1.20, 3.94), 0.19),
    limb(16, 0.011, v(0.0, 1.20, 3.94), v(0.0, 0.94, 5.29), 0.13),
    limb(18, 0.003, v(0.0, 0.94, 5.29), v(0.0, 0.92, 6.30), 0.07),
    limb(18, 0.001, v(0.0, 0.92, 6.30), v(0.0, 1.05, 7.35), 0.04),
];
/// Share of the mass in the arm and in the hand of one wing.
const WING_SHARE: [f32; 2] = [0.045, 0.014];

/// Points of the right wing in the rest pose.
pub(crate) const SHOULDER: Vec3A = v(0.290, 2.290, -0.500);
pub(crate) const ELBOW: Vec3A = v(1.450, 2.920, 0.420);
pub(crate) const WRIST: Vec3A = v(3.050, 3.500, -0.720);
/// Across the wing, out of its upper side.
pub const ACROSS: Vec3A = v(-0.408, 0.906, -0.111);
/// The two joints and the tip of each finger, from the innermost to the leading one.
pub(crate) const FINGERS: [[Vec3A; 3]; 4] = [
    [v(3.210, 3.620, 0.852), v(3.300, 3.437, 2.183), v(3.210, 2.920, 3.550)],
    [v(3.904, 3.871, 0.720), v(4.601, 3.752, 2.003), v(5.010, 3.170, 3.420)],
    [v(4.404, 4.109, 0.315), v(5.628, 4.057, 1.259), v(6.480, 3.490, 2.580)],
    [v(4.761, 4.311, -0.508), v(6.217, 4.348, 0.201), v(7.380, 3.870, 1.420)],
];
/// Where the skin ends behind the elbow, and where it grows on the hips.
const WEB: Vec3A = v(1.550, 2.520, 2.050);
const FLANK: Vec3A = v(0.250, 2.050, 1.650);
/// How much of the droop of the resting wing is left when air fills it.
const DROOP: f32 = 0.35;

/// How far the elbow turns until the wing is closed, in radians.
pub const ELBOW_FOLD: f32 = 1.19;
/// The angle between the forearm and a closed finger.
pub const FINGER_FOLD: [f32; 4] = [2.82, 2.88, 2.94, 3.00];

/// Where a leg starts, and where its foot stands at rest. Front right, front left, back right, back left.
const HIPS: [Vec3A; 2] = [v(0.440, 1.780, -1.140), v(0.280, 1.860, 1.280)];
const FEET: [Vec3A; 2] = [v(0.560, 0.0, -1.230), v(0.570, 0.0, 1.180)];
/// The farthest that a leg can stretch.
const REACH: [f32; 2] = [2.02, 2.22];

#[derive(Clone, Copy, Debug)]
pub struct Hinge {
    pub parent: usize,
    pub axis: Vec3A,
    /// From the hinge of the parent.
    pub offset: Vec3A,
    /// In the rest pose, from the root of the tail.
    pub at: Vec3A,
}

/// Weight of a body around its hinge.
#[derive(Clone, Copy, Debug)]
pub struct Weight {
    pub mass: f32,
    pub center: Vec3A,
    /// Around the hinge, not the center.
    pub inertia: Mat3A,
}

impl Default for Weight {
    fn default() -> Self {
        Self { mass: 0.0, center: Vec3A::ZERO, inertia: Mat3A::ZERO }
    }
}

impl Weight {
    fn add_point(&mut self, mass: f32, at: Vec3A) {
        let sum = self.mass + mass;
        self.center = (self.center * self.mass + at * mass) / sum.max(1e-9);
        self.mass = sum;
        self.inertia += (Mat3A::from_diagonal(Vec3::splat(at.length_squared())) - outer(at, at)) * mass;
    }

    /// A round rod.
    fn add_rod(&mut self, mass: f32, a: Vec3A, b: Vec3A, radius: f32) {
        // Three points along it have the same weight in every way as the thin rod.
        self.add_point(mass / 6.0, a);
        self.add_point(mass * 4.0 / 6.0, (a + b) * 0.5);
        self.add_point(mass / 6.0, b);
        let along = (b - a).normalize_or_zero();
        let thick = mass * radius * radius;
        self.inertia += Mat3A::IDENTITY * (thick * 0.25) + outer(along, along) * (thick * 0.25);
    }
}

pub fn outer(a: Vec3A, b: Vec3A) -> Mat3A {
    Mat3A::from_cols(a * b.x, a * b.y, a * b.z)
}

/// A round part that the air pushes on.
#[derive(Clone, Copy, Debug)]
pub struct Tube {
    pub body: usize,
    /// From the hinge of the body.
    pub middle: Vec3A,
    pub along: Vec3A,
    pub length: f32,
    pub radius: f32,
}

/// A point that can hit the ground, and the weight behind it.
#[derive(Clone, Copy, Debug)]
pub struct Bump {
    pub body: usize,
    pub at: Vec3A,
    pub radius: f32,
    pub mass: f32,
}

/// A piece of a wing, seen from the hinge of its body.
#[derive(Clone, Copy, Debug, Default)]
pub struct Panel {
    /// The middle of its front edge.
    pub front: Vec3A,
    /// From the front to the back edge, and out of the upper side. Both are 1 long.
    pub chord: Vec3A,
    pub up: Vec3A,
    pub depth: f32,
    pub area: f32,
    /// 0 at the shoulder and 1 at the tip.
    pub out: f32,
}

/// A wing that is opened to some degree.
#[derive(Clone, Copy, Debug, Default)]
pub struct WingShape {
    pub panels: [Panel; PANELS],
    /// From the shoulder to the wrist.
    pub wrist: Vec3A,
    /// The outermost point, from the shoulder.
    pub tip: Vec3A,
    pub arm: Weight,
    pub hand: Weight,
}

/// How long a dragon of some weight is, compared with the model.
pub fn size_of(mass: f32) -> f32 {
    (mass / MODEL).cbrt()
}

/// See [`Anatomy::young`].
pub fn young_of(mass: f32) -> f32 {
    let grown = (mass / HATCHLING).ln() / (ADULT / HATCHLING).ln();
    1.0 - grown.clamp(0.0, 1.0).powf(0.55)
}

/// A dragon of one size.
#[derive(Clone, Debug)]
pub struct Anatomy {
    pub mass: f32,
    /// How long it is compared with the model.
    pub size: f32,
    /// How long it is compared with an adult. This is what age changes about its strength.
    pub growth: f32,
    /// Seconds in which it falls about half its size. All its movements take their time from this.
    pub pace: f32,
    pub hinges: [Hinge; BODIES],
    pub weights: [Weight; BODIES],
    /// How hard it is to turn each hinge with all that hangs on it.
    pub inertia: [f32; BODIES],
    pub tubes: Vec<Tube>,
    pub bumps: Vec<Bump>,
    /// From the root of the tail: where legs start, and where their feet rest. See [`Self::leg_body`].
    pub hips: [Vec3A; LEGS],
    pub feet: [Vec3A; LEGS],
    pub reach: [f32; LEGS],
    /// Height of the root of the tail when it stands.
    pub stand: f32,
    /// Wingbeats per second that suit its size.
    pub beat: f32,
    /// The most that the muscles of one wing can hold, in newton metres.
    pub hold: f32,
    /// Radians per second at which they have no force left.
    pub quickest: f32,
    pub span: f32,
    fingers: [[f32; 2]; 4],
}

impl Anatomy {
    pub fn new(mass: f32) -> Self {
        let mass = mass.clamp(0.001 * ADULT, 5.0 * ADULT);
        let size = size_of(mass);
        let pace = (size / GRAVITY).sqrt();
        let root = ROOT;
        let hinges = std::array::from_fn(|i| {
            let (parent, axis, at) = HINGES[i];
            Hinge { parent, axis: axis.normalize(), offset: (at - HINGES[parent].2) * size, at: (at - root) * size }
        });
        let mut weights = [Weight::default(); BODIES];
        let mut tubes = Vec::new();
        for limb in &LIMBS {
            let from = HINGES[limb.body].2;
            let (a, b) = ((limb.from - from) * size, (limb.to - from) * size);
            weights[limb.body].add_rod(limb.share * mass, a, b, limb.radius * size);
            // Legs push air with their feet out, which is counted on its own.
            if limb.radius < 0.50 || limb.share > 0.2 {
                tubes.push(Tube {
                    body: limb.body,
                    middle: (a + b) * 0.5,
                    along: (b - a).normalize(),
                    length: a.distance(b),
                    radius: limb.radius * size,
                });
            }
        }
        let bump = |body: usize, at: Vec3A, radius: f32, share: f32| Bump {
            body,
            at: (at - HINGES[body].2) * size,
            radius: radius * size,
            mass: share * mass,
        };
        let bumps = vec![
            bump(CHEST, v(0.0, 1.95, -0.75), 0.55, 0.35),
            bump(PELVIS, v(0.0, 1.95, 1.05), 0.42, 0.30),
            bump(SKULL, v(0.0, 3.30, -3.95), 0.26, 0.04),
            bump(7, v(0.0, 3.05, -2.55), 0.24, 0.05),
            bump(14, v(0.0, 1.30, 3.60), 0.20, 0.025),
            bump(18, v(0.0, 0.94, 5.60), 0.10, 0.004),
        ];
        let pair = |p: [Vec3A; 2]| [p[0], mirror(p[0], 1), p[1], mirror(p[1], 1)].map(|p| (p - root) * size);

        // In the plane of the wing: the angle of each finger from the forearm, and which way it closes.
        let forearm = (WRIST - ELBOW).normalize();
        let back = ACROSS.normalize().cross(forearm);
        let angle = |d: Vec3A| d.dot(back).atan2(d.dot(forearm));
        let fingers = std::array::from_fn(|i| [angle(FINGERS[i][0] - WRIST), FINGER_FOLD[i]]);

        let mut this = Self {
            mass,
            size,
            growth: size / SCALE,
            pace,
            hinges,
            weights,
            inertia: [0.0; BODIES],
            tubes,
            bumps,
            hips: pair(HIPS),
            feet: pair(FEET),
            reach: [REACH[0], REACH[0], REACH[1], REACH[1]].map(|r| r * size),
            stand: root.y * size,
            beat: 0.753 / size.sqrt(),
            hold: 46.0 * SCALE * mass,
            quickest: 9.2 * 0.753 / size.sqrt(),
            span: 14.76 * size,
            fingers,
        };
        for side in 0..2 {
            let shape = this.wing(side, 1.0);
            this.weights[WING[side] + ARM] = shape.arm;
            this.weights[WING[side] + HAND] = shape.hand;
        }
        this.inertia = this.resting_inertia();
        this
    }

    /// How much its shape has of a hatchling: 1 for a hatchling, and 0 for an adult. Juveniles and
    /// subadults of docs/2 get the shapes that were made for them.
    pub fn young(&self) -> f32 {
        young_of(self.mass)
    }

    /// The most that its wing muscles can do, in watts, averaged over a beat.
    pub fn full_power(&self) -> f32 {
        35.0 * SCALE * self.mass * self.beat
    }

    /// The body that a leg hangs on.
    pub fn leg_body(leg: usize) -> usize {
        if leg < 2 { CHEST } else { PELVIS }
    }

    fn resting_inertia(&self) -> [f32; BODIES] {
        std::array::from_fn(|joint| {
            let hinge = &self.hinges[joint];
            (joint..BODIES)
                .filter(|&body| {
                    let mut up = body;
                    while up > joint {
                        up = self.hinges[up].parent;
                    }
                    up == joint
                })
                .map(|body| {
                    let weight = &self.weights[body];
                    let away = self.hinges[body].at - hinge.at;
                    // Move the turning weight from the hinge of the body to this one.
                    let here = hinge.axis.dot(weight.inertia * hinge.axis);
                    let center = weight.center;
                    let at = |p: Vec3A| hinge.axis.cross(p).length_squared();
                    here + weight.mass * (at(center + away) - at(center))
                })
                .sum()
        })
    }

    /// Where the hands of both wings begin, seen from their arms.
    pub fn wrists(&self, open: [f32; 2]) -> [Vec3A; 2] {
        [0, 1].map(|side| self.wing(side, open[side]).wrist)
    }

    /// The shape of a wing. `open` is 1 when it is spread and 0 when it is closed.
    pub fn wing(&self, side: usize, open: f32) -> WingShape {
        let points = wing_points(&self.fingers, open);
        let size = self.size;
        let place = |p: Vec3A| mirror(p - SHOULDER, side) * size;
        let wrist = place(points.wrist);
        let mut panels = [Panel::default(); PANELS];
        let mut out = 0.0;
        for i in 0..PANELS {
            let [a, b] = [points.front[i], points.front[i + 1]].map(place);
            let [d, c] = [points.back[i], points.back[i + 1]].map(place);
            let from = if i < 3 { Vec3A::ZERO } else { wrist };
            let front = (a + b) * 0.5;
            let behind = (c + d) * 0.5 - front;
            let depth = behind.length().max(1e-4);
            let double = (c - a).cross(d - b);
            // It points up on both sides.
            let double = if side == 0 { -double } else { double };
            let area = double.length() * 0.5;
            let chord = behind / depth;
            let up = double / (area * 2.0).max(1e-9);
            let up = (up - chord * up.dot(chord)).normalize_or(Vec3A::Y);
            let wide = area / depth;
            panels[i] = Panel { front: front - from, chord, up, depth, area, out: out + wide * 0.5 };
            out += wide;
        }
        for panel in &mut panels {
            panel.out /= out.max(1e-6);
        }
        let mut arm = Weight::default();
        let mass = WING_SHARE[0] * self.mass;
        arm.add_rod(mass * 0.62, Vec3A::ZERO, place(points.elbow), 0.15 * size);
        arm.add_rod(mass * 0.38, place(points.elbow), wrist, 0.08 * size);
        let mut hand = Weight::default();
        let mass = WING_SHARE[1] * self.mass;
        for (finger, share) in points.fingers.iter().zip([0.16, 0.20, 0.27, 0.37]) {
            // Fingers get thinner towards the tip.
            hand.add_point(mass * share * 0.6, (place(finger[0]) - wrist) * 0.6);
            hand.add_point(mass * share * 0.4, place(finger[1]) - wrist);
        }
        WingShape { panels, wrist, tip: place(points.fingers[3][2]), arm, hand }
    }

    /// Radians that a finger is turned from its resting angle.
    pub fn finger_turn(&self, finger: usize, open: f32) -> f32 {
        (self.fingers[finger][1] - self.fingers[finger][0]) * (1.0 - open)
    }

    /// The same for the picture, where fingers close backwards, as those of bats do. For the forces they
    /// close forwards, and the reflexes have learned to fly with that. Both end in the same place.
    pub fn finger_fold(&self, finger: usize, open: f32) -> f32 {
        self.finger_turn(finger, open) - std::f32::consts::TAU * (1.0 - open)
    }
}

struct WingPoints {
    elbow: Vec3A,
    wrist: Vec3A,
    fingers: [[Vec3A; 3]; 4],
    front: [Vec3A; PANELS + 1],
    back: [Vec3A; PANELS + 1],
}

/// The right wing of an adult. It closes in its own plane, like a fan.
fn wing_points(angles: &[[f32; 2]; 4], open: f32) -> WingPoints {
    let across = ACROSS.normalize();
    let flat = |p: Vec3A| p - across * ((p - SHOULDER).dot(across) * (1.0 - DROOP));
    let closed = 1.0 - open;
    // Turning against the normal moves the forearm to the front.
    let turn = |angle: f32| Quat::from_axis_angle(across.into(), angle);
    let elbow = flat(ELBOW);
    let fore = turn(ELBOW_FOLD * closed);
    let wrist = elbow + fore * (flat(WRIST) - elbow);
    let fingers = std::array::from_fn(|i| {
        let [rest, shut] = angles[i];
        let turn = fore * turn((shut - rest) * closed);
        FINGERS[i].map(|p| wrist + turn * (flat(p) - flat(WRIST)))
    });
    let shoulder = flat(SHOULDER);
    // The skin behind the elbow lies down on the flank.
    let web = flat(WEB).lerp(flat(FLANK) + v(0.25, 0.0, -0.1), closed * 0.8);
    let middle = |a: Vec3A, b: Vec3A| (a + b) * 0.5;
    let tip = |i: usize| fingers[i][2];
    // Between two fingers, the edge of the skin is drawn in.
    let hang = |front: Vec3A, back: Vec3A| front.lerp(back, 0.86);
    let [arm, first, second] = [middle(elbow, wrist), middle(wrist, fingers[3][0]), middle(fingers[3][0], fingers[3][1])];
    WingPoints {
        elbow,
        wrist,
        fingers,
        front: [shoulder, elbow, arm, wrist, first, fingers[3][0], second, fingers[3][1], tip(3)],
        back: [
            flat(FLANK),
            web,
            hang(arm, middle(web, tip(0))),
            tip(0),
            hang(first, middle(tip(0), tip(1))),
            tip(1),
            hang(second, middle(tip(1), tip(2))),
            tip(2),
            tip(3),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_weight_adds_up_and_sits_under_the_wings() {
        for mass in [0.005, 0.05, 1.0].map(|share| share * ADULT) {
            let dragon = Anatomy::new(mass);
            let sum: f32 = dragon.weights.iter().map(|weight| weight.mass).sum();
            assert!((sum / mass - 1.0).abs() < 0.01, "{sum}");
            let center: Vec3A =
                (0..BODIES).map(|i| (dragon.hinges[i].at + dragon.weights[i].center) * dragon.weights[i].mass).sum::<Vec3A>() / sum;
            let center = (center + HINGES[0].2 * dragon.size) / dragon.size;
            assert!(center.x.abs() < 1e-3 && (-0.3..0.2).contains(&center.z), "{center}");
        }
    }

    #[test]
    fn stages_have_the_shapes_that_were_made_for_them() {
        let young = [HATCHLING, 980.0, 2460.0, ADULT].map(|mass| Anatomy::new(mass).young());
        for (young, made) in young.into_iter().zip([1.0, 0.565, 0.227, 0.0]) {
            assert!((young - made).abs() < 0.03, "{young} {made}");
        }
        assert!(Anatomy::new(0.5 * HATCHLING).young() == 1.0 && Anatomy::new(2.0 * ADULT).young() == 0.0);
    }

    #[test]
    fn a_wing_spreads_and_closes() {
        let dragon = Anatomy::new(MODEL);
        let area = |open: f32| dragon.wing(0, open).panels.iter().map(|panel| panel.area).sum::<f32>();
        let open = dragon.wing(0, 1.0);
        println!("one wing: {:.1} m² open, {:.1} m² half, {:.1} m² closed", area(1.0), area(0.5), area(0.0));
        assert!((15.0..21.0).contains(&area(1.0)), "{}", area(1.0));
        assert!(area(0.0) < area(1.0) * 0.35, "{}", area(0.0));
        for panel in &open.panels {
            assert!(panel.up.y > 0.8 && panel.chord.z > 0.8, "{panel:?}");
        }
        let left = dragon.wing(1, 1.0);
        for (a, b) in open.panels.iter().zip(&left.panels) {
            assert!(mirror(a.front, 1).distance(b.front) < 1e-4 && mirror(a.up, 1).distance(b.up) < 1e-3);
        }
        // Closed, the forearm points ahead and the fingers back.
        let closed = dragon.wing(0, 0.0);
        println!("closed: wrist {}, tip {}", closed.wrist, closed.tip);
        assert!(closed.tip.x < 3.0 && closed.tip.x < open.tip.x * 0.4);
    }
}
