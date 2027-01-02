//! Walking on key poses.
//!
//! The body moves evenly along its way, on the height that its legs give it, and bends its path no
//! tighter than a runner can. Steps keep time with that: a foot that stands stays where it is, and one
//! that swings lands where the hip will be. Hips, back and shoulders move with the same stride, and
//! neck and tail come after like weights on springs. See [`crate::soar`] for the air.

use defs::FlightFeel;
use dragon_core::glam::{DVec3, Quat, Vec2, Vec3};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{Anatomy, BODIES, CHEST, GRAVITY, HEAD, LEGS, NECK, PELVIS, SPINE, TAIL, WING};
use crate::crash::{Blow, Crash, Touch};
use crate::dragon::{Around, CALM, Dragon, Goal, Mode, Moment, WILLS};
use crate::drink::leans;
use crate::legs::{LEAP, Way, level};
use crate::pilot::unit;
use crate::poses::{Key, Manner, Poses};
use crate::soar::{Settle, Spring, Wings, trail};

const TAU: f32 = std::f32::consts::TAU;
/// Joints that are not in the wings.
const BACK: usize = WING[0];
/// When in a gallop all feet are off the ground, below the belly. The body is highest then.
const GATHERED: f32 = 0.87;

/// What walking on key poses remembers from tick to tick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tread {
    settle: Settle,
    wings: Wings,
    /// Radians that it heads to the left of north, and how fast that changes.
    heading: f32,
    turns: f32,
    /// How fast it speeds up, in metres per second squared.
    faster: f32,
    /// How much the ground below it rises ahead and to the right, in radians.
    slope: [Spring; 2],
    /// Radians that it leans into a turn, to the left.
    lean: Spring,
    /// How much its steps show in its body, from 0 to 1.
    steps: f32,
    /// What the steps add to each joint, and how fast that changes.
    sways: [f32; BACK],
    swaying: [f32; BACK],
    /// Radians that the tail is lifted out of the ground.
    lifts: f32,
    /// Radians that the nose is up, for a leap or after a landing.
    rears: Spring,
}

/// Where the eyes of a young dragon go that has nothing to do: how far to the right and up of where it
/// should look, and how far it tilts its head, in radians. `time` is in units of its pace.
fn glance(time: f32) -> (Vec2, f32) {
    /// How long it looks at one thing.
    const EACH: f32 = 6.5;
    let count = (time / EACH).floor();
    let chance = |k: f32| (count * k + 0.31).fract();
    // Every third time or so it looks where it should.
    if chance(0.618) < 0.35 {
        return (Vec2::ZERO, 0.0);
    }
    (Vec2::new(chance(0.755) * 1.8 - 0.9, chance(0.570) * 0.75 - 0.40), chance(0.819) * 0.8 - 0.4)
}

/// The ground below its feet.
struct Under {
    /// Below the root of the tail, in metres.
    height: f64,
    /// How much it rises ahead and to the right, as tangents.
    ahead: f32,
    right: f32,
}

impl Tread {
    fn new(dragon: &mut Dragon, anatomy: &Anatomy) -> Self {
        let places = dragon.places(anatomy);
        let ahead = level(places.turn[CHEST]).z_axis * -1.0;
        // Whoever lands has its nose up, and lets it come down.
        let nose = (-(places.turn[PELVIS].z_axis + places.turn[CHEST].z_axis).y * 0.5).clamp(-0.6, 0.6).asin();
        // Whoever already ran when it landed goes on with that stride.
        if dragon.legs.pace == 0.0 {
            dragon.legs.begin(anatomy);
        }
        Self {
            settle: Settle::default(),
            wings: Wings::new(dragon),
            heading: (-ahead.x).atan2(-ahead.z),
            turns: dragon.spin.y,
            faster: 0.0,
            slope: [Spring::default(); 2],
            lean: Spring::default(),
            steps: 0.0,
            sways: [0.0; BACK],
            swaying: [0.0; BACK],
            lifts: 0.0,
            rears: Spring::still(nose),
        }
    }

    fn ahead(&self) -> Vec3 {
        Quat::from_rotation_y(self.heading) * Vec3::NEG_Z
    }

    fn under(&self, dragon: &Dragon, anatomy: &Anatomy, around: &impl Around) -> Under {
        let turn = Quat::from_rotation_y(self.heading);
        let least = dragon.position.y - f64::from(1.6 * anatomy.stand);
        let [a, b, c, d]: [f64; LEGS] = std::array::from_fn(|leg| {
            let p = dragon.position + (turn * Vec3::from(anatomy.feet[leg]).with_y(0.3 * anatomy.size)).as_dvec3();
            around.floor(p).height.max(least)
        });
        let (front, back) = (anatomy.feet[0], anatomy.feet[2]);
        let ahead = ((a + b - c - d) * 0.5) as f32 / (back.z - front.z);
        let right = ((a - b) as f32 / front.x + (c - d) as f32 / back.x) * 0.25;
        Under { height: (c + d) * 0.5 + f64::from(ahead * back.z), ahead, right }
    }

    /// Moves the dragon along its way for one tick.
    #[expect(clippy::too_many_arguments)]
    fn go(&mut self, feel: &FlightFeel, dragon: &mut Dragon, anatomy: &Anatomy, manner: &Manner, under: &Under, goal: &Goal, dt: f32) {
        let (unit, pace, size) = (unit(anatomy), anatomy.pace, anatomy.size);
        let ease = |quick: f32| 1.0 - (-quick * dt / pace).exp();
        let wanted = goal.go.with_y(0.0);
        let ahead = self.ahead();
        let flat = dragon.velocity.with_y(0.0);
        let speed = flat.dot(ahead);

        // It turns on the spot if it has to, and in a wide bend when it runs.
        let (mut turn, mut fast) = (0.0, 0.0);
        if wanted.length() > 0.05 * unit {
            let off = ahead.cross(wanted).y.atan2(ahead.dot(wanted));
            let most = (feel.walk_corners * GRAVITY / speed.abs().max(0.1)).min(0.68 * manner.turns / pace);
            turn = (off * 1.7 * manner.turns / pace).clamp(-most, most);
            // It slows down for tight turns, and up a hill.
            fast = wanted.length() * lerp(0.12, 1.0, smoothstep(-0.1, 0.9, off.cos())) * (1.0 - 0.9 * under.ahead).clamp(0.2, 1.05);
        }
        if goal.back > 0.0 {
            (turn, fast) = (0.0, -goal.back);
        }
        self.turns += (turn - self.turns) * ease(3.0 * manner.turns);
        self.heading = (self.heading + self.turns * dt).rem_euclid(TAU);

        let stops = lerp(feel.walk_stops, 0.36, smoothstep(3.0, 1.2, speed / unit));
        let faster = ((fast - speed) * 1.8 * manner.turns / pace).clamp(-stops * GRAVITY, feel.walk_starts * manner.turns * GRAVITY);
        self.faster += (faster - self.faster) * ease(6.0);
        let ahead = self.ahead();
        let aside = (flat - ahead * flat.dot(ahead)) * (1.0 - ease(6.0));
        let mut speed = speed + self.faster * dt;
        if fast == 0.0 && speed.abs() < 0.02 * unit {
            speed = 0.0;
        }
        let mut flat = ahead * speed + aside;
        // Claws only hold on so much of a slope.
        let up = dragon.legs.slope;
        let steep = up.with_y(0.0).length() / up.y.max(0.1);
        if steep > 1.0 {
            flat += up.with_y(0.0).normalize_or_zero() * (GRAVITY * (steep - 1.0).min(0.7) * dt);
        }

        // Legs are springs. They carry the body along with the ground, but never pull it down.
        let rises = under.ahead * flat.dot(ahead) + under.right * flat.dot(ahead.cross(Vec3::Y));
        let quick = lerp(4.2, 7.5, smoothstep(0.4, 1.6, dragon.since / pace)) / pace;
        let high = self.high(dragon, anatomy, manner);
        let off = (under.height - dragon.position.y) as f32 + high;
        let lift = off * quick * quick + (rises - dragon.velocity.y) * 1.9 * quick;
        let mut climbs = dragon.velocity.y + lift.clamp(-GRAVITY, 3.0 * GRAVITY) * dt;
        if dragon.since < 4.0 * pace && dragon.legs.leap == 0.0 {
            // They catch a landing, and don't throw it up again.
            climbs = climbs.min(rises.max(0.0) + (1.2 * GRAVITY * off.max(0.0)).sqrt());
        }
        dragon.velocity = flat + Vec3::Y * climbs;

        // The leap: away, up and ahead, as hard as the legs can.
        if dragon.legs.leap > LEAP * pace {
            let quick = 1.0 - (-8.0 * dt / pace).exp();
            let away = ahead * (speed + 0.5 * size / pace).max(2.4 * size / pace) + Vec3::Y * (3.0 * size / pace);
            dragon.velocity = dragon.velocity.lerp(away + Vec3::Y * rises.max(0.0), quick);
        }
        self.lean.follow((self.turns * speed / GRAVITY).atan() * 0.55, 3.5 / pace, 1.0, dt);
        for (now, aim) in self.slope.iter_mut().zip([under.ahead.atan() * 0.85, under.right.atan() * 0.6]) {
            now.follow(aim.clamp(-0.65, 0.65), 5.0 / pace, 1.0, dt);
        }
        dragon.legs.height = under.height;
        let up = Vec3::Y - ahead * under.ahead - ahead.cross(Vec3::Y) * under.right;
        dragon.legs.slope = dragon.legs.slope.lerp(up.normalize(), ease(4.0)).normalize_or(Vec3::Y);
    }

    /// Stops in time for a wall or a trunk, so that its nose hardly touches it. It can still go along it.
    fn stop(&mut self, feel: &FlightFeel, dragon: &mut Dragon, anatomy: &Anatomy, moment: &Moment, around: &impl Around, dt: f32) {
        let size = anatomy.size;
        // Whoever sees it too late still doesn't stop at once.
        let hardest = 2.0 * feel.walk_halts * GRAVITY * dt;
        // Ground that is too steep to climb is a wall too.
        let way = dragon.velocity.with_y(0.0);
        if let Some(way) = way.try_normalize() {
            // It climbs over whatever is lower than its shoulders.
            const LONG: usize = 3;
            let chest = dragon.position + (self.ahead() * -anatomy.feet[0].z).as_dvec3();
            let step = 0.7 * size;
            let mut last = around.floor(chest).height;
            let rises: [f64; 8] = std::array::from_fn(|i| {
                let p = chest + (way * (i as f32 * step)).as_dvec3();
                last = around.floor(p.with_y(last + f64::from(1.5 * size))).height;
                last
            });
            let steep = |i: &usize| (rises[i + LONG] - rises[*i]) as f32 > 1.2 * LONG as f32 * step;
            if let Some(i) = (0..rises.len() - LONG).find(steep) {
                let most = (2.0 * feel.walk_halts * i as f32 * step / size).sqrt() * unit(anatomy);
                let fast = dragon.velocity.dot(way);
                if fast > most {
                    dragon.velocity -= way * (fast - most).min(hardest);
                    self.faster = self.faster.min(0.0);
                }
            }
        }
        let places = dragon.places(anatomy);
        for (bump, wall) in anatomy.bumps.iter().zip(&moment.walls).take(4) {
            let Some((far, out)) = *wall else { continue };
            let level = Vec3::from(out).with_y(0.0);
            if level.length() < 0.7 {
                continue;
            }
            let level = level.normalize();
            let room = (far + places.point(bump.body, bump.at).dot(out) - bump.radius) / size;
            // As fast as it can still stop, or slowly back.
            let most = if room > 0.0 { (2.0 * feel.walk_halts * room).sqrt() } else { (2.0 * room).max(-0.4) } * unit(anatomy);
            let into = -dragon.velocity.dot(level);
            if into > most {
                dragon.velocity += level * (into - most).min(hardest);
                self.faster = self.faster.min(0.0);
            }
        }
    }

    /// Metres from the ground to the root of the tail right now.
    fn high(&self, dragon: &Dragon, anatomy: &Anatomy, manner: &Manner) -> f32 {
        let legs = &dragon.legs;
        let gallop = (legs.gait - 1.0).max(0.0);
        let round = legs.phase * TAU;
        // In a walk it is lowest when a hind foot takes over, and in a gallop when the front feet stand.
        let walks = -0.016 * (2.0 * round).cos() * (1.0 - gallop) * (0.5 + 0.5 * legs.gait.min(1.0));
        // In a springy trot it is highest between two pairs of feet. The legs give, so it is told early.
        let springs = manner.springs * (2.0 * round + 1.74).cos() * legs.gait.min(1.0) * (1.0 - gallop);
        let leaps = 0.075 * (round - TAU * GATHERED).cos() * gallop;
        let low = 0.05 * legs.gait * 0.5 + 0.30 * legs.crouch + 0.24 * dragon.grapple.burden * (1.0 - legs.crouch);
        anatomy.stand * (1.0 - low) + anatomy.size * ((walks + springs + leaps) * self.steps - 1.25 * self.nose(dragon).sin())
    }

    /// Radians that the trunk is turned up by its steps or for a leap.
    fn nose(&self, dragon: &Dragon) -> f32 {
        let gallop = (dragon.legs.gait - 1.0).max(0.0);
        0.085 * (TAU * (dragon.legs.phase - GATHERED)).cos() * gallop * self.steps + self.rears.at
    }

    /// Turns the body along its way, and moves every joint towards its pose.
    fn show(&mut self, dragon: &mut Dragon, anatomy: &Anatomy, poses: &Poses, moment: &Moment, goal: &Goal, dt: f32) {
        let pace = anatomy.pace;
        let manner = poses.manner(anatomy.growth);
        let ease = |quick: f32| 1.0 - (-quick * dt / pace).exp();
        let legs = &dragon.legs;
        let gallop = (legs.gait - 1.0).max(0.0);
        let round = legs.phase * TAU;
        let moves = smoothstep(0.0, 0.35 / pace, legs.pace);
        self.steps += (moves - self.steps) * ease(2.5);
        let walks = self.steps * (1.0 - gallop) * manner.sways;
        let swings = dragon.fight.rake.nose(pace, true);
        let rears = if legs.leap > LEAP * pace { 0.34 } else { -0.05 * legs.crouch + swings };
        let quick = if legs.leap > 0.0 || swings != 0.0 { 5.0 } else { 1.8 };
        self.rears.follow(rears, quick / pace, 1.0, dt);

        // What the stride does with the trunk. The hip and the shoulder of a leg that swings go ahead and down.
        let gathers = (round - TAU * GATHERED).cos();
        let mut sways = [0.0; BACK];
        sways[SPINE] = -0.17 * gathers * gallop * self.steps;
        sways[SPINE + 1] = -0.11 * walks * round.cos();
        sways[SPINE + 2] = 0.05 * walks * (round - TAU * 0.80).cos();
        let hips = [self.nose(dragon) - 0.5 * sways[SPINE], -0.055 * walks * round.cos(), 0.030 * walks * (round - TAU * 0.85).cos()];
        for part in 0..4 {
            let late = 0.75 * part as f32;
            sways[TAIL + 2 * part] = 0.09 * gallop * self.steps * (round - TAU * GATHERED - late).cos();
            sways[TAIL + 2 * part + 1] = [0.05, 0.07, 0.09, 0.11][part] * walks * (round - late).cos();
        }
        // The neck nods a little with each front foot.
        sways[NECK] = -0.012 * walks * (2.0 * round + 0.6).cos() - 0.05 * gallop * self.steps * gathers;
        // Who stands shifts its weight now and then.
        let time = dragon.since / pace;
        let idle = (1.0 - self.steps) * smoothstep(1.0, 4.0, time);
        let shifts = idle * (0.012 + 0.016 * manner.looks) * ((0.23 * time).sin() + (0.41 * time + 1.0).sin());
        // The young can't stand still: they breathe fast, swing their tails, and shake their wings into place.
        let plays = idle * manner.looks;
        sways[SPINE] += 0.014 * plays * (0.85 * time).sin();
        for part in 0..4 {
            let late = 0.8 * part as f32;
            let swings = (0.42 * time - late).sin() + 0.7 * (0.97 * time - 1.4 * late).sin() * (0.13 * time).sin();
            sways[TAIL + 2 * part + 1] += [0.04, 0.07, 0.11, 0.15][part] * plays * swings;
        }
        let shakes = time.rem_euclid(31.0) - 12.0;
        let shakes = plays * smoothstep(0.0, 1.6, shakes) * smoothstep(5.0, 2.6, shakes);

        let tilt =
            Quat::from_rotation_x(self.slope[0].at + hips[0]) * Quat::from_rotation_z(self.slope[1].at + self.lean.at + hips[2] + shifts);
        let aim = Quat::from_rotation_y(self.heading + hips[1]) * tilt * leans(goal);
        // After a landing the front comes down softly.
        let whirl = self.settle.turn(dragon, aim, 2.2, pace, dt);

        // Closing wings close first and come down then, so they don't sweep the ground.
        let speed = dragon.velocity.with_y(0.0).length() / unit(anatomy);
        let wanted = goal.go.length() / unit(anatomy);
        let spread = if dragon.legs.leap > 0.0 { 1.0 } else { smoothstep(0.4, 1.5, speed - wanted) };
        // Wings flare for a blow with the claws. They keep the balance.
        let flares = dragon.fight.rake.flares(pace);
        let quick = if flares > spread { 5.0 } else { 3.2 };
        let spread = spread.max(flares);
        dragon.spread += (spread - dragon.spread) * ease(if spread > dragon.spread { quick } else { 0.95 });
        let open = poses.halt.mix(&poses.ready, dragon.legs.crouch);
        let raised = poses.folded.mix(&open, smoothstep(0.02, 0.60, dragon.spread));
        let opened = poses.folded.mix(&open, smoothstep(0.22, 0.90, dragon.spread));
        let bobs = (1.3 + 40.0 * manner.springs) * self.steps * (1.0 - dragon.spread);
        let flaps = dragon.fight.rake.flaps(pace) * smoothstep(0.05, 0.4, dragon.spread);
        let keys = [0.0, 0.5].map(|side| {
            let up = raised.up + bobs * (2.0 * round + side).cos() + 13.0 * shakes + flaps;
            Key { up, elbow: opened.elbow + 0.10 * shakes, open: opened.open + 0.06 * shakes, ..opened }
        });
        self.wings.follow(dragon, &keys, pace, dt);
        for (will, calm) in dragon.will.iter_mut().zip(CALM).take(WILLS) {
            *will += (calm - *will) * ease(5.0);
        }
        dragon.power -= dragon.power * ease(0.8);
        dragon.load += (0.3 * dragon.spread - dragon.load) * ease(3.0);

        // The springs of back, neck and tail know nothing of the stride.
        for i in SPINE..BACK {
            dragon.angles[i] -= self.sways[i];
            dragon.rates[i] -= self.swaying[i];
        }
        let places = dragon.places(anatomy);
        // It looks around, most of all when it stands.
        let (eyes, tilts) = glance(time);
        let looks = manner.looks * lerp(1.0, 0.3, self.steps) * (1.0 - gallop) * f32::from(goal.go == Vec3::ZERO || eyes.y < 0.0);
        let look = goal.look.normalize_or(self.ahead());
        let right = look.cross(Vec3::Y).normalize_or(Vec3::X);
        let look = Quat::from_rotation_y(-eyes.x * looks) * Quat::from_axis_angle(right, eyes.y * looks) * look;
        let mut aim: [f32; BODIES] = dragon.posture(anatomy, &Goal { look, ..*goal }, &places, dt);
        aim[HEAD + 2] += tilts * plays;
        // It bends into a turn from head to tail.
        let bends = (self.turns * pace).clamp(-1.0, 1.0);
        aim[SPINE] = -0.08 * dragon.legs.crouch;
        aim[SPINE + 1] = -0.26 * bends;
        aim[SPINE + 2] = 0.0;
        // Who runs stretches its neck, and who leaps draws it in.
        aim[NECK] -= 0.30 * gallop - 0.12 * dragon.legs.crouch;
        aim[NECK + 2] += 0.14 * gallop;
        // The young hold their heads high, and their tails too.
        let holds = manner.holds.to_radians() * (1.0 - 0.5 * gallop);
        aim[NECK] += holds;
        aim[HEAD] -= holds;
        dragon.grasp.nods(&mut aim);
        if let Some(sip) = &goal.sip {
            dragon.dips(anatomy, &places, sip, &mut aim);
        }
        let deep = [4, 5].map(|i| {
            let bump = &anatomy.bumps[i];
            moment.bumps[i].0 + 1.6 * bump.radius - places.point(bump.body, bump.at).y
        });
        let deep = deep[0].max(deep[1]) / anatomy.size;
        self.lifts = (self.lifts + (deep.clamp(-0.4, 0.4) * 1.5 / pace) * dt).clamp(0.0, 0.7);
        let steep = self.nose(dragon);
        for part in 0..4 {
            aim[TAIL + 2 * part] = 0.05 + (steep + self.lifts + holds) * [0.6, 0.3, 0.1, 0.0][part] + 0.05 * dragon.legs.crouch;
            aim[TAIL + 2 * part + 1] = -bends * [0.12, 0.16, 0.18, 0.18][part];
        }
        dragon.swings(anatomy, &mut aim);
        let faster = self.ahead() * self.faster;
        trail(dragon, anatomy, &places, &aim, faster, whirl.clamp_length_max(1.5 / (pace * pace)), dt);
        for i in SPINE..BACK {
            self.swaying[i] = (sways[i] - self.sways[i]) / dt;
            dragon.angles[i] += sways[i];
            dragon.rates[i] += self.swaying[i];
        }
        self.sways = sways;
        dragon.bite(anatomy, dt);
        if let Some(sip) = &goal.sip {
            dragon.laps(anatomy, sip, dt);
        }
    }
}

impl Dragon {
    /// Goes on for one tick on the ground with key poses.
    pub(crate) fn tread(&mut self, anatomy: &Anatomy, poses: &Poses, around: &impl Around, goal: &Goal) {
        let dt = TICK as f32;
        self.soar = None;
        let moment = self.look_around(anatomy, around);
        if moment.swims(anatomy) && self.legs.leap == 0.0 {
            self.change(Mode::Water);
            self.step_with(anatomy, around, goal, poses.lasts());
            return;
        }
        self.since += dt;
        self.hit = 0.0;
        (self.touch, self.crash) = (Touch::default(), Crash::default());
        let mut tread = self.tread.take().unwrap_or_else(|| Box::new(Tread::new(self, anatomy)));
        let whirl = self.shaken(anatomy, dt);
        tread.settle.jolt(self, 0.6 * whirl, anatomy.pace);
        let manner = poses.manner(anatomy.growth);
        self.crouch(anatomy, goal, dt);
        let under = tread.under(self, anatomy, around);
        tread.go(&poses.feel, self, anatomy, &manner, &under, goal, dt);
        tread.stop(&poses.feel, self, anatomy, &moment, around, dt);
        tread.show(self, anatomy, poses, &moment, goal, dt);
        let moved = self.velocity * dt;
        self.position += moved.as_dvec3();
        // Who stands on its feet lifts neck, head and tail out of the way.
        let (_, blow) = self.knock(anatomy, poses, &moment, moved, 2);
        if let Some(Blow { at, out, .. }) = blow {
            let out = Vec3::from(out);
            self.touch = Touch { at: at.into(), out, slides: self.velocity - out * self.velocity.dot(out) };
        }

        let places = self.places(anatomy);
        let away = self.legs.leap > LEAP * anatomy.pace;
        let high = (self.position.y - under.height) as f32;
        if away {
            self.legs.push_off(anatomy, &places, self.position);
        } else {
            let way = Way { go: self.velocity.with_y(0.0), turn: tread.turns };
            let before = [0, 1].map(|leg| self.legs.feet[leg]);
            self.legs.tread(anatomy, &manner, &places, self.position, &way, &|p: DVec3| around.floor(p), dt);
            self.slashes(anatomy, &places, &before, dt);
        }
        let pushed = away && (high > anatomy.stand * 1.22 || self.legs.leap > (LEAP + 0.9) * anatomy.pace);
        // Nobody lets itself fall: the wings open when there is nothing left to stand on.
        let falls = high > anatomy.stand * 1.5 || (self.legs.planted() == 0 && self.velocity.y < -2.0 * unit(anatomy));
        if pushed || (falls && self.since > 0.5 * anatomy.pace) {
            self.legs.release();
            self.legs.leap = 0.0;
            self.beat = 0.0;
            self.change(Mode::Air);
        }
        self.tire_with(goal, poses.lasts(), dt);
        if self.mode == Mode::Ground {
            self.tread = Some(tread);
        }
    }

    /// Gets ready for a leap. Whoever runs leaps from its hind feet, without a stop.
    fn crouch(&mut self, anatomy: &Anatomy, goal: &Goal, dt: f32) {
        let pace = anatomy.pace;
        let legs = &mut self.legs;
        let runs = smoothstep(1.4, 2.6, self.velocity.with_y(0.0).length() / unit(anatomy));
        if goal.leap || legs.leap > 0.0 {
            let ready = runs > 0.5 && legs.leap > 0.35 * LEAP * pace && (0.0..0.25).contains(&legs.phase);
            legs.leap = if ready { legs.leap.max(LEAP * pace) } else { legs.leap } + dt;
        }
        let crouch = if legs.leap > LEAP * pace { 0.35 } else { f32::from(legs.leap > 0.0) * lerp(1.0, 0.45, runs) };
        legs.crouch += (crouch - legs.crouch) * (1.0 - (-3.4 * dt / pace).exp());
    }
}

const _: () = assert!(PELVIS == 0 && CHEST == SPINE + 2);

#[cfg(test)]
mod tests {
    use dragon_core::glam::Vec3A;

    use super::*;

    /// More than 0 is up, to the right, and down on the right.
    #[test]
    fn joints_turn_the_way_the_steps_expect() {
        let anatomy = Anatomy::new(1000.0);
        let ahead = |joint: usize, body: usize| {
            let mut dragon = Dragon::standing(&anatomy, DVec3::ZERO, Vec3::NEG_Z);
            dragon.angles[joint] = 0.3;
            dragon.places(&anatomy).turn[body]
        };
        assert!((ahead(SPINE, CHEST) * Vec3A::NEG_Z).y > 0.2);
        assert!((ahead(SPINE + 1, CHEST) * Vec3A::NEG_Z).x > 0.2);
        assert!((ahead(SPINE + 2, CHEST) * Vec3A::X).y < -0.2);
        assert!((ahead(TAIL, TAIL + 1) * Vec3A::Z).y > 0.2);
        assert!((ahead(TAIL + 1, TAIL + 1) * Vec3A::Z).x > 0.2);
    }
}
