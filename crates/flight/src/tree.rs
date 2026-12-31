//! Motion of bodies that hang on each other by hinges, after Featherstone's articulated body method.
//!
//! Everything is measured in the directions of the world, from the root of the tail. A velocity is
//! a spin and the speed of the point that passes that origin.

use dragon_core::glam::{Mat3A, Quat, Vec3, Vec3A};

use crate::anatomy::{Anatomy, BODIES, HAND, WING, Weight, outer};

/// Where all bodies are, and how they move.
#[derive(Clone, Debug)]
pub struct Places {
    pub turn: [Mat3A; BODIES],
    pub at: [Vec3A; BODIES],
    pub axis: [Vec3A; BODIES],
    spin: [Vec3A; BODIES],
    flow: [Vec3A; BODIES],
}

impl Places {
    /// `plane` is how far the axis of the wingbeat leans back. `wrists` are where hands begin on their arms.
    pub fn new(
        anatomy: &Anatomy,
        (turn, spin, speed): (Quat, Vec3, Vec3),
        angles: &[f32; BODIES],
        rates: &[f32; BODIES],
        plane: f32,
        wrists: [Vec3A; 2],
    ) -> Self {
        let (turn, spin, speed) = (Mat3A::from_quat(turn), spin.into(), speed.into());
        let (sin, cos) = plane.sin_cos();
        let joint = |i: usize| {
            let hinge = &anatomy.hinges[i];
            match i {
                _ if i == WING[0] => (Vec3A::new(0.0, -sin, cos), hinge.offset),
                _ if i == WING[1] => (Vec3A::new(0.0, sin, -cos), hinge.offset),
                _ if i == WING[0] + HAND => (hinge.axis, wrists[0]),
                _ if i == WING[1] + HAND => (hinge.axis, wrists[1]),
                _ => (hinge.axis, hinge.offset),
            }
        };
        let mut this = Self {
            turn: [turn; BODIES],
            at: [Vec3A::ZERO; BODIES],
            axis: [Vec3A::ZERO; BODIES],
            spin: [spin; BODIES],
            flow: [speed; BODIES],
        };
        for i in 1..BODIES {
            let parent = anatomy.hinges[i].parent;
            let (axis, offset) = joint(i);
            let from = this.turn[parent];
            this.at[i] = this.at[parent] + from * offset;
            this.turn[i] = from * turned(axis, angles[i]);
            let axis = from * axis;
            this.axis[i] = axis;
            this.spin[i] = this.spin[parent] + axis * rates[i];
            this.flow[i] = this.flow[parent] + this.at[i].cross(axis) * rates[i];
        }
        this
    }

    /// Where a point of a body is.
    pub fn point(&self, body: usize, local: Vec3A) -> Vec3A {
        self.at[body] + self.turn[body] * local
    }

    /// How fast a point moves that belongs to a body.
    pub fn speed(&self, body: usize, at: Vec3A) -> Vec3A {
        self.flow[body] + self.spin[body].cross(at)
    }

    pub fn spin(&self, body: usize) -> Vec3A {
        self.spin[body]
    }
}

pub(crate) fn turned(axis: Vec3A, angle: f32) -> Mat3A {
    let (s, c) = angle.sin_cos();
    let t = axis * (1.0 - c);
    let k = axis * s;
    Mat3A::from_cols(
        Vec3A::new(t.x * axis.x + c, t.x * axis.y + k.z, t.x * axis.z - k.y),
        Vec3A::new(t.y * axis.x - k.z, t.y * axis.y + c, t.y * axis.z + k.x),
        Vec3A::new(t.z * axis.x + k.y, t.z * axis.y - k.x, t.z * axis.z + c),
    )
}

/// A turning push around the origin, and a straight one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Push {
    pub twist: Vec3A,
    pub force: Vec3A,
}

impl Push {
    pub fn add(&mut self, at: Vec3A, force: Vec3A) {
        self.twist += at.cross(force);
        self.force += force;
    }
}

/// What a muscle does to its hinge.
#[derive(Clone, Copy, Debug)]
pub enum Drive {
    /// A torque now, and how much of it is lost for each radian per second squared of the answer.
    /// That second part keeps strong springs calm in long steps.
    Pull(f32, f32),
    /// It moves with exactly this acceleration, whatever that needs.
    Move(f32),
}

#[derive(Clone, Copy, Debug)]
pub struct Answer {
    pub spin: Vec3A,
    /// Of the point of the body that is at the origin.
    pub speed: Vec3A,
    pub rates: [f32; BODIES],
}

/// How hard a body resists: turning from turning, turning from moving, and moving from moving.
#[derive(Clone, Copy)]
struct Heavy {
    turn: Mat3A,
    both: Mat3A,
    pull: Mat3A,
}

fn crossing(p: Vec3A) -> Mat3A {
    Mat3A::from_cols(p.cross(Vec3A::X), p.cross(Vec3A::Y), p.cross(Vec3A::Z))
}

/// Finds all accelerations.
pub fn solve(anatomy: &Anatomy, weights: &[Weight; BODIES], places: &Places, pushes: &[Push; BODIES], drives: &[Drive; BODIES]) -> Answer {
    let none = Heavy { turn: Mat3A::ZERO, both: Mat3A::ZERO, pull: Mat3A::ZERO };
    let mut heavy = [none; BODIES];
    let mut held = [Push::default(); BODIES];
    for i in 0..BODIES {
        let weight = &weights[i];
        held[i] = Push { twist: -pushes[i].twist, force: -pushes[i].force };
        if weight.mass == 0.0 {
            continue;
        }
        let turn = places.turn[i];
        let away = turn * weight.center;
        let center = places.at[i] + away;
        let square = center.length_squared() - away.length_squared();
        let shift = Mat3A::from_diagonal(dragon_core::glam::Vec3::splat(square)) - outer(center, center) + outer(away, away);
        let around = turn * weight.inertia * turn.transpose() + shift * weight.mass;
        heavy[i] = Heavy { turn: around, both: crossing(center) * weight.mass, pull: Mat3A::IDENTITY * weight.mass };
        let (spin, flow) = (places.spin[i], places.flow[i]);
        let force = (flow + spin.cross(center)) * weight.mass;
        let twist = around * spin + center.cross(flow) * weight.mass;
        held[i].twist += spin.cross(twist) + flow.cross(force);
        held[i].force += spin.cross(force);
    }

    // From the tips to the hips: what each body feels like to its parent.
    let mut along = [Push::default(); BODIES];
    let mut stiff = [0.0; BODIES];
    let mut left = [0.0; BODIES];
    let mut drift = [(Vec3A::ZERO, Vec3A::ZERO); BODIES];
    for i in (1..BODIES).rev() {
        let axis = places.axis[i];
        let slide = places.at[i].cross(axis);
        let (spin, flow) = (places.spin[i], places.flow[i]);
        let rate = {
            // The rate of the hinge is the part of the spin that its parent does not have.
            let parent = anatomy.hinges[i].parent;
            (spin - places.spin[parent]).dot(axis)
        };
        let bias = (spin.cross(axis) * rate, (spin.cross(slide) + flow.cross(axis)) * rate);
        drift[i] = bias;
        let h = heavy[i];
        let (mut passed, carried);
        match drives[i] {
            Drive::Move(rate) => {
                let (turn, pull) = (bias.0 + axis * rate, bias.1 + slide * rate);
                passed = held[i];
                passed.twist += h.turn * turn + h.both * pull;
                passed.force += h.both.transpose() * turn + h.pull * pull;
                carried = h;
            }
            Drive::Pull(torque, lost) => {
                let u = Push { twist: h.turn * axis + h.both * slide, force: h.both.transpose() * axis + h.pull * slide };
                let d = axis.dot(u.twist) + slide.dot(u.force) + lost;
                let rest = torque - axis.dot(held[i].twist) - slide.dot(held[i].force);
                let share = 1.0 / d.max(1e-9);
                carried = Heavy {
                    turn: h.turn - outer(u.twist, u.twist * share),
                    both: h.both - outer(u.twist, u.force * share),
                    pull: h.pull - outer(u.force, u.force * share),
                };
                passed = held[i];
                passed.twist += carried.turn * bias.0 + carried.both * bias.1 + u.twist * (rest * share);
                passed.force += carried.both.transpose() * bias.0 + carried.pull * bias.1 + u.force * (rest * share);
                along[i] = u;
                stiff[i] = share;
                left[i] = rest;
            }
        }
        let parent = anatomy.hinges[i].parent;
        heavy[parent].turn += carried.turn;
        heavy[parent].both += carried.both;
        heavy[parent].pull += carried.pull;
        held[parent].twist += passed.twist;
        held[parent].force += passed.force;
    }

    // The hips are free, and everything else follows them.
    let h = heavy[0];
    let light = h.pull.inverse();
    let across = h.both * light;
    let spin = (h.turn - across * h.both.transpose()).inverse() * (across * held[0].force - held[0].twist);
    let speed = light * (-held[0].force - h.both.transpose() * spin);
    let mut answer = Answer { spin, speed, rates: [0.0; BODIES] };
    let mut all = [(spin, speed); BODIES];
    for i in 1..BODIES {
        let (spin, speed) = all[anatomy.hinges[i].parent];
        let (spin, speed) = (spin + drift[i].0, speed + drift[i].1);
        let rate = match drives[i] {
            Drive::Move(rate) => rate,
            Drive::Pull(..) => (left[i] - along[i].twist.dot(spin) - along[i].force.dot(speed)) * stiff[i],
        };
        answer.rates[i] = rate;
        all[i] = (spin + places.axis[i] * rate, speed + places.at[i].cross(places.axis[i]) * rate);
    }
    answer
}

/// Momentum of the whole dragon around the origin, for tests and for balance.
pub fn momentum(weights: &[Weight; BODIES], places: &Places) -> Push {
    let mut sum = Push::default();
    for i in 0..BODIES {
        let weight = &weights[i];
        let turn = places.turn[i];
        let away = turn * weight.center;
        let center = places.at[i] + away;
        let speed = places.speed(i, center);
        let mut own = turn * weight.inertia * turn.transpose();
        own += (outer(away, away) - Mat3A::from_diagonal(dragon_core::glam::Vec3::splat(away.length_squared()))) * weight.mass;
        sum.add(center, speed * weight.mass);
        sum.twist += own * places.spin(i);
    }
    sum
}

#[cfg(test)]
mod tests {
    use dragon_core::glam::DVec3;

    use super::*;

    /// Tumbling in empty space with loose joints, nothing may change the momentum.
    #[test]
    fn momentum_stays_while_it_tumbles() {
        let anatomy = Anatomy::new(crate::anatomy::MODEL);
        let mut angles = [0.0f32; BODIES];
        let mut rates: [f32; BODIES] = std::array::from_fn(|i| if i == 0 { 0.0 } else { (i as f32 * 1.7).sin() * 0.8 });
        let mut turn = Quat::IDENTITY;
        let (mut spin, mut speed) = (Vec3A::new(0.3, -0.5, 0.8), Vec3A::new(1.0, 2.0, -5.0));
        let mut at = DVec3::ZERO;
        let wrists = WING.map(|wing| anatomy.hinges[wing + HAND].offset);
        let see = |turn: Quat, spin: Vec3A, speed: Vec3A, angles: &_, rates: &_| {
            Places::new(&anatomy, (turn, spin.into(), speed.into()), angles, rates, 0.0, wrists)
        };
        let around = |sum: Push, at: DVec3| sum.twist + at.as_vec3a().cross(sum.force);
        let first = momentum(&anatomy.weights, &see(turn, spin, speed, &angles, &rates));
        let start = around(first, at);
        let dt = 1.0 / 4000.0;
        for _ in 0..4000 {
            let places = see(turn, spin, speed, &angles, &rates);
            let mut drives = [Drive::Pull(0.0, 0.0); BODIES];
            // A few joints are moved by force, which must not change the sum either.
            drives[20] = Drive::Move(0.4);
            drives[5] = Drive::Move(-0.3);
            let answer = solve(&anatomy, &anatomy.weights, &places, &[Push::default(); BODIES], &drives);
            speed += (answer.speed + spin.cross(speed)) * dt;
            spin += answer.spin * dt;
            for i in 1..BODIES {
                rates[i] += answer.rates[i] * dt;
                angles[i] += rates[i] * dt;
            }
            at += speed.as_dvec3() * f64::from(dt);
            turn = (Quat::from_scaled_axis(Vec3::from(spin) * dt) * turn).normalize();
        }
        let last = momentum(&anatomy.weights, &see(turn, spin, speed, &angles, &rates));
        println!("{:?} {:?} / {:?} {:?}", first.force, last.force, start, around(last, at));
        assert!(first.force.distance(last.force) < first.force.length() * 0.01);
        assert!(start.distance(around(last, at)) < start.length() * 0.02);
    }
}
