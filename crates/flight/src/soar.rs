//! Flight on key poses.
//!
//! The path comes first, and it is simple: the dragon gets the velocity that the player wants, as quickly as
//! something of its size can without looking weightless. Fast, it flies along a path, leans into turns and
//! keeps the speed of a dive for a while. Slow, it stands in the air on its beating wings, and moves to all
//! sides. It needs both wings for that, and drops while one has no room to beat. There is no lift and no drag.
//! What it looks like follows from the path: key poses are blended by what it does, and neck, tail and wingtips
//! come after like weights on springs.
//!
//! The other way to fly is [`Dragon::step`], where trained reflexes hold the body up with its wings.
//! Both change the same dragon, so it can go from one to the other in the middle of a wingbeat.
//!
//! Accelerations are in units of gravity here, speeds in those of [`unit`], and times in those of the
//! pace of the dragon. In these numbers dragons of all sizes are the same, but for their
//! [`crate::poses::Manner`].

use defs::{Dodging, FlightFeel};
use dragon_core::glam::{Mat3, Quat, Vec3, Vec3A};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::alight::{Alight, RUNS};
use crate::anatomy::{ARM, Anatomy, BODIES, CHEST, GRAVITY, HAND, HEAD, NECK, PELVIS, SPINE, TAIL, WING};
use crate::crash::{Blow, Touch, bounced};
use crate::dodge::{Dodge, FRESH};
use crate::dragon::{Around, CALM, Dragon, Goal, Mode, Moment, STEADY, WILLS, will};
use crate::helm::rise;
use crate::pilot::unit;
use crate::poses::{Key, Poses};
use crate::room::Room;
use crate::tree::Places;

const TAU: f32 = std::f32::consts::TAU;

/// The steepest way down that an opponent looks at, in radians. The steepest that it flies is in the ontology.
// fixed: what an opponent's eyes look at, and not how anyone flies
pub(crate) const NADIR: f32 = 1.4;
/// How fast neck and tail lag behind when it throws itself aside, in units.
const WHIPS: f32 = 2.2; // fixed: only for the eye

/// How much of the strength for fast dives its wings have at a speed in units.
fn swift(feel: &FlightFeel, speed: f32) -> f32 {
    smoothstep(feel.swift_from, feel.swift_fully, speed)
}

/// How hard its path can bend at a speed.
pub(crate) fn bends(feel: &FlightFeel, speed: f32) -> f32 {
    (feel.bends_by_speed * speed).min(lerp(feel.turns_hard, feel.pulls_out, swift(feel, speed)))
}

/// What moves a dragon while it flies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    /// A path through the air, and key poses that fit to it.
    #[default]
    Poses,
    /// Muscles, led by trained reflexes. Its wings are all that keeps it up.
    Reflexes,
}

/// Radians between the arms of the model at rest and the horizon.
pub const RAISED: f32 = 0.4226; // fixed: the shape of the model
/// When in a beat the push is the strongest, and when it decides whether to beat again.
const STRONGEST: f32 = 0.22; // fixed: how a wingbeat looks
const DECIDES: f32 = 0.47; // fixed: how a wingbeat looks

/// A value that follows another one like a weight on a spring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Spring {
    pub at: f32,
    pub speed: f32,
}

impl Spring {
    pub fn still(at: f32) -> Self {
        Self { at, speed: 0.0 }
    }

    /// `quick` is in radians per second. Less than 1 of `calm` lets it swing. No step is too long.
    pub fn follow(&mut self, aim: f32, quick: f32, calm: f32, dt: f32) -> f32 {
        let k = quick * quick * dt;
        self.speed = (self.speed + k * (aim - self.at)) / (1.0 + 2.0 * calm * quick * dt + k * dt);
        self.at += self.speed * dt;
        self.at
    }
}

/// The turn of a body that follows its path. At the start, and when a wall throws it back, the path has
/// another way than the body. The body keeps its turn then, and comes around in its own time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Settle {
    /// How far the body still is from where it should be turned.
    off: [Spring; 3],
    fresh: bool,
}

impl Default for Settle {
    fn default() -> Self {
        Self { off: [Spring::default(); 3], fresh: true }
    }
}

impl Settle {
    /// A blow turns the body away from where it should be. It comes back by itself.
    // fixed: how the body looks while it comes back to its path
    pub fn jolt(&mut self, dragon: &mut Dragon, spin: Vec3, pace: f32) {
        if self.fresh {
            dragon.spin += spin;
            return;
        }
        let most = 3.0 / pace;
        for (off, spin) in self.off.iter_mut().zip(spin.to_array()) {
            off.speed = (off.speed + spin).clamp(-most, most);
        }
    }

    /// Turns the body for one tick. Gives how its spin changes, in radians per second squared.
    // fixed: how the body looks while it comes back to its path
    pub fn turn(&mut self, dragon: &mut Dragon, aim: Quat, quick: f32, pace: f32, dt: f32) -> Vec3 {
        let between = |from: Quat, to: Quat| {
            let turn = to * from.inverse();
            (if turn.w < 0.0 { -turn } else { turn }).to_scaled_axis()
        };
        let settle = |off: &mut [Spring; 3]| {
            let off = Vec3::from_array(std::array::from_fn(|i| off[i].follow(0.0, quick / pace, 1.0, dt)));
            (Quat::from_scaled_axis(off) * aim).normalize()
        };
        let mut turn = settle(&mut self.off);
        if self.fresh || between(dragon.turn, turn).length() > 4.0 / pace * dt {
            let (off, spin) = (between(aim, dragon.turn).to_array(), dragon.spin.clamp_length_max(2.0 / pace).to_array());
            self.off = std::array::from_fn(|i| Spring { at: off[i], speed: spin[i] });
            self.fresh = false;
            turn = settle(&mut self.off);
        }
        let spin = between(dragon.turn, turn) / dt;
        let whirl = (spin - dragon.spin) / dt;
        (dragon.turn, dragon.spin) = (turn, spin);
        whirl
    }
}

/// What the wings remember from tick to tick: how far each elbow is open, and how fast each hand opens.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Wings {
    elbow: [Spring; 2],
    fingers: [f32; 2],
}

impl Wings {
    pub fn new(dragon: &Dragon) -> Self {
        Self { elbow: dragon.elbow.map(Spring::still), fingers: [0.0; 2] }
    }

    /// Moves both wings towards their poses.
    // fixed: how the joints of the wings look
    pub fn follow(&mut self, dragon: &mut Dragon, keys: &[Key; 2], pace: f32, dt: f32) {
        for (side, key) in keys.iter().enumerate() {
            let wing = WING[side];
            let mut joint = |i: usize, aim: f32, quick: f32, calm: f32| {
                let mut spring = Spring { at: dragon.angles[i], speed: dragon.rates[i] };
                spring.follow(aim, quick / pace, calm, dt);
                (dragon.angles[i], dragon.rates[i]) = (spring.at, spring.speed);
            };
            joint(wing, key.up.to_radians() - RAISED, 9.0, 0.85);
            joint(wing + 1, key.back.to_radians(), 7.0, 0.85);
            joint(wing + ARM, key.pitch.to_radians(), 8.0, 0.9);
            // The hand is light and soft, so it comes a little late.
            joint(wing + HAND, key.hand.to_radians(), 6.0, 0.6);
            dragon.elbow[side] = self.elbow[side].follow(key.elbow, 7.0 / pace, 0.9, dt).clamp(0.0, 1.0);
            let mut open = Spring { at: dragon.open[side], speed: self.fingers[side] };
            dragon.open[side] = open.follow(key.open, 6.0 / pace, 0.9, dt).clamp(0.0, 1.0);
            self.fingers[side] = open.speed;
            // `twist` takes this away again.
            let tip = key.tip.to_radians() + 0.03;
            dragon.give[side] += (tip - dragon.give[side]) * (1.0 - (-6.0 * dt / pace).exp());
        }
    }
}

/// What flight on key poses remembers from tick to tick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Soar {
    /// How its velocity changes, without the pull of the earth.
    push: Vec3,
    /// The level way that it faces, and radians per second that it turns to the left while it stands in the air.
    face: Vec3,
    yaws: f32,
    /// Radians that it leans to the right, and those that it wants to.
    bank: Spring,
    lean: f32,
    /// What the wings carry, in weights.
    pull: Spring,
    /// Radians of the nose above the path.
    nose: Spring,
    settle: Settle,
    /// How fast the body rises and falls with the wingbeat. It is a part of the velocity.
    heave: Vec3,
    /// How fast it sinks in a dip towards its prey. That is a part of its velocity too, and not of its path.
    sinks: f32,
    /// Radians per second that the path turns to the left.
    turns: f32,
    /// Whether the wings beat, how much of the beat shows, and how strong it is.
    beats: bool,
    beating: Spring,
    strength: Spring,
    /// Beats since the last glide, and seconds that this glide lasts.
    count: u32,
    rest: f32,
    /// How much of these poses shows, and how much the wings steer into a turn.
    dive: Spring,
    stoop: Spring,
    brake: Spring,
    hover: Spring,
    steers: Spring,
    /// Away from the rock that it touched a moment ago. This fades from a length of 1. And the side on
    /// which it gets around it, 1 or -1.
    wall: Vec3,
    around: f32,
    /// Out of what it touched a moment ago. This fades too.
    leans_on: Vec3,
    wings: Wings,
    /// What the land beside it leaves to its wings.
    room: Room,
    /// A dodge that it is in, how fast that throws it, which is a part of its velocity and not of its path, and how it
    /// turns the body against that.
    dodge: Option<Dodge>,
    dashes: Vec3,
    twist: Quat,
}

/// What moves the body in one tick.
struct Path {
    /// Which way its trunk points, and out of its back.
    ahead: Vec3,
    up: Vec3,
    /// Through the air, in units.
    speed: f32,
    /// Radians that it tips its nose down to get ahead while it stands in the air.
    tips: f32,
    /// How it gets faster, in metres per second squared.
    faster: Vec3,
}

impl Soar {
    // fixed: guards for how it begins, and how its wings look then
    fn new(dragon: &Dragon, anatomy: &Anatomy) -> Self {
        let lean = -(dragon.turn * Vec3::X).y.clamp(-1.0, 1.0).asin();
        // Whoever leaps from the ground has its wings up, and goes on with a stroke.
        let ready = dragon.angles[WING[0]].min(dragon.angles[WING[1]]) + RAISED > 0.5;
        let most = 3.0 / anatomy.pace;
        Self {
            push: Vec3::ZERO,
            face: dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z),
            yaws: 0.0,
            bank: Spring { at: lean, speed: dragon.spin.dot(dragon.ahead()).clamp(-most, most) },
            lean,
            pull: Spring::still(dragon.load.clamp(0.3, 1.5)),
            nose: Spring::default(),
            settle: Settle::default(),
            heave: Vec3::ZERO,
            sinks: 0.0,
            turns: 0.0,
            beats: ready,
            beating: Spring::still(f32::from(ready)),
            strength: Spring::still(1.0),
            count: 0,
            rest: 0.0,
            dive: Spring::default(),
            stoop: Spring::default(),
            brake: Spring::default(),
            hover: Spring::default(),
            steers: Spring::default(),
            wall: Vec3::ZERO,
            around: 1.0,
            leans_on: Vec3::ZERO,
            wings: Wings::new(dragon),
            room: Room::default(),
            dodge: None,
            dashes: Vec3::ZERO,
            twist: Quat::IDENTITY,
        }
    }

    /// Moves the dragon along its path for one tick. `holds` says how well each wing can beat, from 0 to 1.
    #[expect(clippy::too_many_arguments)]
    fn fly(
        &mut self,
        dragon: &mut Dragon,
        anatomy: &Anatomy,
        poses: &Poses,
        goal: &Goal,
        alight: &Alight,
        holds: [f32; 2],
        dt: f32,
    ) -> Path {
        let (feel, steering, stamina) = (&poses.feel, &poses.steering, &poses.stamina);
        let (unit, pace) = (unit(anatomy), anatomy.pace);
        let ease = |quick: f32| 1.0 - (-quick * dt / pace).exp();
        let manner = poses.manner(anatomy.growth);
        let mut core = dragon.velocity - self.heave + Vec3::Y * self.sinks - self.dashes;
        let now = core / unit;
        let speed = now.length();
        let mut wish = goal.go / unit;
        self.wall *= 1.0 - ease(steering.rock_fades);
        if goal.land
            && let Some(out) = self.wall.try_normalize()
        {
            // Whoever wants to land gets away from a rock and around it.
            let along = out.cross(Vec3::Y) * self.around;
            wish += (out * (steering.rock_away + (-wish.dot(out)).max(0.0)) + along * steering.rock_around) * self.wall.length();
        }
        let mut sits = 0.0;
        if alight.on && !goal.land {
            // Nobody gets into the ground, and nobody gets faster there. Whoever stays for a while wants to walk.
            let into = wish.dot(alight.up);
            sits = if alight.stays { smoothstep(steering.sits_from, steering.sits_fully, self.leans_on.length()) } else { 0.0 };
            wish = (wish - alight.up * into.min(0.0)).clamp_length_max(feel.level_speed.max(speed));
        }
        self.leans_on *= 1.0 - ease(steering.touch_fades);
        // fixed: what is left of a touch then is nothing, and has no direction
        if !goal.land && self.leans_on.length() > 0.1 {
            // Nobody gets through the land. Whoever presses against it goes along it, and not fast.
            let out = self.leans_on.normalize();
            let into = -wish.dot(out).min(0.0);
            let much = wish.length().max(0.1); // fixed: no wish at all doesn't divide by zero
            let presses = smoothstep(steering.presses_from, steering.presses_fully, into / much) * self.leans_on.length();
            let presses = presses.max(sits);
            wish = (wish + out * into * self.leans_on.length()) * lerp(1.0, feel.squeezed, presses);
        }
        // It also stands in the air when it goes straight up or down, but not when it dives.
        let wants = smoothstep(steering.flies_off_from, steering.flies_off_fully, wish.length());
        let facing = self.face;
        // Whoever only goes back doesn't turn there.
        let level = now.with_y(0.0).length();
        let level = lerp(now.dot(facing).max(0.0), level, smoothstep(steering.slip_flies_from, steering.slip_flies_fully, level));
        let plunges = (now.y.abs() - steering.plunge_flies).max(0.0);
        let flies = smoothstep(feel.hangs_below, feel.flies_above, lerp(level.hypot(plunges), speed, wants));

        // While it stands, it looks where the player does, or where it wants to fly.
        let there = wish.with_y(0.0);
        let look = goal.look.with_y(0.0).normalize_or(facing);
        let asks = goal.go.with_y(0.0) / unit;
        let turning = there.length() > steering.turns_past * feel.drift_speed
            || (asks.length() > steering.asks_past && asks.dot(look) > -steering.asks_behind * asks.length());
        let to = if turning { there.normalize_or(facing) } else { look };
        let off = facing.cross(to).y.atan2(facing.dot(to));
        let spins = (steering.spins_in * off).clamp(-feel.spins, feel.spins) * lerp(1.0, manner.rolls, steering.young_spin) / pace;
        self.yaws += (lerp(spins, self.turns, flies) - self.yaws) * ease(steering.spins_answer);
        let face = Quat::from_rotation_y(self.yaws * dt) * facing;
        // What it has of speed comes around with it.
        let carried = (1.0 - flies) * smoothstep(0.0, steering.carries_fully, now.dot(facing));
        core = Quat::from_rotation_y(self.yaws * dt * carried) * core;
        let now = core / unit;
        // Nobody flies off before it looks there.
        let faces = smoothstep(steering.faces_from, steering.faces_fully, facing.dot(to));
        let looks = lerp(feel.drift_speed, there.length().max(feel.drift_speed), faces);
        // It never slides to the side: it turns there, and flies ahead meanwhile. Only on its way down between rocks it does.
        let creeps = steering.creeps * there.length() * smoothstep(steering.creeps_from, steering.creeps_fully, facing.dot(to));
        let along = there.dot(facing).max(if turning { creeps } else { -feel.drift_speed });
        let aside = if goal.land { (there - facing * there.dot(facing)) * self.wall.length() } else { Vec3::ZERO };
        let drifts = (facing * along + aside).clamp_length_max(looks) - now.with_y(0.0);
        let slides = drifts - facing * drifts.dot(facing);
        let drifts = drifts * steering.drifts_in + slides * steering.slides_off;
        let hangs = drifts.clamp_length_max(lerp(feel.pushes, steering.hover_brakes * feel.brakes_hard, goal.slow))
            + Vec3::Y * (steering.rises_in * (wish.y - now.y)).clamp(-feel.falls_hard, feel.rises_hard);
        // One wing alone can't hold it up there, and the key for up doesn't change that. Whoever flies off gets away, and
        // whoever lands goes down anyway.
        let stays = if goal.land { 0.0 } else { smoothstep(feel.drift_speed, steering.stays_fully * feel.drift_speed, asks.length()) };
        let slips = stays * (1.0 - holds[0].min(holds[1]));
        let drops = (steering.slumps_in * (-feel.slumps_speed - now.y)).clamp(-feel.slips_hard, feel.rises_hard);
        let hangs = hangs.with_y(lerp(hangs.y, hangs.y.min(drops), slips));
        let slips = slips * (1.0 - flies);

        // While it flies, it turns its path towards where it wants to go.
        let ahead = now.normalize_or(facing);
        let straight = ahead.with_y(0.0).normalize_or(facing);
        let left = Vec3::Y.cross(straight);
        let up = ahead.cross(left);
        // fixed: straight up or down doesn't divide by zero
        let (sin, cos) = (ahead.y, ahead.with_y(0.0).length().max(0.05));
        let to = wish.normalize_or(straight);
        let flat = to.with_y(0.0).normalize_or(straight);
        let turn = straight.cross(flat).y.atan2(straight.dot(flat));
        // fixed: straight up and down have no side to turn to
        let slope = to.y.clamp(-0.99, 0.99).asin();
        let late = wish.length() - speed;
        // The earth helps on the way down.
        let along = (steering.hurries * late).clamp(-feel.brakes_hard, (feel.pushes - steering.fall_helps * sin).max(-feel.brakes_hard));
        // Into a dive it throws itself, and out of a fast one it pulls at once.
        let dives = if goal.land {
            0.0
        } else {
            smoothstep(-steering.throws_from, -steering.throws_fully, slope)
                * smoothstep(steering.throws_speed_from, steering.throws_speed_fully, speed)
        };
        // Whoever is about to take something from the ground pays attention.
        let urgent = swift(feel, speed).max(dives).max(goal.low);
        let most = bends(feel, speed);
        let off = slope - sin.clamp(-1.0, 1.0).asin();
        let down = lerp(feel.drops_down, feel.throws_down, dives.max(steering.low_throws * goal.low));
        let climbs = (lerp(steering.climbs_in, steering.climbs_in_urgently, urgent) * off * speed).clamp(-down, most);
        // A turn gets what a pull-out leaves of its strength.
        let spare = (most * most - climbs * climbs).max(0.0).sqrt();
        let side = (steering.turns_in * speed * cos * turn).clamp(-spare, spare);

        let aim = hangs.lerp(ahead * along + left * side + up * climbs, flies);
        // After a hard hit its wings don't find the air at once, and it drops.
        let aim = aim.lerp(Vec3::NEG_Y * feel.falters, dragon.crash.daze);
        self.push += (aim - self.push) * ease(lerp(steering.answers, steering.answers_urgently, urgent));
        core += self.push * (GRAVITY * dt);
        // What bends its path comes around with it, or it would push it ahead in a turn.
        let turned = Quat::from_rotation_arc(ahead, core.normalize_or(ahead));
        self.push = Quat::IDENTITY.lerp(turned, flies) * self.push;
        self.turns = self.push.dot(left) / (speed.max(1.0) * cos * pace) * flies;

        // First it leans over, and the push carries it around a moment later. Down and around at once it rolls
        // onto its side and beyond.
        let rolls = steering.rolls_over * dives * smoothstep(steering.rolls_from, steering.rolls_fully, side.abs());
        let over = (climbs + cos).max(steering.stays_upright - rolls);
        let steepest = lerp(feel.leans_most, feel.banks_most, swift(feel, speed));
        let leans = (-side).atan2(over).clamp(-steepest, steepest);
        // On the spot it leans a little into its turn.
        let sways = -steering.sways_along * hangs.dot(Vec3::Y.cross(face)) - steering.spin_leans * self.yaws * pace;
        // The wing that still beats lifts its own side.
        let leans = self.room.leans(lerp(sways, leans, flies)) + feel.topples * (holds[1] - holds[0]) * slips;
        self.lean += (leans - self.lean) * ease(steering.leans_in * manner.rolls);
        let quick = steering.banks_in * manner.rolls * lerp(1.0, steering.banks_urgently, urgent) / pace;
        let bank = self.bank.follow(self.lean, quick, steering.banks_calm, dt);
        self.face = face.lerp(straight, flies * ease(steering.faces_path)).normalize_or(face);
        let ahead = face.lerp(ahead, flies).normalize_or(face);
        let left = Vec3::Y.cross(ahead.with_y(0.0).normalize_or(face));
        let up = ahead.cross(left) * bank.cos() - left * bank.sin();
        let carries = (self.push + Vec3::Y).dot(up);
        // fixed: how its wings show what they carry
        let pull = self.pull.follow(carries, lerp(3.0, 6.0, urgent) / pace, 0.9, dt);

        // How much its wings have to do. Whoever sinks, or is faster than it wants to be, only glides.
        let hard = ((goal.effort - STEADY) / (1.0 - STEADY)).clamp(0.0, 1.0) * smoothstep(0.0, feel.weakens_below, dragon.reserve);
        let rises = lerp(now.y, wish.y, stamina.foresees_rise) / rise(feel, anatomy, 0.0);
        let flying = stamina.level_costs + stamina.speeding_costs * along + stamina.rise_costs * rises + stamina.burst_costs * hard;
        let starts = stamina.hang_drift_costs * drifts.length().min(1.0);
        let hanging = (stamina.hang_costs + stamina.hang_rise_costs * rises + starts).max(stamina.hang_least_costs);
        let works = lerp(hanging, flying, flies).clamp(0.0, 1.0) * smoothstep(0.0, STEADY, goal.effort);
        // fixed: how deep its wingbeats look
        let deep = lerp(0.6 + 0.6 * rises, smoothstep(0.2, 0.9, rises), flies).clamp(0.0, 1.0);
        // Whoever slips off the air beats as hard as it can.
        let (works, deep) = (lerp(works, 1.0, slips), lerp(deep, 1.0, slips));
        // Whoever has landed too fast throws its wings against the air.
        let (works, deep) = (works.max(alight.beats), deep.max(alight.beats));
        let tempo = self.beat(dragon, anatomy, poses, works, deep, dt);
        // Only whoever hurries gets tired.
        let effort = STEADY * works + (1.0 - STEADY) * hard * (stamina.sprint_tires * works).min(1.0);
        dragon.power += (effort - dragon.power) * ease(stamina.power_follows);

        // The body rises on the strokes of its wings.
        let round = TAU * tempo;
        let high = poses.heaves * manner.heaves * anatomy.size * self.strength.at * self.beating.at;
        let when = TAU * (dragon.beat / TAU - STRONGEST);
        let before = self.heave;
        // fixed: how far the body bobs with its wings
        let high = high * lerp(0.4, 1.0, smoothstep(4.0, 9.0, dragon.above * anatomy.span / anatomy.size));
        let high =
            high * (1.0 - self.leans_on.dot(alight.up).clamp(0.0, 1.0)) * (1.0 - self.dodging(Dodge::holds, &poses.dodging, anatomy));
        self.heave = up * (high * round * when.sin());
        let sank = std::mem::replace(&mut self.sinks, dragon.grasp.sinks(anatomy));
        self.dashes = self.dodge.map_or(Vec3::ZERO, |dodge| dodge.speed(&poses.dodging, anatomy));
        dragon.velocity = core + self.heave - Vec3::Y * self.sinks + self.dashes;
        let [tucks, flares] = [Dodge::tucks, Dodge::flares].map(|of| self.dodging(of, &poses.dodging, anatomy));
        // fixed: how its wings show what they carry
        dragon.load = (pull * (1.0 + 0.9 * self.beating.at * self.strength.at * when.cos())).max(0.0) * (1.0 - 0.8 * tucks) + 1.1 * flares;

        // Which poses fit.
        // Wings begin to close when it wants to go down, and close all the way in a steep fall. Whoever is in a
        // hurry closes them earlier. They open at once to pull out.
        // fixed: which pose shows
        let down = smoothstep(0.25, 0.70, -slope) * smoothstep(5.0, 8.0, speed) * (1.0 - self.beating.at.clamp(0.0, 1.0));
        // fixed: which pose shows
        let diving = down.max(smoothstep(0.30, 0.80, -sin) * smoothstep(7.5, 11.0, speed));
        // fixed: which pose shows
        let [from, to] = if hard > 0.5 { [0.25, 0.55] } else { [0.45, 0.80] };
        // fixed: which pose shows
        let falling = smoothstep(from, to, (-sin).min(-slope)) * smoothstep(8.5, 12.0, speed);
        // fixed: which pose shows
        let quiet = smoothstep(1.9, 1.2, pull.max(climbs + cos)) * smoothstep(-0.8, -0.3, along) * flies;
        for (spring, aim) in [(&mut self.dive, diving * quiet), (&mut self.stoop, falling * quiet)] {
            // fixed: how quickly a pose shows
            spring.follow(aim, if aim > spring.at { 1.8 } else { 4.5 } / pace, 1.0, dt);
        }
        // fixed: which pose shows
        let flares = if goal.land { smoothstep(1.3, 0.6, dragon.above) } else { 0.0 };
        // fixed: which pose shows
        let braking = (smoothstep(-0.35, -1.3, along) * flies).max(flares).max(alight.skids).max(alight.beats);
        // fixed: how quickly a pose shows
        self.brake.follow(braking, 1.8 / pace, 1.0, dt);
        // fixed: how quickly a pose shows
        self.hover.follow(1.0 - flies, 1.6 / pace, 1.0, dt);
        // fixed: how quickly a pose shows
        self.steers.follow(((self.lean - bank) * 1.6).clamp(-1.0, 1.0), 4.0 / pace, 0.9, dt);

        // fixed: how far its nose tips
        let tips = 0.35 * hangs.dot(face) * (1.0 - flies);
        // In a dip the nose goes along with it.
        // fixed: how far its nose dips, and a guard for the slow
        let dips = Quat::from_axis_angle(ahead.cross(up).normalize_or(Vec3::X), -(self.sinks / (speed.max(4.0) * unit)).atan() * flies);
        let faster = self.push * GRAVITY + (self.heave - before - Vec3::Y * (self.sinks - sank)) / dt;
        let (mut ahead, mut up) = (dips * ahead, dips * up);
        if alight.flares > 0.0 {
            // Its nose comes up before its feet touch the ground.
            let level = Quat::IDENTITY.slerp(Quat::from_rotation_arc(ahead, alight.along(ahead)), alight.flares);
            (ahead, up) = (level * ahead, level * up);
        }
        Path { ahead, up, speed, tips, faster }
    }

    /// Goes on with the wingbeat, and gives its tempo. It always ends a stroke that it began. `works` is how much
    /// it has to do, from 0 to 1, and `deep` how much of that is to go up or to stay in one place.
    // fixed: how a wingbeat looks
    fn beat(&mut self, dragon: &mut Dragon, anatomy: &Anatomy, poses: &Poses, works: f32, deep: f32, dt: f32) -> f32 {
        // Whoever has little to do glides in between.
        let share = (works / 0.5).clamp(0.5, 1.0);
        let wants = works > 0.08;
        let hard = (works / share).clamp(0.0, 1.0);
        // It climbs with deep beats, and the first one is already strong.
        let deep = if wants { deep } else { 0.0 };
        // No two beats are quite the same.
        let differs = ((self.count as f32 * 2.4).sin() + (self.count as f32 * 0.7 + 1.0).sin()) * 0.03;
        let quick = lerp(1.2, 3.0, deep) / anatomy.pace;
        self.strength.follow((0.46 + 0.66 * hard + 0.30 * deep) * (1.0 + differs), quick, 1.0, dt);
        let tempo = anatomy.beat * poses.manner(anatomy.growth).beats * (0.86 + 0.34 * self.strength.at) * (1.0 - differs);
        let before = dragon.beat / TAU;
        let mut at = before + tempo * dt;
        if self.beats && before < DECIDES && at >= DECIDES {
            self.count += 1;
            if !wants || (share < 0.98 && self.count % 7 >= 3 && self.count.is_multiple_of(2)) {
                self.beats = false;
                self.rest = if wants { 3.0 * (1.0 / share - 1.0) / tempo } else { 0.0 };
            }
        }
        if !self.beats {
            self.rest -= dt;
            if self.beating.at < 0.004 {
                at = poses.passes;
            }
            if wants && (self.rest <= 0.0 || share > 0.98) && self.beating.at < 0.3 {
                self.beats = true;
            }
        }
        dragon.beat = at.rem_euclid(1.0) * TAU;
        let quick = TAU * tempo * if self.beats { 1.5 } else { 1.0 };
        self.beating.follow(f32::from(self.beats), quick, 1.0, dt);
        tempo
    }

    /// How much of something a dodge does right now, or nothing if it is in none.
    fn dodging(&self, of: fn(&Dodge, &Dodging, &Anatomy) -> f32, rules: &Dodging, anatomy: &Anatomy) -> f32 {
        self.dodge.map_or(0.0, |dodge| of(&dodge, rules, anatomy))
    }

    /// Goes on with a dodge. The body goes back to the turn that it has without it, until [`Self::show`] turns it again.
    fn dodges(&mut self, dragon: &mut Dragon, rules: &Dodging, anatomy: &Anatomy, dt: f32) {
        dragon.turn = (dragon.turn * self.twist.inverse()).normalize();
        let Some(dodge) = &mut self.dodge else { return };
        let (left, catches) = dodge.pass(rules, anatomy, dt);
        if catches {
            // The wings open for a stroke, and not for the rest of an old one.
            (self.beats, self.rest, dragon.beat) = (true, 0.0, FRESH * TAU);
            self.strength.at = self.strength.at.max(1.0);
        }
        if !left {
            self.dodge = None;
        }
    }

    /// Turns the body over in a dodge.
    fn twists(&mut self, dragon: &mut Dragon, rules: &Dodging, anatomy: &Anatomy, dt: f32) {
        let twist = self.dodge.map_or(Quat::IDENTITY, |dodge| dodge.twist(rules, anatomy));
        let more = twist * std::mem::replace(&mut self.twist, twist).inverse();
        let more = if more.w < 0.0 { -more } else { more };
        dragon.spin += dragon.turn * more.to_scaled_axis() / dt;
        dragon.turn = (dragon.turn * twist).normalize();
    }

    /// How hard its wings push right now, from 0 to 1. Only the stroke down does.
    fn strokes(&self, dragon: &Dragon) -> f32 {
        let now = (dragon.beat - TAU * STRONGEST).cos().max(0.0);
        (now * self.strength.at * self.beating.at).clamp(0.0, 1.0)
    }

    /// The pose of one wing, where `side` is 0 for the right one.
    // fixed: how a wing looks
    #[expect(clippy::too_many_arguments)]
    fn wing(&self, anatomy: &Anatomy, side: usize, speed: f32, beat: f32, body: &Key, poses: &Poses, time: f32) -> Key {
        let right = if side == 0 { 1.0 } else { -1.0 };
        let glide = &poses.glide;
        let free = 1.0 - 0.6 * self.beating.at.clamp(0.0, 1.0);
        let beats = self.strength.at * self.beating.at * (1.0 - 0.8 * self.dive.at.clamp(0.0, 1.0));
        let mut key = body.add(glide, &poses.beating(beat), beats * (1.0 - self.dodging(Dodge::holds, &poses.dodging, anatomy)));
        // It steers into a turn with both wings, and then holds the inner one a little closer.
        let (steers, leans) = (self.steers.at * right * free, self.bank.at.sin() * right * free);
        key = key.add(glide, &poses.sinks, steers.max(0.0) + 0.35 * leans.max(0.0));
        key = key.add(glide, &poses.rises, (-steers).max(0.0) + 0.25 * (-leans).max(0.0));
        let open = (1.0 - self.dive.at).clamp(0.0, 1.0);
        let gives = self.pull.at - 1.0;
        key.up += poses.gives * if gives > 1.5 { 1.5 + 0.35 * (gives - 1.5) } else { gives } * open;
        // Nothing alive is ever quite still.
        let wave = |pace: f32, shift: f32| (time * pace + shift + 1.9 * side as f32).sin() * speed.min(8.0) / 8.0 * open;
        key.up += 0.9 * wave(0.61, 0.0) + 0.5 * wave(1.07, 2.0);
        key.pitch += 0.8 * wave(0.83, 1.0);
        key.hand += 1.1 * wave(0.71, 0.6);
        key.elbow = (key.elbow + 0.012 * wave(0.47, 3.0)).clamp(0.12 * open, 1.0);
        key.open = key.open.clamp(0.12 * open, 1.0);
        if let Some(dodge) = &self.dodge {
            dodge.bend(anatomy, poses, right, &mut key);
        }
        self.room.fit(side, &mut key);
        key
    }

    /// Turns the body along its path, and moves every joint towards its pose.
    // fixed: how the body looks
    fn show(&mut self, dragon: &mut Dragon, anatomy: &Anatomy, poses: &Poses, goal: &Goal, path: &Path, dt: f32) {
        let pace = anatomy.pace;
        let beat = dragon.beat / TAU;
        let body = (poses.glide)
            .mix(&poses.slow, smoothstep(6.4, 4.6, path.speed))
            .mix(&poses.fast, smoothstep(8.8, 13.0, path.speed))
            .mix(&poses.dive, self.dive.at.clamp(0.0, 1.0))
            .mix(&poses.stoop, self.stoop.at.clamp(0.0, 1.0))
            .mix(&poses.pull, smoothstep(1.8, 4.0, self.pull.at) * smoothstep(9.0, 12.0, path.speed))
            .mix(&poses.brake, self.brake.at.clamp(0.0, 1.0))
            .mix(&poses.hover, self.hover.at.clamp(0.0, 1.0));

        // The more the wings carry, the higher the nose, and each stroke rocks it a little.
        let rocks = 0.035 * self.beating.at * self.strength.at * (TAU * (beat - 0.34)).cos();
        let nose = (0.06 * (self.pull.at - 1.0)).clamp(-0.10, 0.20) - path.tips + body.nose.to_radians();
        let nose = self.nose.follow(nose, 2.0 / pace, 1.0, dt) + rocks + dragon.fight.rake.nose(pace, false);
        let right = path.ahead.cross(path.up).normalize_or(Vec3::X);
        // On its side, that would point the nose into the turn, and it would seem to slide out of it.
        let high = (Vec3::Y - path.ahead * path.ahead.y) * (1.0 - self.hover.at.clamp(0.0, 1.0));
        let tilt = Quat::from_scaled_axis((right - high * (0.75 * right.dot(high))) * nose);
        // Close to the ground, there is no room for wings that roll.
        let rolls = dragon.fight.rake.rolls(pace) * smoothstep(0.4, 1.0, dragon.above);
        let tilt = tilt * Quat::from_axis_angle(path.ahead, rolls);
        let aim = tilt * Quat::from_mat3(&Mat3::from_cols(right, right.cross(path.ahead), -path.ahead));
        let whirl = self.settle.turn(dragon, aim, 1.8, pace, dt);

        // Both wings beat down with a blow of the claws.
        let body = Key { up: body.up + dragon.fight.rake.flaps(pace), ..body };
        let keys = [0, 1].map(|side| self.wing(anatomy, side, path.speed, beat, &body, poses, dragon.since / pace));
        self.wings.follow(dragon, &keys, pace, dt);
        let ease = 1.0 - (-5.0 * dt / pace).exp();
        dragon.spread += (1.0 - dragon.spread) * ease;
        for i in 0..WILLS {
            // Whoever takes over from here finds a quiet glide.
            let aim = match i {
                will::STROKE | will::FEATHER | will::PLANE => 0.0,
                will::TAIL_UP => keys[0].tail.to_radians(),
                will::LEGS => keys[0].legs,
                _ => CALM[i],
            };
            dragon.will[i] += (aim - dragon.will[i]) * ease;
        }

        let places = dragon.places(anatomy);
        // Close to the ground the tail stays level behind it, however high the nose is.
        let low = smoothstep(7.0, 3.5, dragon.above * anatomy.span / anatomy.size)
            * smoothstep(3.0, 6.0, dragon.since / pace).max(f32::from(goal.land));
        let steep = (-places.turn[PELVIS].z_axis.y).clamp(-0.8, 0.8).asin();
        let up = &mut dragon.will[will::TAIL_UP];
        *up = lerp(*up, up.max(steep + 0.10), low);
        // It looks at what it is about to catch, or at whom it fights with.
        let goal = Goal { look: dragon.grasp.eyes.or(dragon.fight.eyes).unwrap_or(goal.look), ..*goal };
        let mut aim = dragon.posture(anatomy, &goal, &places, dt);
        // A long body follows its path like a snake: the chest is ahead in a turn, and the tail behind.
        let bends = (self.turns * pace * 1.6).clamp(-0.6, 0.6);
        for part in 0..4 {
            aim[TAIL + 2 * part + 1] = -bends * [0.30, 0.34, 0.34, 0.30][part];
        }
        // In a fall the air holds neck, body and tail in one line, like an arrow.
        let falls = self.stoop.at.clamp(0.0, 1.0);
        for i in 0..4 {
            aim[TAIL + 2 * i] = lerp(aim[TAIL + 2 * i], 0.0, falls);
            aim[TAIL + 2 * i + 1] *= 1.0 - 0.5 * falls;
        }
        // While it turns over in a dodge, the whole body is one line too, or the neck would swing around it.
        let tucks = self.dodging(Dodge::tucks, &poses.dodging, anatomy);
        for (i, straight) in [(NECK, -0.44), (NECK + 2, 0.12), (HEAD, 0.74)] {
            aim[i] = lerp(aim[i], straight, 0.8 * falls.max(tucks));
        }
        for i in (NECK + 1..WING[0]).step_by(2) {
            aim[i] *= 1.0 - 0.8 * tucks;
        }
        aim[HEAD] += 0.25 * self.dive.at.clamp(0.0, 1.0) * (1.0 - falls);
        dragon.grasp.nods(&mut aim);
        dragon.swings(anatomy, &mut aim);
        let faster = path.faster * (1.0 - 0.9 * self.dive.at.max(falls).clamp(0.0, 1.0));
        self.twists(dragon, &poses.dodging, anatomy, dt);
        let places = if self.dodge.is_some() { dragon.places(anatomy) } else { places };
        trail(dragon, anatomy, &places, &aim, faster, whirl, dt);
        dragon.bite(anatomy, dt);
    }
}

/// Moves back, neck and tail. The parts that hang far from the body lag behind when it turns or rises.
// fixed: how neck and tail look
pub(crate) fn trail(dragon: &mut Dragon, anatomy: &Anatomy, places: &Places, aim: &[f32; BODIES], faster: Vec3, whirl: Vec3, dt: f32) {
    let pace = anatomy.pace;
    let whirl = Vec3A::from(whirl).clamp_length_max(3.0 / (pace * pace));
    let faster = Vec3A::from(faster).clamp_length_max(2.0 * GRAVITY);
    for i in SPINE..WING[0] {
        let (quick, calm, lags) = match i {
            SPINE..NECK => (5.0, 0.9, 0.0),
            NECK..HEAD => (3.6, 0.8, 0.25),
            HEAD..TAIL => (5.0, 0.9, 0.0),
            _ => {
                let part = (i - TAIL) / 2;
                ([2.7, 2.3, 2.0, 1.7][part], 0.55, [0.7, 0.5, 0.4, 0.35][part])
            }
        };
        let axis = places.axis[i];
        // From this joint along the part that hangs on it, as long as what it has to carry along.
        let along = places.turn[i] * if i < TAIL { Vec3A::NEG_Z } else { Vec3A::Z };
        let long = anatomy.size * if i < TAIL { 1.6 } else { 2.4 };
        let kick = -(axis.dot(whirl) + axis.dot(along.cross(faster)) * 1.5 / long) * lags;
        let mut spring = Spring { at: dragon.angles[i], speed: dragon.rates[i] + kick * dt };
        spring.follow(aim[i], quick / pace, calm, dt);
        (dragon.angles[i], dragon.rates[i]) = (spring.at.clamp(-0.9, 0.9), spring.speed);
    }
}

impl Dragon {
    /// Radians that it leans into a turn, to the left.
    pub(crate) fn leans(&self) -> f32 {
        self.soar.as_ref().map_or(0.0, |soar| -soar.bank.at)
    }

    /// One hard beat of the wings throws it aside. Says no if it doesn't fly like this.
    // fixed: how hard neck and tail may swing, which is only for the eye
    pub(crate) fn dodges(&mut self, rules: &Dodging, anatomy: &Anatomy, way: Vec3) -> bool {
        let high = self.above * anatomy.span / anatomy.size;
        let Some(soar) = &mut self.soar else { return false };
        soar.dodge = Some(Dodge::new(rules, anatomy, self.turn, way, high));
        // Neck and tail are still where they were.
        self.whips(anatomy, &self.places(anatomy), way * (WHIPS * unit(anatomy)), 4.0);
        true
    }

    /// Learns how far the treetops are below it, here and where it is soon. Whoever lands comes down between them.
    // fixed: where its eyes look for trees, as in `look_around`. What it does about them is in the ontology
    fn treetops(&mut self, anatomy: &Anatomy, around: &impl Around) {
        let chest = self.position + self.places(anatomy).at[NECK].as_dvec3();
        for soon in [0.0, 1.5, 3.0] {
            let p = chest + (self.velocity.with_y(0.0) * soon * anatomy.pace).as_dvec3();
            let Some(top) = around.tree(p, 4.0 + 1.5 * anatomy.size) else { continue };
            self.clear = self.clear.min((p.y - top) as f32 / anatomy.span);
        }
    }

    /// Goes on for one tick with key poses in the air and on the ground. In the water its muscles move
    /// it, as in [`Self::step`].
    pub fn soar(&mut self, anatomy: &Anatomy, poses: &Poses, around: &impl Around, goal: &Goal) {
        match self.mode {
            Mode::Air if self.crash.tumbles() => return self.tumble(anatomy, poses, around, goal),
            Mode::Air => self.tread = None,
            Mode::Ground => return self.tread(anatomy, poses, around, goal),
            Mode::Water => return self.step_with(anatomy, around, goal, poses.lasts()),
        }
        let dt = TICK as f32;
        self.since += dt;
        self.hit = 0.0;
        self.touch = Touch::default();
        self.crash.pass(&poses.crashing, anatomy.pace, dt);
        let moment = self.look_around(anatomy, around);
        self.treetops(anatomy, around);
        let mut soar = self.soar.take().unwrap_or_else(|| Box::new(Soar::new(self, anatomy)));
        soar.dodges(self, &poses.dodging, anatomy, dt);
        let whirl = self.shaken(anatomy, dt);
        soar.settle.jolt(self, whirl, anatomy.pace);
        let low = if goal.land { poses.feel.stands_high } else { poses.feel.wing_room };
        let holds = soar.room.look(self, anatomy, around, soar.turns, soar.lean, low, dt);
        let mut alight = self.alights(anatomy, around, goal, soar.leans_on, poses.tumbles);
        let rested = soar.leans_on.length();
        let path = soar.fly(self, anatomy, poses, goal, &alight, holds, dt);
        let caught = self.catches_itself(anatomy, &mut alight, poses.tumbles, dt);
        if caught.is_some() {
            soar.leans_on = alight.up * alight.rests(anatomy, rested, dt);
            if alight.stays {
                // The legs have it now, so its wings don't pull it up any more.
                soar.push -= alight.up * soar.push.dot(alight.up).max(0.0);
            }
        }
        soar.show(self, anatomy, poses, goal, &path, dt);
        let moved = self.velocity * dt;
        self.position += moved.as_dvec3();
        // On a slope or between trees, neck and tail would push it away from where it settles down, so only its
        // body has to fit there.
        // fixed: which parts of its body can touch something when it lands
        let slow = self.velocity.with_y(0.0).length() < 3.0 * unit(anatomy);
        // fixed: which parts of its body can touch something when it lands
        let settles = goal.land && slow && self.above * anatomy.span < 14.0 * anatomy.size;
        let whirl = self.clips(anatomy, poses, around);
        soar.settle.jolt(self, whirl, anatomy.pace);
        let before = self.velocity;
        // Whoever has the feet on the ground lifts them out of the way.
        let count = if settles || alight.flares > 0.5 { 2 } else { anatomy.bumps.len() };
        let (wall, blow) = self.knock(anatomy, poses, &moment, moved, count);
        if wall != Vec3::ZERO {
            // fixed: what is left of a touch then is nothing
            if soar.wall.length() < 0.1 {
                // It takes the shorter side, and stays with it.
                soar.around = if goal.go.dot(wall.cross(Vec3::Y)) < 0.0 { -1.0 } else { 1.0 };
            }
            soar.wall = wall;
        }
        if let Some(blow) = blow {
            let Some(whirl) = self.struck(anatomy, poses, &blow, before) else { return };
            soar.settle.jolt(self, whirl, anatomy.pace);
            // What its wings did before is over.
            soar.push *= 1.0 - self.crash.daze;
            if let Some(dodge) = &mut soar.dodge {
                dodge.stops(blow.out.into());
                soar.dashes = dodge.speed(&poses.dodging, anatomy);
            }
            soar.leans_on = blow.out.into();
            if !goal.land {
                self.scrapes(&poses.crashing, blow.out.into(), dt);
            }
        }
        let places = self.places(anatomy);
        if let Some(falls) = caught {
            self.drapes(anatomy, &moment);
            let beat = soar.strokes(self);
            self.runs_out(anatomy, &poses.manner(anatomy.growth), around, &alight, [soar.leans_on.length(), beat], soar.turns, dt);
            self.touches_down(anatomy, &alight, falls, soar.leans_on.length(), poses.tumbles);
        } else {
            let fast = if goal.land { self.velocity.with_y(0.0) } else { self.velocity }.length() > RUNS * unit(anatomy);
            let slides = fast && (!goal.land || alight.up != Vec3::ZERO);
            self.will[will::LEGS] = self.will[will::LEGS].max(alight.legs);
            self.feet(anatomy, &places, around, goal, &moment, slides, dt);
        }
        self.tire_with(goal, poses.lasts(), dt);
        if self.mode == Mode::Air {
            self.soar = Some(soar);
        }
    }

    /// Keeps body parts out of the ground and out of walls. Whoever touches them slides along. Gives the
    /// level way back from what it touched, and the hardest blow. Only the first `count` parts can touch.
    // fixed: how a body is pushed out of what it touches
    pub(crate) fn knock(&mut self, anatomy: &Anatomy, poses: &Poses, moment: &Moment, moved: Vec3, count: usize) -> (Vec3, Option<Blow>) {
        let mut way_out = Vec3::ZERO;
        let mut hardest: Option<Blow> = None;
        let unit = unit(anatomy);
        let places = self.places(anatomy);
        let first = Vec3A::from(moved);
        let mut moved = first;
        for (i, bump) in anatomy.bumps.iter().enumerate().take(count) {
            let (start, at) = (moved, places.point(bump.body, bump.at) + moved);
            let (floor, up) = moment.bumps[i];
            let ground = ((floor - at.y) * up.y + bump.radius, up);
            let wall = moment.walls[i].map(|(far, out)| (bump.radius - far - at.dot(out), out));
            for (deep, out) in [Some(ground), wall].into_iter().flatten() {
                if deep <= 0.0 {
                    continue;
                }
                // What one part moves, the others move too. Or a dragon between two trees would jump to and fro.
                // And what a turn of the body brought there comes out softly, for the same reason.
                let deep = deep - (moved - start).dot(out);
                let way = Vec3::from(out);
                let into = -self.velocity.dot(way);
                let most = (2.0 * unit + into.max(0.0)) * TICK as f32;
                moved += out * deep.clamp(0.0, bump.radius.min(most));
                // Nobody has to get away from level ground.
                if way.y < 0.7 {
                    way_out += way.with_y(0.0) - Vec3::from(at).with_y(0.0) / (4.0 * anatomy.size);
                }
                if hardest.is_none_or(|blow| into > blow.into) {
                    hardest = Some(Blow { body: bump.body, at: at - out * bump.radius, out, into });
                }
                if into > 0.0 {
                    self.hit = self.hit.max(into);
                    self.velocity = bounced(poses, self.velocity, way, into, unit);
                }
            }
        }
        self.position += (moved - first).as_dvec3();
        (way_out.normalize_or_zero(), hardest)
    }
}

const _: () = assert!(PELVIS == 0 && CHEST == 3);
