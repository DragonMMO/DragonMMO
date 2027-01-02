//! Two dragons that hold each other, in the air and on the ground.
//!
//! Whoever comes from behind hangs on the back of the other one, which flies or walks on and has to carry it. Face to
//! face both have their claws in each other. In the air they whirl around each other and fall, and on the ground they
//! rear up and wrestle.
//!
//! Who holds whom, and for how long, is the business of the simulation. This says where each of them has to be, and
//! brings a body there. That never jumps: whatever way and speed it still had is carried over, and fades.
//!
//! Lengths are in sizes, times in the pace of the dragon and speeds in its unit, so all sizes move alike.

use defs::Grappling;
use dragon_core::glam::{DVec3, Mat3A, Quat, Vec3, Vec3A};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{Anatomy, BODIES, CHEST, GRAVITY, HEAD, LEGS, NECK, PELVIS, ROOT, SPINE, TAIL, WING, mirror};
use crate::crash::Touch;
use crate::dragon::{Around, CALM, Dragon, Goal, Mode, WILLS, will};
use crate::legs::level;
use crate::pilot::unit;
use crate::poses::{Key, Poses};
use crate::soar::{Settle, Spring, Wings, trail};
use crate::strike::closest;
use crate::tree::Places;

const TAU: f32 = std::f32::consts::TAU;

/// The middle of the chest in the model at rest, and how far ahead of the root of the tail that is, in sizes.
const BREAST: Vec3A = Vec3A::new(0.0, 2.0, -0.45); // fixed: follows from the shape of the model
const AHEAD: f32 = 1.853; // fixed: follows from the shape of the model
/// How thick two bodies are where one lies on the other, for both of their sizes.
const THICK: f32 = 0.56; // fixed: follows from the shape of the model
/// How far behind the chest of the other one that of a rider is, and how far its nose is up, in radians.
const BEHIND: f32 = 0.30; // fixed: follows from the shape of the model
const RIDES: f32 = 0.13; // fixed: follows from the shape of the model
/// How high its hips are when it stands behind somebody or rears up, and the steepest that it can do that.
const HIPS: f32 = 1.62; // fixed: follows from the shape of the model
const STEEPEST: f32 = 0.80; // fixed: how far a body like this one leans without falling over
/// How far each chest is from the middle between them, and how far their noses are up: in the air and on the ground.
const BREADTH: [f32; 2] = [0.92, 1.02]; // fixed: follows from the shape of the model
const REARS: [f32; 2] = [1.02, 0.93]; // fixed: follows from the shape of the model
/// Where paws hold the other one, in the model at rest: shoulders, flanks and thighs.
const SHOULDER: Vec3A = Vec3A::new(0.46, 2.30, -0.98); // fixed: follows from the shape of the model
const FLANK: Vec3A = Vec3A::new(0.46, 2.12, 0.62); // fixed: follows from the shape of the model
/// Where a rake begins on the back of the other one, and where claws tear loose there.
const RIPS: [Vec3A; 2] = [Vec3A::new(0.36, 2.42, -1.02), Vec3A::new(0.52, 2.30, 0.42)]; // fixed: follows from the shape of the model
/// How far whoever rakes somebody lifts its chest from there before that, how far it leans back, in sizes, and how far
/// its nose goes up, in radians.
const LIFTS: [f32; 2] = [0.46, 0.34]; // fixed: only for the eye
const REARS_UP: f32 = 0.52; // fixed: only for the eye
/// Where hind claws meet between two in the air: beside the middle, and below it.
const TALONS: [f32; 2] = [0.44, 1.52]; // fixed: follows from the shape of the model
/// How wide its hind feet stand, how far they may be from where they should, and how long a step takes.
const STANCE: f32 = 0.74; // fixed: follows from the shape of the model
const STRAYS: f32 = 0.42; // fixed: follows from the shape of the model
const STEPS: f32 = 0.62; // fixed: follows from the shape of the model

/// From how far on skin pushes skin away, how fast for each size that one is closer, and the fastest that it does that.
const GIVES: f32 = 0.05; // fixed: no body is as round as the tubes that stand for it
const PRESSES: f32 = 16.0; // fixed: only so that nobody goes through anybody
const PRESSED: f32 = 3.2; // fixed: only so that nobody goes through anybody
/// The most that this changes its speed in one tick.
const SHOVES: f32 = 1.5; // fixed: only so that nobody goes through anybody

/// From where one holds the other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    /// It hangs on its back.
    Back,
    /// Face to face. Both hold each other.
    Front,
}

/// Where a dragon has to be.
#[derive(Clone, Copy, Debug)]
pub struct Berth {
    side: Side,
    /// Whether it stands on its hind feet, and doesn't fly.
    stands: bool,
    /// The root of its tail.
    at: DVec3,
    velocity: Vec3,
    turn: Quat,
    /// Where its eyes go.
    look: Vec3,
    /// Where the other one is in its wingbeat.
    beat: Option<f32>,
}

/// What a dragon remembers while it holds on to another one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Cling {
    side: Side,
    stands: bool,
    /// Where it had to be in the last tick.
    last: DVec3,
    /// How far it still is from where it should be.
    off: [Spring; 3],
    settle: Settle,
    wings: Wings,
    /// Seconds since it took hold.
    since: f32,
}

/// What two dragons do to each other.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Grapple {
    cling: Option<Box<Cling>>,
    /// How much it has to carry, compared with its own weight, and how much of that shows by now.
    bears: f32,
    pub(crate) burden: f32,
    /// Seconds that somebody has been on its back.
    since: f32,
}

impl Grapple {
    /// Whether it holds on to somebody, and doesn't move by itself.
    pub fn clings(&self) -> bool {
        self.cling.is_some()
    }

    /// From where it does that.
    pub(crate) fn side(&self) -> Option<Side> {
        self.cling.as_ref().map(|cling| cling.side)
    }

    /// Whether somebody holds it, or it does that.
    pub(crate) fn bound(&self) -> bool {
        self.clings() || self.bears > 0.0
    }
}

/// The middle of its chest, in the world.
fn breast(dragon: &Dragon, anatomy: &Anatomy, places: &Places) -> DVec3 {
    dragon.position + places.point(CHEST, on(anatomy, CHEST, BREAST)).as_dvec3()
}

/// A place of the model at rest, as a body sees it.
fn on(anatomy: &Anatomy, body: usize, model: Vec3A) -> Vec3A {
    (model - ROOT) * anatomy.size - anatomy.hinges[body].at
}

/// The line through a trunk from the hips to the front as it bends right now, from the position of the dragon.
pub fn line(anatomy: &Anatomy, places: &Places) -> [Vec3A; 4] {
    let end = |i: usize, way: f32| {
        let tube = &anatomy.tubes[i];
        places.point(tube.body, tube.middle + tube.along * (0.5 * way * tube.length))
    };
    std::array::from_fn(|i| if i == 0 { end(0, -1.0) } else { end(i - 1, 1.0) })
}

/// Where the trunk of one dragon is the deepest inside that of another one: how deep in metres, and the shortest way
/// out for the first one. `off` is the way from the first one to the other one.
fn into([own, other]: [One; 2], off: Vec3A) -> Option<(f32, Vec3)> {
    let lines = [own, other].map(|(dragon, anatomy)| line(anatomy, &dragon.places(anatomy)));
    let pairs = (0..9).map(|i| (i / 3, i % 3));
    let ways = pairs.map(|(i, j)| {
        let (on, there) = closest([lines[0][i], lines[0][i + 1]], [lines[1][j] + off, lines[1][j + 1] + off]);
        let way = on - there;
        (own.1.tubes[i].radius + other.1.tubes[j].radius + GIVES * (own.1.size + other.1.size) - way.length(), way)
    });
    let (deep, way) = ways.max_by(|a, b| a.0.total_cmp(&b.0))?;
    (deep > 0.0).then(|| (deep, way.normalize_or(-off.normalize_or(Vec3A::NEG_Y)).into()))
}

/// How the trunk as a whole is turned.
// fixed: the chest counts a little more than the hips
fn trunk(places: &Places) -> Quat {
    let of = |body: usize| Quat::from_mat3a(&places.turn[body]);
    of(PELVIS).slerp(of(CHEST), 0.6)
}

/// Something that is never quite the same twice, from -1 to 1.
// fixed: two waves that never meet again
fn sways(time: f32, quick: f32, shift: f32) -> f32 {
    0.6 * (quick * time + shift).sin() + 0.4 * (1.73 * quick * time + 2.1 * shift + 0.7).sin()
}

/// The share of the way to something that is done in a tick.
fn ease(quick: f32, dt: f32, pace: f32) -> f32 {
    1.0 - (-quick * dt / pace).exp()
}

/// What is between two dragons that hold each other face to face. The first one is the one who took hold.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Knot {
    /// The middle of their weights in the air, and below that on the ground.
    at: DVec3,
    /// How far from there to the first one their chests meet, in metres. The heavier one is closer to the middle, and
    /// swings the lighter one around itself.
    hub: f32,
    velocity: Vec3,
    pub stands: bool,
    /// The way from there to the first one, as radians to the left of south, and how fast that turns.
    yaw: f32,
    whirls: f32,
    /// Radians that they tip over, and to which side.
    tips: Spring,
    round: f32,
    /// How far the first one pushes the other one back, from -1 to 1.
    pushes: Spring,
    since: f32,
}

/// A dragon that is one of two.
pub type One<'a> = (&'a Dragon, &'a Anatomy);

/// How much each of two counts, by its weight.
fn shares(pair: [One; 2]) -> [f32; 2] {
    let [a, b] = pair.map(|(_, anatomy)| anatomy.mass);
    [a / (a + b), b / (a + b)]
}

/// Where the chests of two meet, from the middle of their weights to the first one.
fn hub(pair: [One; 2], stands: bool) -> f32 {
    let [a, b] = pair.map(|(_, anatomy)| BREADTH[usize::from(stands)] * anatomy.size);
    (a + b) * shares(pair)[1] - a
}

impl Knot {
    /// Both have just taken hold of each other.
    // fixed: even those who fly straight at each other whirl a little
    pub fn new(rules: &Grappling, pair: [One; 2], around: &impl Around, stands: bool) -> Self {
        let share = shares(pair);
        let [a, b] = pair.map(|(dragon, anatomy)| breast(dragon, anatomy, &dragon.places(anatomy)));
        let velocity = pair[0].0.velocity * share[0] + pair[1].0.velocity * share[1];
        let to = (a - b).as_vec3();
        let way = to.with_y(0.0).normalize_or(-pair[0].0.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
        // Whatever carried them past each other whirls them around.
        let passes = to.cross(pair[0].0.velocity - pair[1].0.velocity).y / to.length_squared().max(pair[0].1.size.powi(2));
        let pace = 0.5 * (pair[0].1.pace + pair[1].1.pace);
        let side = if passes < 0.0 { -1.0 } else { 1.0 };
        let mut at = b + (a - b) * f64::from(share[0]);
        if stands {
            at.y = around.floor(at + DVec3::Y * f64::from(pair[0].1.size)).height;
        }
        Self {
            at,
            hub: hub(pair, stands),
            velocity,
            stands,
            yaw: way.x.atan2(way.z),
            whirls: side * passes.abs().max(0.2 / pace).min(rules.wrestle_whirls / pace),
            tips: Spring::default(),
            round: way.x.atan2(way.z),
            pushes: Spring::default(),
            since: 0.0,
        }
    }

    /// The level way from the middle to the first one.
    fn way(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos())
    }

    fn turn(&self) -> Quat {
        let axis = Vec3::new(self.round.cos(), 0.0, self.round.sin());
        Quat::from_axis_angle(axis, self.tips.at) * Quat::from_rotation_y(self.yaw)
    }

    /// Goes on for one tick. Both pull to where they want to go, and the heavier one counts for more.
    // fixed: how two bodies sway and circle, which only has to look right. How fast they get is in the ontology
    pub fn pass(&mut self, rules: &Grappling, pair: [One; 2], goals: [&Goal; 2], around: &impl Around) {
        let dt = TICK as f32;
        let share = shares(pair);
        let size = 0.5 * (pair[0].1.size + pair[1].1.size);
        let pace = (size / GRAVITY).sqrt();
        let unit = (GRAVITY * size).sqrt();
        let wish = goals[0].go * share[0] + goals[1].go * share[1];
        self.since += dt;
        let time = self.since / pace;
        let side = if self.whirls < 0.0 { -1.0 } else { 1.0 };
        let level = self.velocity.with_y(0.0);
        if self.stands {
            let level =
                level + ((wish.with_y(0.0) * 0.5).clamp_length_max(rules.wrestle_drifts_ground * unit) - level) * ease(1.6, dt, pace);
            self.velocity = level;
            // They circle, and whoever steps aside takes the other one around.
            let way = self.way();
            let around_it = way.cross(goals[0].go * share[0] - goals[1].go * share[1]).y / unit;
            let whirls = side * (0.16 + 0.10 * sways(time, 0.5, 1.0)) + 0.5 * around_it.clamp(-1.0, 1.0);
            self.whirls += (whirls / pace - self.whirls) * ease(1.2, dt, pace);
            // Whoever walks against the other one pushes it back. Without that it goes to and fro.
            let presses = (goals[1].go * share[1] + goals[0].go * share[0]).dot(-way) / unit;
            let pushes = (0.7 * presses).clamp(-0.8, 0.8) + 0.6 * sways(time, 0.9, 0.3);
            self.pushes.follow(pushes, 2.2 / pace, 0.8, dt);
            self.tips.follow(0.0, 2.0 / pace, 1.0, dt);
        } else {
            let level = level + ((wish.with_y(0.0) * 0.6).clamp_length_max(rules.wrestle_drifts_air * unit) - level) * ease(0.45, dt, pace);
            let up = (wish.y / (2.0 * unit)).clamp(-1.0, 1.0);
            let falls = (rules.wrestle_fall_speed - rules.wrestle_saves * up) * unit;
            let faster = (2.0 * (-falls - self.velocity.y) / pace).clamp(-rules.wrestle_falls * GRAVITY, 1.5 * GRAVITY);
            self.velocity = level + Vec3::Y * (self.velocity.y + faster * dt);
            // Like two on the ice who pull each other close.
            self.whirls += (side * rules.wrestle_whirls / pace - self.whirls) * ease(rules.wrestle_quickens, dt, pace);
            self.tips.follow(rules.wrestle_tips + 0.18 * sways(time, 0.6, 0.0), 0.9 / pace, 0.9, dt);
            self.round += side * 0.42 / pace * dt;
            self.pushes.follow(0.7 * sways(time, 1.1, 0.4), 2.2 / pace, 0.8, dt);
        }
        self.yaw = (self.yaw + self.whirls * dt).rem_euclid(TAU);
        // Rocks and trunks are in their way too.
        let high = self.at + DVec3::Y * f64::from(if self.stands { 2.0 * size } else { 0.0 });
        if let Some((far, out)) = around.wall(high) {
            let into = -self.velocity.dot(out);
            let room = far - 2.2 * size;
            if room < 0.0 && self.stands {
                self.velocity += out * (into.max(0.0) + (-room).min(size) / pace);
            }
        }
        self.at += (self.velocity * dt).as_dvec3();
        if self.stands {
            let floor = around.floor(self.at + DVec3::Y * f64::from(size)).height;
            let climbs = (floor - self.at.y) * f64::from(ease(5.0, dt, pace));
            self.at.y += climbs;
            self.velocity.y = climbs as f32 / dt;
        }
    }

    /// Where one of the two has to be. The number says which one.
    // fixed: how two bodies sway, which is only for the eye
    pub fn berth(&self, which: usize, anatomy: &Anatomy, around: &impl Around) -> Berth {
        let (size, pace) = (anatomy.size, anatomy.pace);
        let side = [1.0, -1.0][which];
        let time = self.since / pace + 3.7 * which as f32;
        let turned = self.turn() * Quat::from_rotation_y([0.0, std::f32::consts::PI][which]);
        let on = usize::from(self.stands);
        // They throw each other to and fro.
        let pushes = self.pushes.at * side;
        let rears = REARS[on] + 0.09 * sways(time, 1.3, 0.9) - [0.10, 0.17][on] * pushes;
        let twists = Quat::from_rotation_y(0.16 * sways(time, 0.8, 2.0)) * Quat::from_rotation_z(0.15 * sways(time, 1.05, 1.0));
        let turn = (turned * twists * Quat::from_rotation_x(rears)).normalize();
        let ahead = turn * Vec3::NEG_Z;
        let out = turned * Vec3::Z;
        let aside = turned * Vec3::X * (0.10 * sways(time, 0.9, 3.0) * size);
        let breast = out * (side * self.hub + (BREADTH[on] - 0.10 * pushes) * size) + aside;
        let mut root = breast - ahead * (AHEAD * size);
        if self.stands {
            let floor = around.floor(self.at + root.with_y(size).as_dvec3());
            root.y = (floor.height - self.at.y) as f32 + (HIPS + 0.05 * sways(time, 1.6, 0.0)) * size;
        }
        let velocity = self.velocity + (Vec3::Y * self.whirls).cross(root);
        let look = -out + Vec3::Y * 0.25;
        Berth { side: Side::Front, stands: self.stands, at: self.at + root.as_dvec3(), velocity, turn, look, beat: None }
    }

    /// Where hind claws of one of them meet those of the other one in the air.
    // fixed: follows from the shape of the model
    fn talons(&self, which: usize, leg: usize, size: f32) -> (DVec3, Vec3) {
        let turned = self.turn() * Quat::from_rotation_y([0.0, std::f32::consts::PI][which]);
        let side = [1.0, -1.0][leg % 2];
        let hub = turned * Vec3::Z * ([1.0, -1.0][which] * self.hub);
        let at = hub + turned * Vec3::new(TALONS[0] * side, -TALONS[1], 0.12) * size;
        (self.at + at.as_dvec3(), turned * Vec3::Z)
    }
}

/// Where a dragon has to be that hangs on the back of another one.
// fixed: how two bodies sway, which is only for the eye
pub fn rides((own, anatomy): One, (other, theirs): One, around: &impl Around) -> Berth {
    let size = anatomy.size;
    let places = other.places(theirs);
    let turned = trunk(&places);
    let (up, ahead) = (turned * Vec3::Y, turned * Vec3::NEG_Z);
    let time = own.grapple.cling.as_ref().map_or(0.0, |cling| cling.since) / anatomy.pace;
    let stands = other.mode != Mode::Air;
    // For a rake it rears up, and only its hind claws still hold on.
    let rears = own.fight.rake.rears(anatomy.pace);
    let lifts = (up * LIFTS[0] - ahead * LIFTS[1]) * (rears * size);
    let breast = (breast(other, theirs, &places) - other.position).as_vec3() + up * (THICK * (size + theirs.size)) + lifts;
    // It pulls and pushes on the other one, and shifts its weight.
    let twists = Quat::from_rotation_y(0.13 * sways(time, 1.1, 0.0)) * Quat::from_rotation_z(0.16 * sways(time, 0.9, 1.5));
    let (at, turn) = if stands {
        let flat = ahead.with_y(0.0).normalize_or(Vec3::NEG_Z);
        let breast = breast + Vec3::Y * (0.06 * sways(time, 1.4, 0.4) * size) - flat * (0.45 * size);
        let floor = around.floor(other.position + (breast - flat * (1.5 * size)).as_dvec3()).height;
        // The small one sits up there, and everybody else stands behind it.
        let high = (other.position.y - floor) as f32 + breast.y - HIPS * size;
        let steep = (high / (AHEAD * size)).clamp(-0.1, STEEPEST.sin()).asin();
        let heading = Quat::from_rotation_y((-flat.x).atan2(-flat.z));
        let turn = heading * twists * Quat::from_rotation_x(steep + 0.05 * sways(time, 1.2, 2.2) + 0.5 * REARS_UP * rears);
        (breast - turn * Vec3::NEG_Z * (AHEAD * size), turn)
    } else {
        let breast = breast - ahead * (BEHIND * size);
        let turn = turned * twists * Quat::from_rotation_x(RIDES + 0.07 * sways(time, 1.2, 2.2) + REARS_UP * rears);
        (breast - turn * Vec3::NEG_Z * (AHEAD * size), turn)
    };
    let velocity = other.velocity + other.spin.cross(at);
    let look = (ahead - up * 0.35).normalize_or(ahead);
    Berth { side: Side::Back, stands, at: other.position + at.as_dvec3(), velocity, turn, look, beat: Some(other.beat) }
}

/// What others can take hold of, and from where a dragon does that. Many can look for each other with this, because it
/// works out where all parts of a body are only once.
pub struct Hide {
    at: DVec3,
    /// Between its throat and its chest.
    from: DVec3,
    /// Pieces of its trunk from its position, and how thick they are.
    pieces: Vec<([Vec3A; 2], f32)>,
    /// How far from its position all of that is at most.
    wide: f32,
}

impl Hide {
    pub fn new((dragon, anatomy): One) -> Self {
        let places = dragon.places(anatomy);
        let throat = dragon.position + places.at[NECK].as_dvec3();
        let pieces: Vec<_> = (anatomy.tubes.iter().filter(|tube| tube.body <= 5 || tube.body == TAIL + 1))
            .map(|tube| {
                let along = tube.along * (0.5 * tube.length);
                ([tube.middle - along, tube.middle + along].map(|end| places.point(tube.body, end)), tube.radius)
            })
            .collect();
        let wide = pieces.iter().map(|(ends, thick)| ends[0].length().max(ends[1].length()) + thick).fold(0.0, f32::max);
        Self { at: dragon.position, from: throat.lerp(breast(dragon, anatomy, &places), 0.5), pieces, wide }
    }

    /// How far the skin of another one is from its chest in metres, and the way there. None if that is more than `most`.
    pub fn reach(&self, other: &Hide, most: f32) -> Option<(f32, Vec3)> {
        let off = (other.at - self.from).as_vec3a();
        if off.length() - other.wide > most {
            return None;
        }
        let near = other.pieces.iter().map(|(ends, thick)| {
            let there = closest([Vec3A::ZERO; 2], ends.map(|end| end + off)).1;
            (there.length() - thick, Vec3::from(there))
        });
        near.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(gap, _)| *gap <= most)
    }
}

/// From where a dragon would take hold of another one that is so far away. Nobody can grab what is behind it.
// fixed: what is before and behind a body like this one
pub fn side((own, _): One, (other, theirs): One, way: Vec3) -> Option<Side> {
    let (ahead, way) = (own.ahead(), way.normalize_or(own.ahead()));
    if way.dot(ahead) < -0.25 && way.dot(own.turn * Vec3::NEG_Y) < 0.6 {
        return None;
    }
    let theirs_ahead = other.ahead();
    let before = (own.position - other.position).as_vec3().dot(theirs_ahead) / theirs.size;
    let along = ahead.with_y(0.0).normalize_or(ahead).dot(theirs_ahead.with_y(0.0).normalize_or(theirs_ahead));
    Some(if along > 0.2 && before < 1.6 { Side::Back } else { Side::Front })
}

impl Dragon {
    /// How much somebody on its back weighs, compared with itself. Call it in each tick before it moves.
    // fixed: how it throws itself about, which is only for the eye. What it can do with that on its back is in the ontology
    pub fn bears(&mut self, anatomy: &Anatomy, weight: f32) {
        let (dt, pace) = (TICK as f32, anatomy.pace);
        let grapple = &mut self.grapple;
        grapple.bears = weight;
        grapple.since = if weight > 0.0 { grapple.since + dt } else { 0.0 };
        grapple.burden += (weight.min(1.0) - grapple.burden) * ease(if weight > 0.0 { 4.0 } else { 2.0 }, dt, pace);
        if weight <= 0.0 {
            return;
        }
        // It throws itself about under that, as far as it can.
        let time = grapple.since / pace;
        let much = grapple.burden * if self.mode == Mode::Air { 1.7 } else { 0.8 };
        let rolls = self.ahead() * (1.5 * time).cos() + self.turn * Vec3::X * (0.55 * (2.1 * time + 1.0).cos());
        self.fight.jolts(rolls * (much * dt / (pace * pace)));
    }

    /// What it does with its back, neck and tail to get somebody off its back.
    // fixed: only for the eye
    pub(crate) fn writhes(&self, anatomy: &Anatomy, aim: &mut [f32; BODIES]) {
        let much = self.grapple.burden;
        if much < 1e-3 {
            return;
        }
        let time = self.grapple.since / anatomy.pace;
        aim[SPINE] += much * 0.10 * sways(time, 1.6, 0.0);
        aim[SPINE + 1] += much * 0.26 * sways(time, 1.3, 1.0);
        aim[SPINE + 2] += much * 0.24 * sways(time, 1.5, 2.0);
        // The neck is pressed down, and the head turns back to whoever bites it.
        let turns = much * 0.55 * sways(time, 0.7, 0.5);
        aim[NECK] -= 0.42 * much;
        aim[NECK + 1] += turns;
        aim[NECK + 2] += 0.12 * much;
        aim[NECK + 3] += turns;
        aim[HEAD] += much * 0.25 * sways(time, 1.9, 0.2);
        aim[HEAD + 1] += turns;
        for part in 0..4 {
            let late = 0.8 * part as f32;
            // It is braked hard, and holds its tail down against that.
            let holds = 0.20 * smoothstep(3.6, 0.6, time);
            aim[TAIL + 2 * part] += much * (0.10 * sways(time - late, 1.7, 0.6) - holds);
            aim[TAIL + 2 * part + 1] += much * [0.20, 0.26, 0.32, 0.34][part] * sways(time - late, 1.4, 0.0);
        }
    }

    /// Brings its body to where it has to be to hold on to another one. Call this instead of [`Self::soar`], and
    /// [`Self::clutches`] when the other one has moved too. Says whether it touches the land.
    // fixed: springs that bring it there without a jolt. How quickly is in the ontology
    pub fn clings(
        &mut self,
        rules: &Grappling,
        anatomy: &Anatomy,
        poses: &Poses,
        around: &impl Around,
        berth: &Berth,
        (other, theirs): One,
    ) -> bool {
        let (dt, pace) = (TICK as f32, anatomy.pace);
        let mode = if berth.stands { Mode::Ground } else { Mode::Air };
        if self.mode != mode {
            self.change(mode);
        }
        (self.soar, self.tread, self.legs.leap) = (None, None, 0.0);
        self.since += dt;
        self.hit = 0.0;
        self.touch = Touch::default();
        self.crash.pass(&poses.crashing, pace, dt);
        let moment = self.look_around(anatomy, around);

        // How fast that place moves, with all of its swaying.
        let mut berth = *berth;
        if let Some(cling) = self.grapple.cling.as_ref().filter(|cling| cling.stands == berth.stands) {
            berth.velocity = (berth.at - cling.last).as_vec3() / dt;
        }
        // What still is between it and its place, and how fast that changes. No speed is too high to grab somebody, but
        // what is left of it goes into both of them.
        let comes = |this: &Self| {
            let speed = (this.velocity - berth.velocity).clamp_length_max(rules.cling_comes * unit(anatomy));
            // The other one has moved in this tick already.
            let off = (this.position - berth.at).as_vec3() + berth.velocity * dt;
            std::array::from_fn(|i| Spring { at: off[i], speed: speed[i] })
        };
        let mut cling = self.grapple.cling.take().unwrap_or_else(|| {
            Box::new(Cling {
                side: berth.side,
                stands: berth.stands,
                last: berth.at,
                off: comes(self),
                settle: Settle::default(),
                wings: Wings::new(self),
                since: 0.0,
            })
        });
        if cling.stands != berth.stands {
            (cling.stands, cling.off) = (berth.stands, comes(self));
        }
        (cling.since, cling.last) = (cling.since + dt, berth.at);
        // A jerk shakes both of them.
        let before = self.velocity;
        let whirl = self.shaken(anatomy, dt);
        let kick = self.velocity - before;
        cling.settle.jolt(self, 0.8 * whirl, pace);
        for (off, kick) in cling.off.iter_mut().zip((kick * 0.8).to_array()) {
            off.speed += kick;
            off.follow(0.0, rules.cling_settles / pace, 0.85, dt);
        }
        let off = |cling: &Cling, part: fn(&Spring) -> f32| Vec3::from_array(cling.off.each_ref().map(part));
        // Nobody goes through the other one on the way there. Skin pushes skin away.
        let at = berth.at + off(&cling, |spring| spring.at).as_dvec3();
        if let Some((deep, out)) = into([(self, anatomy), (other, theirs)], (other.position - at).as_vec3a()) {
            let mut away = out;
            if cling.side == Side::Back {
                // Whoever came from below climbs around the side that is closer.
                let [aside, up] = [Vec3::X, Vec3::Y].map(|axis| other.turn * axis);
                let side = if (at - other.position).as_vec3().dot(aside) < 0.0 { -1.0 } else { 1.0 };
                away = (out + aside * (side * (0.4 - out.dot(up)).max(0.0))).normalize_or(up);
            }
            let quick = (PRESSES * deep / pace).min(PRESSED * unit(anatomy));
            let lacks = (quick - off(&cling, |spring| spring.speed).dot(away)).max(0.0) * ease(34.0, dt, pace);
            let lacks = lacks.min(SHOVES * unit(anatomy));
            for (off, push) in cling.off.iter_mut().zip((away * lacks).to_array()) {
                off.speed += push;
            }
        }
        let velocity = berth.velocity + off(&cling, |spring| spring.speed);
        let faster = (velocity - self.velocity) / dt;
        self.velocity = velocity;
        self.position = berth.at + off(&cling, |spring| spring.at).as_dvec3();
        let whirl = cling.settle.turn(self, berth.turn, 2.6, pace, dt);

        self.fans(anatomy, poses, &mut cling, &berth, dt);
        let places = self.places(anatomy);
        let aim = self.braces(anatomy, &cling, &berth, &places, dt);
        trail(self, anatomy, &places, &aim, faster.clamp_length_max(0.8 * GRAVITY), whirl, dt);
        if berth.stands {
            self.drapes(anatomy, &moment);
        }
        self.bite(anatomy, dt);
        for grip in &mut self.grasp.grip {
            *grip += (1.0 - *grip) * ease(7.0, dt, pace);
        }
        self.power += (0.9 - self.power) * ease(1.0, dt, pace);
        self.grapple.cling = Some(cling);
        if berth.stands {
            return false;
        }
        let places = self.places(anatomy);
        anatomy.bumps.iter().zip(moment.bumps.iter().zip(&moment.walls)).any(|(bump, ((floor, up), wall))| {
            let at = places.point(bump.body, bump.at);
            (floor - at.y) * up.y + bump.radius > 0.0 || wall.is_some_and(|(far, out)| bump.radius - far - at.dot(out) > 0.0)
        })
    }

    /// Its wings beat to keep it where it is, however little there is to hold on to.
    // fixed: only for the eye, because its place follows from the other one
    fn fans(&mut self, anatomy: &Anatomy, poses: &Poses, cling: &mut Cling, berth: &Berth, dt: f32) {
        let pace = anatomy.pace;
        let time = cling.since / pace;
        let tempo = anatomy.beat * if berth.stands { 0.85 } else { 1.05 } * (1.0 + 0.12 * sways(time, 0.5, 1.0));
        let mut beat = self.beat + TAU * tempo * dt;
        if let Some(other) = berth.beat {
            // Two pairs of wings that beat above each other have to do that together.
            let off = (other - 0.5 - beat + 0.5 * TAU).rem_euclid(TAU) - 0.5 * TAU;
            beat += off * ease(2.5, dt, pace);
        }
        self.beat = beat.rem_euclid(TAU);
        let now = poses.beating(self.beat / TAU);
        // On the ground they beat in bursts, and stand open and high in between.
        let bursts = smoothstep(-0.25, 0.35, sways(time, 0.45, 0.6));
        let (raises, strong, open) = match (cling.side, berth.stands) {
            (Side::Back, false) => (27.0, 0.78, 0.92),
            (Side::Back, true) => (34.0, 0.25 + 0.55 * bursts, 0.80),
            (Side::Front, false) => (22.0, 0.80, 1.0),
            (Side::Front, true) => (30.0, 0.25 + 0.65 * bursts, 0.95),
        };
        let mut key = poses.glide.add(&poses.glide, &now, strong);
        key.up += raises + self.fight.rake.flaps(pace);
        let keys = [0, 1].map(|side| {
            // The two are never quite alike, because the other one pulls on it.
            let wave = |quick: f32, shift: f32| sways(time, quick, shift + 2.6 * side as f32);
            Key {
                up: (key.up + 9.0 * wave(1.1, 0.0)).min(78.0),
                back: key.back + 7.0 * wave(0.8, 1.0),
                hand: key.hand + 6.0 * wave(1.3, 2.0),
                elbow: (key.elbow * open + 0.05 * wave(0.9, 0.5)).clamp(0.0, 1.0),
                open: (key.open * open).clamp(0.0, 1.0),
                ..key
            }
        });
        cling.wings.follow(self, &keys, pace, dt);
        self.spread += (1.0 - self.spread) * ease(5.0, dt, pace);
        let pushes = (self.beat - TAU * 0.22).cos().max(0.0) * strong;
        self.load += (0.5 + 1.3 * pushes - self.load) * ease(8.0, dt, pace);
        for i in 0..WILLS {
            let aim = match i {
                will::STROKE | will::FEATHER | will::PLANE | will::TAIL_UP => 0.0,
                _ => CALM[i],
            };
            self.will[i] += (aim - self.will[i]) * ease(5.0, dt, pace);
        }
    }

    /// Where back, neck and tail go while it holds on.
    // fixed: only for the eye
    fn braces(&mut self, anatomy: &Anatomy, cling: &Cling, berth: &Berth, places: &Places, dt: f32) -> [f32; BODIES] {
        let time = cling.since / anatomy.pace;
        let goal = Goal { look: berth.look, ..Goal::default() };
        let mut aim = self.posture(anatomy, &goal, places, dt);
        aim[SPINE] = 0.10 * sways(time, 1.2, 0.0);
        aim[SPINE + 1] = 0.20 * sways(time, 0.9, 1.0);
        aim[SPINE + 2] = 0.18 * sways(time, 1.1, 2.0);
        let nods = 0.12 * sways(time, 1.4, 0.7);
        let turns = 0.22 * sways(time, 0.8, 1.7);
        match cling.side {
            Side::Back => {
                // Over the shoulders of the other one and down to its neck.
                aim[NECK] = -0.42 + nods;
                aim[NECK + 2] = -0.18;
                aim[HEAD] = -0.25 - nods;
            }
            Side::Front => {
                // Like a swan: up first, and then ahead to the other one.
                aim[NECK] = 0.10 + nods;
                aim[NECK + 2] = -0.52;
                aim[HEAD] = -0.62 - nods;
            }
        }
        aim[NECK + 1] += turns;
        aim[NECK + 3] -= 0.6 * turns;
        // The tail keeps its balance, and lies on the ground behind whoever stands on its hind feet.
        let nose = (-places.turn[PELVIS].z_axis.y).clamp(-1.0, 1.0).asin();
        for part in 0..4 {
            let late = 0.7 * part as f32;
            let lifts = if berth.stands { (nose + 0.10) * [0.55, 0.32, 0.12, 0.02][part] } else { 0.05 };
            aim[TAIL + 2 * part] = lifts + 0.12 * sways(time - late, 1.0, 0.3);
            aim[TAIL + 2 * part + 1] = [0.14, 0.20, 0.26, 0.30][part] * sways(time - late, 1.0, 1.9);
        }
        self.swings(anatomy, &mut aim);
        aim
    }

    /// Its claws take hold of the other one, and its hind feet stand on the ground if they can. `knot` is there face to
    /// face, with a number that says which of the two this is.
    // fixed: follows from the shape of the model, and springs that move a leg without a jolt
    pub fn clutches(&mut self, anatomy: &Anatomy, (other, theirs): One, knot: Option<(&Knot, usize)>, around: &impl Around) {
        let (dt, pace, size) = (TICK as f32, anatomy.pace, anatomy.size);
        let Some((side, stands)) = self.grapple.cling.as_ref().map(|cling| (cling.side, cling.stands)) else { return };
        let (places, beside) = (self.places(anatomy), other.places(theirs));
        // What is on the right of one is on the left of whoever faces it.
        let holds = |leg: usize, body: usize, model: Vec3A| {
            let faces = usize::from(side == Side::Front);
            let model = mirror(model, (leg + faces) % 2);
            let at = beside.point(body, on(theirs, body, model));
            let middle = beside.point(body, on(theirs, body, model * Vec3A::new(0.0, 0.9, 1.0)));
            (other.position + at.as_dvec3(), Vec3::from((at - middle).normalize_or(Vec3A::Y)))
        };
        let flat = level(Mat3A::from_quat(trunk(&places)));
        let before = [0, 1].map(|leg| self.legs.feet[leg]);
        let rips = self.fight.rake.rips(pace);
        for leg in 0..LEGS {
            let body = Anatomy::leg_body(leg);
            let hip = self.position + places.point(body, anatomy.hips[leg] - anatomy.hinges[body].at).as_dvec3();
            let (aim, up) = match (leg < 2, side, stands) {
                // Claws go down into the back, and along it.
                (true, Side::Back, _) if rips.is_some() => {
                    let (at, out) = holds(leg, CHEST, RIPS[0].lerp(RIPS[1], rips.unwrap_or_default()));
                    (at, (out + 1.2 * other.ahead()).normalize_or(out))
                }
                (true, ..) => holds(leg, CHEST, SHOULDER),
                (false, Side::Front, false) => {
                    let Some((knot, which)) = knot else { continue };
                    knot.talons(which, leg, size)
                }
                (false, ..) => {
                    let out = Vec3A::new([STANCE, -STANCE][leg % 2] * size - anatomy.hips[leg].x, 0.4 * size, 0.12 * size);
                    let under = hip + (flat * out).as_dvec3();
                    let floor = around.floor(under);
                    if stands && hip.y - floor.height < f64::from(1.12 * anatomy.reach[leg]) {
                        self.legs.stands(leg, under.with_y(floor.height), floor.up, [STRAYS * size, STEPS * pace, 0.34 * size], dt);
                        let foot = &mut self.legs.feet[leg];
                        foot.local = (places.turn[body].transpose() * ((foot.at - self.position).as_vec3a() - places.at[body])).into();
                        foot.drift = Vec3::ZERO;
                        continue;
                    }
                    holds(leg, PELVIS, FLANK)
                }
            };
            // No leg is longer than it is.
            let aim = hip + (aim - hip).as_vec3().clamp_length_max(0.99 * anatomy.reach[leg]).as_dvec3();
            let to = places.turn[body].transpose() * ((aim - self.position).as_vec3a() - places.at[body]);
            let foot = &mut self.legs.feet[leg];
            let since = self.grapple.cling.as_ref().map_or(0.0, |cling| cling.since) / pace;
            let quick = if leg < 2 && rips.is_some() { 22.0 } else { lerp(5.0, 11.0, smoothstep(0.0, 1.5, since)) } / pace;
            let next: [Spring; 3] = std::array::from_fn(|i| {
                let mut spring = Spring { at: foot.local[i], speed: foot.drift[i] };
                spring.follow(to[i], quick, 0.95, dt);
                spring
            });
            foot.local = Vec3::from_array(next.map(|spring| spring.at));
            foot.drift = Vec3::from_array(next.map(|spring| spring.speed));
            foot.at = self.position + places.point(body, foot.local.into()).as_dvec3();
            foot.up = foot.up.lerp(up, ease(5.0, dt, pace)).normalize_or(up);
            foot.planted = foot.at.distance(aim) < f64::from(0.35 * size);
        }
        if rips.is_some() {
            self.hooks(anatomy, dt);
        } else {
            self.slashes(anatomy, &places, &before, dt);
        }
    }

    /// Kicks itself off from the back of the other one, right after its claws came down there, and leaves it that way.
    // fixed: what its legs and wings do with that, which is only for the eye. How hard it is comes from the ontology
    pub fn kicks_off(&mut self, rules: &Grappling, anatomy: &Anatomy, way: Vec3, hard: f32) {
        let [right, left] = [0, 1].map(|leg| self.legs.feet[leg].drift);
        self.lets_go(rules, anatomy, way, hard);
        let push = 1.8 * anatomy.size / anatomy.pace;
        for (foot, drift) in self.legs.feet.iter_mut().zip([right, left, Vec3::new(0.0, -push, push), Vec3::new(0.0, -push, push)]) {
            foot.drift = drift;
        }
        // Its wings are on their way down.
        self.beat = 0.30 * TAU;
    }

    /// Lets go of the other one, or is thrown off, and leaves it that way. It keeps its speed.
    // fixed: how its body turns and its legs bend with that, which is only for the eye
    pub fn lets_go(&mut self, rules: &Grappling, anatomy: &Anatomy, way: Vec3, hard: f32) {
        if self.grapple.cling.take().is_none() {
            return;
        }
        let unit = unit(anatomy);
        let way = way.normalize_or_zero();
        self.velocity += way * (rules.part_speed * unit * hard);
        // It rolls away from there.
        self.fight.jolts(way.cross(Vec3::Y).normalize_or_zero() * (-1.6 * hard / anatomy.pace));
        if self.mode == Mode::Air {
            self.legs.release();
            self.since = 0.0;
        }
        self.legs.crouch = 0.4;
    }

    /// Somebody has just taken hold of it. The two of them go on with `common` speed, and that goes through its body.
    // fixed: no body is thrown around harder than this, and the rest is only for the eye
    pub fn seized(&mut self, anatomy: &Anatomy, common: Vec3) {
        let mut change = (common - self.velocity).clamp_length_max(2.2 * unit(anatomy));
        if self.mode == Mode::Ground {
            change = change.with_y(0.0);
        }
        self.velocity += change;
        let places = self.places(anatomy);
        let way = Vec3A::from(change).normalize_or(places.turn[CHEST] * Vec3A::NEG_Y);
        for body in [5, 7, TAIL + 3] {
            self.flinch(anatomy, &places, body, places.at[body] + places.turn[body] * Vec3A::Z * (0.8 * anatomy.size), way);
        }
        self.fight.jolts(self.turn * Vec3::X * (-0.9 / anatomy.pace));
    }

    /// Paws stretch out to somebody who is close, before they take hold.
    // fixed: follows from the front legs of the model, and only for the eye
    pub(crate) fn stretches(&mut self, anatomy: &Anatomy, places: &Places, dt: f32) {
        let Some(at) = self.grasp.grabs else { return };
        let pace = anatomy.pace;
        for leg in 0..2 {
            let side = [1.0, -1.0][leg];
            let hip = places.point(CHEST, anatomy.hips[leg] - anatomy.hinges[CHEST].at);
            let aside = places.turn[CHEST] * Vec3A::X * (0.42 * side * anatomy.size);
            let to = hip + (Vec3A::from(at) + aside - hip).clamp_length_max(0.97 * anatomy.reach[leg]);
            let to = places.turn[CHEST].transpose() * (to - places.at[CHEST]);
            let foot = &mut self.legs.feet[leg];
            if foot.planted {
                continue;
            }
            for i in 0..3 {
                let mut spring = Spring { at: foot.local[i], speed: foot.drift[i] };
                spring.follow(to[i], 6.0 / pace, 0.9, dt);
                (foot.local[i], foot.drift[i]) = (spring.at, spring.speed);
            }
            foot.at = self.position + places.point(CHEST, foot.local.into()).as_dvec3();
        }
    }
}

const _: () = assert!(TAIL + 1 == 12 && WING[0] == 19);
