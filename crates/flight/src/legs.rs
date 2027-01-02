//! Legs: when feet lift, where they land, and how they hold the body up.
//!
//! A planted foot stays where it is and pushes. The pushes of all planted feet together keep the
//! body at its height, level and on its way, as far as grip and strength allow. Nothing else moves
//! a dragon over the ground.

use dragon_core::glam::{DVec3, Mat3A, Quat, Vec3, Vec3A};
use dragon_core::{lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{Anatomy, GRAVITY, LEGS, outer};
use crate::poses::Manner;
use crate::tree::{Places, Push};

/// How well claws hold.
const GRIP: f32 = 0.95;
/// Metres from the middle of a paw of the model to where its push can go.
const PAW: f32 = 0.20;
/// Share of a stride that a foot stays down in the fastest run after a landing.
const HASTY: f32 = 0.20;
/// The shortest time in which a foot gets from one place to the next.
const SWINGS: f32 = 0.2;
/// How much faster than the ground passes a foot can move, in units.
const HURRIES: f32 = 3.0;
/// Seconds of crouching before a leap, in units of its pace.
pub const LEAP: f32 = 0.85;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Foot {
    /// Where it is in the world.
    pub at: DVec3,
    /// The same, seen from the body that the leg hangs on.
    pub local: Vec3,
    /// How fast `local` changes.
    pub(crate) drift: Vec3,
    /// Out of the ground below it.
    pub up: Vec3,
    pub planted: bool,
    /// Where it left the ground, and how much of its step is done.
    from: DVec3,
    step: f32,
    /// Seconds that its step takes.
    quick: f32,
    /// From 0, when it just touched the ground, to 1, when it carries its whole share.
    pub trust: f32,
    /// How hard it pushes, compared with the weight of the dragon.
    pub load: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Legs {
    pub feet: [Foot; LEGS],
    /// Steps done, where a whole number is a full stride.
    pub phase: f32,
    /// How fast it goes on, in strides per second.
    pub pace: f32,
    shift: [f32; LEGS],
    /// Share of a stride that a foot stays down.
    pub duty: f32,
    /// 0 is a walk, 1 a trot and 2 a gallop.
    pub gait: f32,
    /// How low it crouches, from 0 to 1.
    pub crouch: f32,
    /// Seconds since it began to crouch for a leap.
    pub leap: f32,
    /// The ground under it, smoothed.
    pub slope: Vec3,
    pub height: f64,
}

impl Foot {
    /// How fast it moves, as the body sees it that the leg hangs on.
    pub fn drift(&self) -> Vec3 {
        self.drift
    }
}

impl Default for Legs {
    fn default() -> Self {
        Self {
            feet: [Foot { up: Vec3::Y, ..Default::default() }; LEGS],
            phase: 0.0,
            pace: 0.0,
            shift: [0.90, 0.40, 0.5, 0.0],
            duty: 0.68,
            gait: 0.0,
            crouch: 0.0,
            leap: 0.0,
            slope: Vec3::Y,
            height: 0.0,
        }
    }
}

/// The ground at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    pub height: f64,
    pub up: Vec3,
}

/// What the legs are asked to do in one tick.
pub struct Way {
    /// Metres per second over the ground, without its height.
    pub go: Vec3,
    /// Radians per second to the left.
    pub turn: f32,
}

/// The position of a foot in the air, for a body that flies: 0 has the legs tucked in, and 1 stretches
/// them to the ground.
pub fn tucked(anatomy: &Anatomy, leg: usize, out: f32) -> Vec3A {
    let side = if leg.is_multiple_of(2) { 1.0 } else { -1.0 };
    let (tuck, reach) = if leg < 2 {
        (Vec3A::new(0.42 * side, 1.18, -0.95), Vec3A::new(0.56 * side, -0.02, -1.70))
    } else {
        (Vec3A::new(0.36 * side, 1.42, 2.75), Vec3A::new(0.57 * side, -0.10, 0.80))
    };
    let from = anatomy.stand / anatomy.size;
    (tuck.lerp(reach, out) - Vec3A::new(0.0, from, 1.403)) * anatomy.size
}

/// Where a foot stands at ease, on the height of its hip.
fn rest(anatomy: &Anatomy, places: &Places, position: DVec3, leg: usize) -> DVec3 {
    let body = Anatomy::leg_body(leg);
    let hip = places.point(body, anatomy.hips[leg] - anatomy.hinges[body].at);
    let spread = (anatomy.feet[leg] - anatomy.hips[leg]) * Vec3A::new(1.0, 0.0, 1.0);
    position + (hip + level(places.turn[body]) * spread).as_dvec3()
}

impl Legs {
    pub fn planted(&self) -> usize {
        self.feet.iter().filter(|foot| foot.planted).count()
    }

    /// Feet in the air follow the body like weights on springs.
    pub fn hang(&mut self, anatomy: &Anatomy, places: &Places, position: DVec3, out: f32, dt: f32) {
        for (leg, foot) in self.feet.iter_mut().enumerate() {
            let body = Anatomy::leg_body(leg);
            foot.planted = false;
            foot.trust = 0.0;
            foot.load = 0.0;
            foot.step = 1.0;
            let aim = Vec3::from(tucked(anatomy, leg, out) - anatomy.hinges[body].at);
            let quick = 3.2 / anatomy.pace * if leg < 2 { 1.0 } else { 0.85 };
            let pull = (aim - foot.local) * quick * quick - foot.drift * (1.5 * quick);
            foot.drift += pull * dt;
            foot.local += foot.drift * dt;
            foot.at = position + places.point(body, foot.local.into()).as_dvec3();
            foot.up = foot.up.lerp(Vec3::Y, 1.0 - (-dt * 5.0).exp());
        }
        self.pace = 0.0;
    }

    /// Plants feet that reached the ground. Gives how many there are.
    pub fn touch(&mut self, floors: &[Floor; LEGS]) -> usize {
        for (foot, floor) in self.feet.iter_mut().zip(floors) {
            if !foot.planted && foot.at.y <= floor.height {
                foot.at.y = floor.height;
                foot.up = floor.up;
                foot.planted = true;
                foot.trust = 0.0;
                foot.drift = Vec3::ZERO;
            }
        }
        self.planted()
    }

    /// Feet push the body away. Each one leaves the ground when its leg is stretched, and follows then.
    pub fn push_off(&mut self, anatomy: &Anatomy, places: &Places, position: DVec3) {
        for (leg, foot) in self.feet.iter_mut().enumerate() {
            let body = Anatomy::leg_body(leg);
            let hip = position + places.point(body, anatomy.hips[leg] - anatomy.hinges[body].at).as_dvec3();
            let away = foot.at - hip;
            let longest = f64::from(anatomy.reach[leg] * 1.03);
            if away.length() > longest {
                foot.planted = false;
                foot.at = hip + away.normalize() * longest;
            }
            foot.local = (places.turn[body].transpose() * ((foot.at - position).as_vec3a() - places.at[body])).into();
        }
    }

    /// One foot stands at a place on the ground, and takes a step when it is too far from there. That is how far it may
    /// be, how many seconds a step takes, and how high it goes.
    pub(crate) fn stands(&mut self, leg: usize, aim: DVec3, up: Vec3, [strays, long, high]: [f32; 3], dt: f32) {
        // One stays down while the other one steps.
        let free = self.feet[leg ^ 1].planted;
        let foot = &mut self.feet[leg];
        if foot.planted {
            if (foot.at - aim).with_y(0.0).length() < f64::from(strays) || !free {
                foot.up = foot.up.lerp(up, 0.1).normalize_or(Vec3::Y);
                return;
            }
            foot.planted = false;
            (foot.from, foot.step) = (foot.at, 0.0);
        } else if foot.step >= 1.0 {
            // It comes out of the air.
            (foot.from, foot.step) = (foot.at, 0.0);
        }
        foot.step = (foot.step + dt / long).min(1.0);
        let t = smoothstep(0.0, 1.0, foot.step);
        foot.at = foot.from.lerp(aim, f64::from(t)) + DVec3::Y * f64::from(high * (std::f32::consts::PI * foot.step).sin());
        foot.up = foot.up.lerp(up, 0.2).normalize_or(Vec3::Y);
        if foot.step >= 1.0 {
            (foot.planted, foot.trust) = (true, 1.0);
        }
    }

    /// A paw that strikes is where it wants to be. When that is over, it goes back to the ground with a step that takes
    /// `long` seconds.
    pub(crate) fn lifts(&mut self, leg: usize, at: DVec3, up: Vec3, long: f32) {
        let foot = &mut self.feet[leg];
        (foot.at, foot.up, foot.from) = (at, up, at);
        (foot.planted, foot.trust, foot.load) = (false, 0.0, 0.0);
        (foot.step, foot.quick) = (0.0, long);
    }

    pub fn release(&mut self) {
        for foot in &mut self.feet {
            foot.planted = false;
            foot.drift = Vec3::ZERO;
        }
    }

    /// Moves feet over the ground for one tick.
    #[expect(clippy::too_many_arguments)]
    pub fn walk(
        &mut self,
        anatomy: &Anatomy,
        places: &Places,
        position: DVec3,
        velocity: Vec3,
        spin: Vec3,
        way: &Way,
        floor: &impl Fn(DVec3) -> Floor,
        dt: f32,
    ) {
        let size = anatomy.size;
        let flat = velocity.with_y(0.0);
        let high = anatomy.stand;
        // Steps follow the speed it has, and a little the one it wants, so it starts at once.
        let speed = flat.length().max(way.go.length() * 0.5);
        let froude = speed * speed / (GRAVITY * high);
        let trot = smoothstep(0.45, 1.0, froude);
        let gallop = smoothstep(2.4, 4.0, froude);
        let ease = |now: &mut f32, aim: f32, pace: f32| *now += (aim - *now) * (1.0 - (-pace * dt / anatomy.pace).exp());
        ease(&mut self.gait, trot + gallop, 1.0);
        let (trot, gallop) = (self.gait.min(1.0), (self.gait - 1.0).max(0.0));
        let walk = lerp(0.80, 0.66, smoothstep(0.02, 0.35, froude));
        ease(&mut self.duty, lerp(lerp(walk, 0.52, trot), 0.32, gallop), 1.5);
        // Animals of every size take strides in the same proportion to their speed.
        let stride = 2.3 * high * froude.max(0.03).powf(0.3);
        let turning = way.turn.abs().max(spin.y.abs() * 0.6) * 0.9 * size;
        let going = speed.max(turning) > 0.10 * (GRAVITY * size).sqrt();
        // Legs only reach so far, so whoever is fast has to step more often.
        let far = 0.98 * high;
        let pace = if going { (speed.max(turning) / stride).max(speed * self.duty / far).max(0.16 / anatomy.pace) } else { 0.0 };
        if going && self.pace < 0.03 / anatomy.pace {
            // It starts with a hind foot.
            self.phase = self.duty;
            self.pace = pace * 0.6;
        }
        ease(&mut self.pace, pace, 2.5);
        if going {
            self.phase = (self.phase + self.pace * dt).rem_euclid(1.0);
        }
        // Front right, front left, back right, back left, as shares of a stride.
        // Like most reptiles it moves opposite feet nearly together, so no side is ever without a foot.
        let walk = [0.90, 0.40, 0.50, 0.0];
        let trots = [0.0, 0.5, 0.5, 0.0];
        let gallops = [0.52, 0.40, 0.90, 0.0];
        for leg in 0..LEGS {
            let near = |from: f32, to: f32| from + (to - from + 0.5).rem_euclid(1.0) - 0.5;
            let aim = lerp(near(gallops[leg], walk[leg]), near(gallops[leg], trots[leg]), trot);
            self.shift[leg] = lerp(aim, gallops[leg], gallop);
        }

        // At a run all feet land together, close under the body, for one push.
        let until = LEAP * anatomy.pace - self.leap;
        let gathers = self.leap > 0.0 && flat.length() * anatomy.pace > size;
        let pushes = self.leap > 0.0 && until <= 0.0;

        let moving = self.feet.iter().filter(|foot| !foot.planted).count();
        let mut free = if moving == 0 { 1 } else { 0 };
        // How many feet have to stay down while another one lifts.
        let needed = if self.gait < 0.4 {
            2
        } else if self.gait < 1.3 {
            1
        } else {
            0
        };
        let mut down = LEGS - moving;
        let stance = if going { self.duty / self.pace.max(0.1) } else { 0.0 };
        // A standing dragon first corrects the foot that is farthest off.
        let rest = |leg: usize| rest(anatomy, places, position, leg);
        let off = |leg: usize, foot: &Foot| (rest(leg) - foot.at).with_y(0.0).length() as f32;
        let worst = (0..LEGS).max_by(|&a, &b| off(a, &self.feet[a]).total_cmp(&off(b, &self.feet[b]))).unwrap_or(0);

        for leg in 0..LEGS {
            let home = rest(leg);
            let body = Anatomy::leg_body(leg);
            let hip = position + places.point(body, anatomy.hips[leg] - anatomy.hinges[body].at).as_dvec3();
            let now = (self.phase - self.shift[leg]).rem_euclid(1.0);
            let foot = &mut self.feet[leg];
            if foot.planted {
                ease(&mut foot.trust, 1.0, 7.0);
                // It feels for the ground if there is none right below it.
                let under = floor(foot.at.with_y(foot.at.y + f64::from(0.1 * size)));
                let gap = foot.at.y - under.height;
                if gap.abs() > f64::from(0.01 * size) {
                    let most = f64::from(0.8 * size / anatomy.pace * dt);
                    foot.at.y -= gap.clamp(-most, most);
                    foot.up = foot.up.lerp(under.up, 0.2).normalize_or(Vec3::Y);
                }
                let away = (foot.at - hip).as_vec3().dot(flat) < 0.0;
                let long = away && foot.at.distance(hip) as f32 > anatomy.reach[leg] * 1.03;
                // Whoever misses the first half of its turn waits for the next one.
                let due = going && now > self.duty && now < 0.5 + 0.5 * self.duty && foot.trust > 0.3;
                let astray = !going && leg == worst && free > 0 && (rest(leg) - foot.at).with_y(0.0).length() as f32 > 0.20 * size;
                let gather = gathers && until < anatomy.pace * if leg < 2 { 0.42 } else { 0.50 } && until > 0.12 * anatomy.pace;
                let lifts = if self.leap > 0.0 && (gathers || pushes) {
                    gather || (pushes && foot.at.distance(hip) as f32 > anatomy.reach[leg] * 1.05)
                } else {
                    (due && down > needed) || astray || (long && self.leap == 0.0)
                };
                if lifts {
                    down -= 1;
                    if astray {
                        free -= 1;
                    }
                    foot.planted = false;
                    foot.from = foot.at;
                    foot.step = 0.0;
                    foot.quick = 1.1 * anatomy.pace;
                }
            }
            if !foot.planted && pushes {
                // It has done its part.
                foot.at += (velocity * dt).as_dvec3();
            } else if !foot.planted {
                foot.trust = 0.0;
                foot.load = 0.0;
                // It comes down when its share of the stride begins again.
                let left =
                    if going && now > self.duty { (1.0 - now) / self.pace.max(0.1) } else { (1.0 - foot.step).max(0.0) * foot.quick * 0.5 };
                let left = if gathers { until.max(dt) } else { left };
                foot.step += ((1.0 - foot.step) * dt / left.max(dt)).max(dt / foot.quick * 0.3);
                // It lands where the body will be in the middle of the next step.
                let ahead =
                    if gathers { flat * (0.16 * anatomy.pace) } else { flat * (stance * 0.5) + (flat - way.go) * (0.16 * anatomy.pace) };
                let turn = Quat::from_rotation_y((way.turn * 0.6 + spin.y * 0.4) * (left + stance * 0.5));
                let around = turn * (home - position).as_vec3().with_y(0.0);
                // Out of reach is of no use.
                let deep = (hip.y - floor(home).height) as f32;
                let reach = (anatomy.reach[leg] * 0.99).powi(2) - deep * deep;
                let ahead = ahead.clamp_length_max(reach.max(0.0).sqrt().max(0.25 * high));
                let mut land = position + (around + flat * left + ahead).as_dvec3();
                land.y = hip.y;
                let mut ground = floor(land);
                // Never step off an edge if there is ground nearer to the hip.
                for closer in [0.6, 0.3, 0.0] {
                    if hip.y - ground.height < f64::from(anatomy.reach[leg]) * 1.25 {
                        break;
                    }
                    let near = home.lerp(land, closer);
                    ground = floor(DVec3::new(near.x, hip.y, near.z));
                    (land.x, land.z) = (near.x, near.z);
                }
                land.y = ground.height.max(hip.y - f64::from(anatomy.reach[leg]) * 1.3);
                let t = foot.step.clamp(0.0, 1.0);
                let along = t * t * (3.0 - 2.0 * t);
                let old = foot.at;
                let mut at = foot.from.lerp(land, f64::from(along));
                let lift = (0.18 + 0.03 * self.gait) * size * smoothstep(0.0, 0.25, foot.from.distance(land) as f32 / size).max(0.3);
                at.y += f64::from(lift * (std::f32::consts::PI * t.powf(0.85)).sin().max(0.0));
                // Clear what lies between.
                let under = floor(DVec3::new(at.x, hip.y, at.z));
                at.y = at.y.max(under.height);
                foot.at =
                    old + (at - old).clamp_length_max(f64::from((flat.length() * 4.0 + 12.0 * size / anatomy.pace * 0.3) * dt).max(0.02));
                foot.up = foot.up.lerp(ground.up, 1.0 - (-dt * 6.0 / anatomy.pace * 0.3).exp()).normalize_or(Vec3::Y);
                if foot.step >= 1.0 && foot.at.y - under.height < f64::from(0.06 * size) {
                    foot.at.y = under.height;
                    foot.up = under.up;
                    foot.planted = true;
                }
            }
            let away = (foot.at - position).as_vec3a() - places.at[body];
            foot.local = (places.turn[body].transpose() * away).into();
        }
    }

    /// Takes over feet that hung in the air, or did steps of another kind.
    pub fn begin(&mut self, anatomy: &Anatomy) {
        for foot in &mut self.feet {
            if !foot.planted {
                (foot.from, foot.step, foot.quick) = (foot.at, 0.0, 0.5 * anatomy.pace);
            }
        }
        // The stride goes on where the first foot that stands has just come down.
        if let Some(leg) = (0..LEGS).rev().find(|&leg| self.feet[leg].planted) {
            self.phase = (self.shift[leg] + 0.04).rem_euclid(1.0);
        }
    }

    /// Begins at a full gallop.
    pub fn gallops(&mut self) {
        (self.gait, self.duty) = (2.0, HASTY);
    }

    /// Steps in time with a body that moves evenly by itself. `way` is how it moves now.
    #[expect(clippy::too_many_arguments)]
    pub fn tread(
        &mut self,
        anatomy: &Anatomy,
        manner: &Manner,
        places: &Places,
        position: DVec3,
        way: &Way,
        floor: &impl Fn(DVec3) -> Floor,
        dt: f32,
    ) {
        let (size, pace, high) = (anatomy.size, anatomy.pace, anatomy.stand);
        let speed = way.go.length();
        let froude = speed * speed / (GRAVITY * high);
        let brisk = smoothstep(0.30, 0.90, froude);
        let gallop = smoothstep(1.9, 3.4, froude);
        let ease = |now: &mut f32, aim: f32, quick: f32| *now += (aim - *now) * (1.0 - (-quick * dt / pace).exp());
        ease(&mut self.gait, brisk + gallop, 1.8);
        let (brisk, gallop) = (self.gait.min(1.0), (self.gait - 1.0).max(0.0));
        let slow = lerp(0.76, 0.66, smoothstep(0.02, 0.30, froude));
        // Whoever is faster than any gallop flies most of the way from step to step.
        let gallops = lerp(0.36 * manner.stands, HASTY, smoothstep(6.0, 16.0, froude));
        ease(&mut self.duty, lerp(lerp(slow, 0.56 * manner.stands, brisk), gallops, gallop), 3.0);

        // Animals of every size take strides in the same proportion to their speed, as far as legs reach.
        let stride = 2.3 * high * froude.max(0.03).powf(0.3);
        let turning = way.turn.abs() * 0.9 * size;
        let going = speed.max(turning) > 0.06 * (GRAVITY * size).sqrt();
        let far = lerp(0.92, 1.12, gallop) * high;
        let tempo = if going {
            (speed / stride).max(turning * manner.turns / (0.9 * size)).max(speed * self.duty / far).max(0.34 / pace)
        } else {
            0.0
        };
        // The young take shorter steps, but at a run they need the time in the air.
        let tempo = tempo * lerp(manner.steps, 1.0, 0.7 * gallop);
        if going && self.pace == 0.0 {
            // It starts with the hind foot that is farther back.
            let back = |leg: usize| (self.feet[leg].at - rest(anatomy, places, position, leg)).as_vec3().dot(way.go);
            let first = if back(2) < back(3) { 2 } else { 3 };
            if self.planted() == LEGS {
                self.phase = (self.shift[first] + self.duty).rem_euclid(1.0);
            }
            self.pace = tempo * 0.8;
        }
        if going {
            ease(&mut self.pace, tempo, 4.0);
            self.phase = (self.phase + self.pace * dt).rem_euclid(1.0);
        } else {
            self.pace = 0.0;
        }
        // Front right, front left, back right, back left, as shares of a stride. A walk goes around: back
        // left, front left, back right, front right. The faster it gets, the more opposite feet go together.
        let (walks, trots, gallops) = ([0.80, 0.30, 0.50, 0.0], [0.92, 0.42, 0.50, 0.0], [0.52, 0.40, 0.90, 0.0]);
        for leg in 0..LEGS {
            let near = |from: f32, to: f32| from + (to - from + 0.5).rem_euclid(1.0) - 0.5;
            let aim = lerp(near(gallops[leg], walks[leg]), near(gallops[leg], trots[leg]), brisk);
            self.shift[leg] = lerp(aim, gallops[leg], gallop);
        }

        let stance = if going { self.duty / self.pace } else { 0.0 };
        let home: [DVec3; LEGS] = std::array::from_fn(|leg| rest(anatomy, places, position, leg));
        let off: [f32; LEGS] = std::array::from_fn(|leg| (home[leg] - self.feet[leg].at).with_y(0.0).length() as f32);
        // Who stands puts one foot after the other where it belongs.
        let worst = (0..LEGS).max_by(|&a, &b| off[a].total_cmp(&off[b])).filter(|&leg| off[leg] > 0.13 * size);
        let tidies = if self.planted() == LEGS && !going && self.leap == 0.0 { worst } else { None };
        for leg in 0..LEGS {
            let body = Anatomy::leg_body(leg);
            let hip = position + places.point(body, anatomy.hips[leg] - anatomy.hinges[body].at).as_dvec3();
            let now = (self.phase - self.shift[leg]).rem_euclid(1.0);
            let swings = (now - self.duty) / (1.0 - self.duty);
            let foot = &mut self.feet[leg];
            if foot.planted {
                foot.trust = (foot.trust + dt / (0.3 * stance).max(0.1 * pace)).min(1.0);
                let under = floor(foot.at.with_y(foot.at.y + f64::from(0.3 * size)));
                let most = f64::from(1.5 * size / pace * dt);
                foot.at.y += (under.height - foot.at.y).clamp(-most, most);
                foot.up = foot.up.lerp(under.up, 0.2).normalize_or(Vec3::Y);
                // Whoever misses the start of its turn waits for the next one, unless it is left behind.
                let due = going && (0.0..0.4).contains(&swings) && foot.trust >= 1.0;
                let behind = (hip - foot.at).as_vec3().dot(way.go) > 0.0;
                let left = behind && self.leap == 0.0 && foot.at.distance(hip) as f32 > anatomy.reach[leg] * 1.12;
                if due || left || tidies == Some(leg) {
                    foot.planted = false;
                    (foot.from, foot.step) = (foot.at, 0.0);
                    foot.quick = if going { ((1.0 - self.duty) / self.pace).min(0.55 * pace) } else { 0.55 * pace };
                }
            }
            if !foot.planted {
                (foot.trust, foot.load) = (0.0, 0.0);
                if foot.step >= 1.0 && going && (0.0..0.4).contains(&swings) {
                    // The body was too high for it to reach the ground. It goes on with the next step.
                    (foot.from, foot.step) = (foot.at, 0.0);
                }
                // It comes down when its share of the stride begins again.
                let left = if going && swings > 0.0 { (1.0 - now) / self.pace } else { (1.0 - foot.step) * foot.quick };
                // Whoever starts in the middle of a stride has too little time for that, and takes a little more.
                foot.step = (foot.step + ((1.0 - foot.step) * dt / left.max(dt)).min(dt / (SWINGS * pace))).min(1.0);
                // It lands where its hip will be in the middle of the next step.
                let turn = Quat::from_rotation_y(way.turn * (left + 0.5 * stance));
                let around = turn * (home[leg] - position).as_vec3().with_y(0.0);
                let deep = (hip.y - floor(home[leg].with_y(hip.y)).height) as f32;
                let reach = ((anatomy.reach[leg] * 1.04).powi(2) - deep * deep).max(0.0).sqrt();
                let ahead = (turn * way.go * (stance * 0.5)).clamp_length_max(reach.max(0.25 * high));
                let land = position + (around + way.go * left + ahead).as_dvec3();
                let mut land = land.with_y(hip.y);
                let mut ground = floor(land);
                // Never step off an edge if there is ground nearer to the hip.
                let deepest = f64::from(anatomy.reach[leg]) * 1.3;
                for closer in [0.6, 0.3, 0.0] {
                    if hip.y - ground.height < deepest {
                        break;
                    }
                    land = home[leg].lerp(land, closer).with_y(hip.y);
                    ground = floor(land);
                }
                land.y = ground.height.max(hip.y - deepest);
                let t = foot.step;
                // It leaves the ground quickly, and comes down as slowly as the ground passes.
                let along = t * t * (3.0 - 2.0 * t);
                let long = smoothstep(0.0, 0.6, foot.from.distance(land) as f32 / size).max(0.35);
                let lift = (0.17 + 0.03 * brisk + 0.10 * gallop) * manner.lifts * size * long;
                let mut at = foot.from.lerp(land, f64::from(along));
                at.y += f64::from(lift * (std::f32::consts::PI * t.powf(0.8)).sin().max(0.0));
                let under = floor(at.with_y(hip.y));
                at.y = at.y.max(under.height);
                // No longer than the leg.
                let away = (at - hip).clamp_length_max(f64::from(anatomy.reach[leg] * 1.08));
                // Whatever changes its mind, no foot jumps there.
                let was = position + places.point(body, foot.local.into()).as_dvec3();
                let most = f64::from((1.2 * speed + HURRIES * (GRAVITY * size).sqrt()) * dt);
                foot.at = was + (hip + away - was).clamp_length_max(most);
                foot.up = foot.up.lerp(ground.up, 1.0 - (-6.0 * dt / pace).exp()).normalize_or(Vec3::Y);
                if t >= 1.0 && foot.at.y - under.height < f64::from(0.08 * size) {
                    foot.at.y = under.height;
                    foot.up = under.up;
                    foot.planted = true;
                }
            }
            foot.drift = Vec3::ZERO;
            foot.local = (places.turn[body].transpose() * ((foot.at - position).as_vec3a() - places.at[body])).into();
        }
        let share = 1.0 / self.planted().max(1) as f32;
        for foot in &mut self.feet {
            foot.load = if foot.planted { share } else { 0.0 };
        }
    }

    /// Stretches all feet to the front, and lets them slide over the ground with a body that is too fast to run. `way` is
    /// how fast it moves over the ground.
    pub fn skid(&mut self, anatomy: &Anatomy, places: &Places, position: DVec3, way: Vec3, floor: &impl Fn(DVec3) -> Floor, dt: f32) {
        let size = anatomy.size;
        let ahead = way.normalize_or_zero();
        let aside = ahead.cross(Vec3::Y);
        // The ground is never quite even, and shakes them.
        let gone = (position.x * f64::from(ahead.x) + position.z * f64::from(ahead.z)) as f32 / size;
        for leg in 0..LEGS {
            let body = Anatomy::leg_body(leg);
            let side = if leg.is_multiple_of(2) { 1.0 } else { -1.0 };
            let [reaches, spreads] = if leg < 2 { [0.55, 0.10] } else { [0.95, 0.16] };
            // One of each pair is a little ahead.
            let reaches = reaches + [0.16, -0.16, -0.18, 0.18][leg];
            let shakes = [(gone * 1.7 + leg as f32 * 2.1).sin(), (gone * 2.3 + leg as f32 * 1.3).sin()].map(|x| 0.05 * x);
            let off = ahead * (reaches + shakes[0]) + aside * (side * spreads + shakes[1]);
            let hip = position + places.point(body, anatomy.hips[leg] - anatomy.hinges[body].at).as_dvec3();
            let mut to = rest(anatomy, places, position, leg) + (off * size).as_dvec3();
            let under = floor(to.with_y(hip.y));
            to.y = under.height;
            // Whoever is high above the ground stretches less far, so that the feet stay on it.
            let reach = f64::from(anatomy.reach[leg] * 1.02);
            let down = (hip.y - to.y).clamp(0.0, 0.98 * reach);
            let level = (to - hip).with_y(0.0).clamp_length_max((reach * reach - down * down).sqrt());
            let to = hip + level - DVec3::Y * down;

            let foot = &mut self.feet[leg];
            // They go there with the body, like weights on springs.
            let quick = 9.0 / anatomy.pace;
            let aim = Vec3::from(places.turn[body].transpose() * ((to - position).as_vec3a() - places.at[body]));
            let pull = (aim - foot.local) * quick * quick - foot.drift * (1.8 * quick);
            foot.drift += pull * dt;
            foot.local += foot.drift * dt;
            foot.at = position + places.point(body, foot.local.into()).as_dvec3();
            let under = floor(foot.at.with_y(hip.y));
            foot.planted = foot.at.y < under.height + f64::from(0.06 * size);
            if foot.at.y < under.height {
                foot.at.y = under.height;
                foot.local = (places.turn[body].transpose() * ((foot.at - position).as_vec3a() - places.at[body])).into();
            }
            foot.up = foot.up.lerp(under.up, 0.2).normalize_or(Vec3::Y);
            (foot.trust, foot.load, foot.step) = (0.0, 0.0, 1.0);
        }
        self.pace = 0.0;
    }

    /// How far the middle of the feet is from where the body would have it.
    pub fn lean(&self, anatomy: &Anatomy, places: &Places, position: DVec3) -> Vec3A {
        let planted = (0..LEGS).filter(|&leg| self.feet[leg].planted);
        let off = planted.map(|leg| (self.feet[leg].at - rest(anatomy, places, position, leg)).with_y(0.0).as_vec3a());
        off.sum::<Vec3A>() / self.planted().max(1) as f32
    }

    /// The pushes of all planted feet that together come closest to `wish`, which is a push around
    /// the root of the tail. Feet can only push away from the ground, and slip if they push too much
    /// to the side. What is left of the twist goes through the width of the paws.
    pub fn push(&mut self, anatomy: &Anatomy, position: DVec3, wish: Push, strength: f32) -> ([Vec3A; LEGS], Vec3A) {
        let weight = anatomy.mass * GRAVITY;
        let size = anatomy.size;
        let at: [Vec3A; LEGS] = std::array::from_fn(|leg| (self.feet[leg].at - position).as_vec3a());
        let mut trust: [f32; LEGS] = std::array::from_fn(|leg| {
            let foot = &self.feet[leg];
            if foot.planted { 0.05 + 0.95 * foot.trust } else { 0.0 }
        });
        let mut pushes = [Vec3A::ZERO; LEGS];
        for _ in 0..3 {
            let mut left = wish;
            for leg in 0..LEGS {
                left.force -= pushes[leg];
                left.twist -= at[leg].cross(pushes[leg]);
            }
            // The smallest pushes that would do it, by the weighted pseudo-inverse. Twists are
            // measured in sizes of the dragon, so that both halves count the same.
            let (mut straight, mut mixed, mut turned) = (0.0, Mat3A::ZERO, Mat3A::ZERO);
            for leg in 0..LEGS {
                let r = at[leg] / size;
                let cross = Mat3A::from_cols(r.cross(Vec3A::X), r.cross(Vec3A::Y), r.cross(Vec3A::Z));
                straight += trust[leg];
                mixed += cross * trust[leg];
                turned += (Mat3A::from_diagonal(Vec3::splat(r.length_squared())) - outer(r, r)) * trust[leg];
            }
            if straight == 0.0 {
                break;
            }
            let soft = 0.015;
            let light = 1.0 / (straight + soft * 0.2);
            let twist = left.twist / size;
            let solid = turned + Mat3A::from_diagonal(Vec3::splat(soft)) - mixed * mixed.transpose() * light;
            let y = solid.inverse() * (twist - mixed * left.force * light);
            let x = (left.force - mixed.transpose() * y) * light;
            for leg in 0..LEGS {
                if trust[leg] == 0.0 {
                    continue;
                }
                let r = at[leg] / size;
                let more = (x + y.cross(r)) * trust[leg];
                let sum = pushes[leg] + more;
                let up = Vec3A::from(self.feet[leg].up);
                let press = sum.dot(up);
                if press <= 0.0 {
                    pushes[leg] = Vec3A::ZERO;
                    trust[leg] = 0.0;
                    continue;
                }
                let press = press.min(strength * weight);
                let side = (sum - up * sum.dot(up)).clamp_length_max(press * GRIP);
                pushes[leg] = up * press + side;
            }
        }
        let mut left = wish.twist;
        let mut press = 0.0;
        for leg in 0..LEGS {
            left -= at[leg].cross(pushes[leg]);
            press += pushes[leg].y.max(0.0);
            self.feet[leg].load = pushes[leg].length() / weight;
        }
        (pushes, left.clamp_length_max(press * PAW * size))
    }
}

/// The heading of a body without its pitch and roll.
pub fn level(turn: Mat3A) -> Mat3A {
    let back = (turn.z_axis * Vec3A::new(1.0, 0.0, 1.0)).normalize_or(Vec3A::Z);
    Mat3A::from_cols(Vec3A::Y.cross(back), Vec3A::Y, back)
}
