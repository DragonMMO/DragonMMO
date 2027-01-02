//! One dragon: its state, its muscles, and how both change from tick to tick.

use dragon_core::glam::{DVec3, Mat3A, Quat, Vec3, Vec3A};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::air::{blow, blunt, drag, wash};
use crate::anatomy::{
    ARM, Anatomy, BODIES, CHEST, GRAVITY, HAND, HEAD, LEGS, NECK, PANELS, PELVIS, SCALE, SPINE, TAIL, WING, Weight, WingShape,
};
use crate::crash::{Crash, THROWS, TIPS, Tips, Touch};
use crate::drink::Sip;
use crate::grapple::Grapple;
use crate::grasp::Grasp;
use crate::legs::{Floor, LEAP, Legs, Way, level};
use crate::pilot::unit;
use crate::soar::Soar;
use crate::strike::Fight;
use crate::tread::Tread;
use crate::tree::{Drive, Places, Push, solve};

/// What a dragon can feel and touch. The air stands still, and only the dragon moves through it.
pub trait Around {
    /// The ground, or what else one would land on, below a point.
    fn floor(&self, p: DVec3) -> Floor;
    /// The level of water at a point.
    fn water(&self, _: DVec3) -> Option<f64> {
        None
    }
    /// The height of the ground or the water below a point, whatever is higher.
    fn surface(&self, p: DVec3) -> f64 {
        let floor = self.floor(p).height;
        self.water(p).map_or(floor, |level| level.max(floor))
    }
    /// Metres to a wall, less than 0 inside it, and the way out.
    fn wall(&self, _: DVec3) -> Option<(f32, Vec3)> {
        None
    }
    /// The top of the highest tree that stands within some metres of a point.
    fn tree(&self, _: DVec3, _reach: f32) -> Option<f64> {
        None
    }
}

/// What the dragon tries to do. It comes from a player or from its own mind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    /// The velocity it wants: through the air when it flies, and over the ground when it walks.
    pub go: Vec3,
    /// Where its eyes go, as a direction.
    pub look: Vec3,
    /// How hard the muscles may work, from 0 to 1. More than [`STEADY`] uses up the reserve.
    pub effort: f32,
    /// Jump, and then fly.
    pub leap: bool,
    /// Stretch the legs out and take the ground.
    pub land: bool,
    /// Hold the wings across the path to get slower, from 0 to 1. Only flight on key poses asks for this.
    pub slow: f32,
    /// The player wants to go down here, from 0 to 1. Then it reacts as quickly as it can.
    pub low: f32,
    /// Metres per second to step back with, on key poses.
    pub back: f32,
    /// How it bends down to drink. See [`crate::drink`].
    pub sip: Option<Sip>,
}

/// The share of their full power that muscles can give for hours.
pub const STEADY: f32 = 0.4;
/// Seconds that the reserve lasts at full power, and that it needs to fill up again at rest, where nobody has the numbers
/// of the ontology, as in training.
const RESERVE: f32 = 60.0;
const RECOVERY: f32 = 45.0;
/// In water: the speed above that it brakes hard, how hard, and how fast it comes up again, in units and sizes.
const DIVES: f32 = 2.0;
const BRAKES: f32 = 0.7;
const RISES: f32 = 1.3;

/// What the reflexes decide about the wings and the tail.
pub const WILLS: usize = 15;
pub mod will {
    /// Radians from the middle of a wingbeat to its end.
    pub const STROKE: usize = 0;
    /// Wingbeats, compared with those that suit the size.
    pub const TEMPO: usize = 1;
    /// How high the wings are in the middle of a beat.
    pub const RAISE: usize = 2;
    /// How far wings reach to the front at the lower end of a beat.
    pub const PLANE: usize = 3;
    pub const SWEEP: usize = 4;
    pub const PITCH: usize = 5;
    /// How far the tips turn against the air in a beat.
    pub const FEATHER: usize = 6;
    pub const OPEN: usize = 7;
    /// How much the wings close on their way up.
    pub const FLEX: usize = 8;
    /// Differences between the wings that roll it to the right.
    pub const ROLL_PITCH: usize = 9;
    pub const ROLL_OPEN: usize = 10;
    pub const ROLL_STROKE: usize = 11;
    pub const TAIL_UP: usize = 12;
    pub const TAIL_RIGHT: usize = 13;
    /// How far the legs are out.
    pub const LEGS: usize = 14;
}
/// The least and the most of each.
pub const RANGES: [[f32; 2]; WILLS] = [
    [0.0, 0.85],
    [0.75, 1.5],
    [-0.45, 0.45],
    [-0.35, 0.9],
    [-0.5, 0.6],
    [-0.15, 0.6],
    [0.0, 0.7],
    [0.12, 1.0],
    [0.0, 0.5],
    [-0.3, 0.3],
    [-0.35, 0.35],
    [-0.3, 0.3],
    [-0.5, 0.5],
    [-0.5, 0.5],
    [0.0, 1.0],
];
/// A quiet glide.
pub const CALM: [f32; WILLS] = [0.0, 1.0, -0.12, 0.05, -0.02, 0.10, 0.25, 1.0, 0.2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];

/// Flap, sweep and twist of a closed wing.
const CLOSED: [f32; 3] = [-0.97, 0.90, -0.22];
const FLAP_STOPS: [f32; 2] = [-1.35, 1.20];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Ground,
    Air,
    Water,
}

/// Everything that changes. It can be saved, and continues exactly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dragon {
    /// The root of the tail.
    pub position: DVec3,
    pub velocity: Vec3,
    pub turn: Quat,
    pub spin: Vec3,
    pub angles: [f32; BODIES],
    pub rates: [f32; BODIES],
    pub mode: Mode,
    /// Seconds in this mode.
    pub since: f32,
    /// What the reflexes want of the wings, and what the nerves have passed on so far.
    pub wants: [f32; WILLS],
    pub will: [f32; WILLS],
    /// Where the wings are in their beat, in radians. They go down in the first half.
    pub beat: f32,
    /// How far each wing is open, and how fast that changes.
    pub open: [f32; 2],
    opening: [f32; 2],
    /// How far each elbow is open. Only key poses move it apart from the fingers.
    pub elbow: [f32; 2],
    /// How much of the wings is spread for flight, and not closed for walking.
    pub spread: f32,
    attached: [[f32; PANELS]; 2],
    /// How far the air bends the tips.
    pub give: [f32; 2],
    wash: Vec3,
    pub legs: Legs,
    /// What is left of the strength for bursts, from 0 to 1.
    pub reserve: f32,
    /// Share of the full power that the muscles give, averaged over about a beat.
    pub power: f32,
    /// Push of the air on the wings compared with the weight, averaged a little.
    pub load: f32,
    /// How far the body moves up and down around its way. The neck takes it out.
    bob: [f32; 2],
    gaze: [f32; 2],
    /// Height of the shoulders above the ground or the water, in spans.
    pub above: f32,
    /// How little of that is left soon, if it flies on level. Less than 0 behind a hill.
    pub clear: f32,
    /// The way up from the ground below it.
    pub under: Vec3,
    /// The hardest hit against something in the last tick, in metres per second.
    pub hit: f32,
    /// Where that was, and what collisions do to it.
    pub touch: Touch,
    pub crash: Crash,
    /// What it catches, holds and eats.
    pub grasp: Grasp,
    /// What it does in a fight, and what that does to it.
    pub fight: Fight,
    /// Whom it holds on to, and who holds on to it.
    pub grapple: Grapple,
    /// What it remembers while it flies on key poses.
    pub(crate) soar: Option<Box<Soar>>,
    /// The same on the ground.
    pub(crate) tread: Option<Box<Tread>>,
}

/// What stays the same for a whole tick.
pub(crate) struct Moment {
    shapes: [WingShape; 2],
    weights: [Weight; BODIES],
    /// Height of the shoulders above the ground or the water, in spans.
    above: f32,
    pub bumps: [(f32, Vec3A); 6],
    pub walls: [Option<(f32, Vec3A)>; 6],
    /// Height of the water above the root of the tail.
    pub(crate) water: Option<f32>,
    /// The ground below the ends of the wings. Only a limp body drags them over it.
    pub tips: Tips,
    /// How hard a limp body brakes while it slides, compared with how hard it presses on the ground.
    pub drags: f32,
}

impl Moment {
    /// Whether the water is too deep to stand in.
    pub fn swims(&self, anatomy: &Anatomy) -> bool {
        self.water.is_some_and(|level| level > -0.55 * anatomy.stand && level - self.bumps[0].0 > 0.62 * anatomy.stand)
    }
}

impl Dragon {
    /// Stands on the ground and looks along a direction.
    pub fn standing(anatomy: &Anatomy, ground: DVec3, facing: Vec3) -> Self {
        let yaw = (-facing.x).atan2(-facing.z);
        let mut this = Self::flying(ground + DVec3::Y * f64::from(anatomy.stand), Vec3::ZERO, Quat::from_rotation_y(yaw));
        this.mode = Mode::Ground;
        this.spread = 0.0;
        this.open = [0.0; 2];
        this.elbow = [0.0; 2];
        for wing in WING {
            this.angles[wing..wing + 3].copy_from_slice(&CLOSED);
        }
        let places = this.places(anatomy);
        for leg in 0..LEGS {
            let foot = &mut this.legs.feet[leg];
            foot.at = this.position + places.point(PELVIS, anatomy.feet[leg]).as_dvec3();
            foot.planted = true;
            foot.trust = 1.0;
            let body = Anatomy::leg_body(leg);
            foot.local = (anatomy.feet[leg] - anatomy.hinges[body].at).into();
        }
        this.legs.height = ground.y;
        this
    }

    /// In the air with open wings.
    pub fn flying(position: DVec3, velocity: Vec3, turn: Quat) -> Self {
        let mut angles = [0.0; BODIES];
        for wing in WING {
            angles[wing] = CALM[will::RAISE];
            angles[wing + 2] = CALM[will::PITCH];
        }
        Self {
            position,
            velocity,
            turn,
            spin: Vec3::ZERO,
            angles,
            rates: [0.0; BODIES],
            mode: Mode::Air,
            since: 0.0,
            wants: CALM,
            will: CALM,
            beat: 0.0,
            open: [1.0; 2],
            opening: [0.0; 2],
            elbow: [1.0; 2],
            spread: 1.0,
            attached: [[1.0; PANELS]; 2],
            give: [0.0; 2],
            wash: Vec3::ZERO,
            legs: Legs::default(),
            reserve: 1.0,
            power: 0.0,
            load: 1.0,
            bob: [0.0; 2],
            gaze: [0.0; 2],
            above: 1.0,
            clear: 1.0,
            under: Vec3::Y,
            hit: 0.0,
            touch: Touch::default(),
            crash: Crash::default(),
            grasp: Grasp::default(),
            fight: Fight::default(),
            grapple: Grapple::default(),
            soar: None,
            tread: None,
        }
    }

    /// Forward, as the hips see it.
    pub fn ahead(&self) -> Vec3 {
        self.turn * Vec3::NEG_Z
    }

    pub fn places(&self, anatomy: &Anatomy) -> Places {
        self.place(anatomy, anatomy.wrists(self.open))
    }

    fn place(&self, anatomy: &Anatomy, wrists: [Vec3A; 2]) -> Places {
        Places::new(anatomy, (self.turn, self.spin, self.velocity), &self.angles, &self.rates, self.plane(), wrists)
    }

    /// How far the axis of the wingbeat leans back.
    pub fn plane(&self) -> f32 {
        self.will[will::PLANE] * self.spread
    }

    /// Radians that the tips turn against the roots of the wings, by will and by the push of the air.
    pub fn twist(&self) -> [f32; 2] {
        let down = self.beat.sin() * (self.will[will::STROKE] / 0.35).min(1.0);
        self.give.map(|give| give - self.will[will::FEATHER] * down - 0.03)
    }

    /// Goes on for one tick of the simulation.
    pub fn step(&mut self, anatomy: &Anatomy, around: &impl Around, goal: &Goal) {
        self.step_with(anatomy, around, goal, [RESERVE, RECOVERY]);
    }

    /// The same, where the reserve `lasts` and comes back in so many seconds.
    pub(crate) fn step_with(&mut self, anatomy: &Anatomy, around: &impl Around, goal: &Goal, lasts: [f32; 2]) {
        let dt = TICK as f32;
        (self.soar, self.tread) = (None, None);
        self.since += dt;
        self.hit = 0.0;
        (self.touch, self.crash) = (Touch::default(), Crash::default());
        let whirl = self.shaken(anatomy, dt);
        self.spin += whirl;
        self.think(anatomy, goal, dt);
        let moment = self.look_around(anatomy, around);
        let places = self.place(anatomy, [moment.shapes[0].wrist, moment.shapes[1].wrist]);
        let way = self.feet(anatomy, &places, around, goal, &moment, false, dt);
        let steps = if anatomy.size > 0.6 {
            4
        } else if anatomy.size > 0.3 {
            6
        } else {
            8
        };
        for _ in 0..steps {
            self.substep(anatomy, goal, &way, &moment, dt / steps as f32);
        }
        self.tire_with(goal, lasts, dt);
    }

    pub(crate) fn look_around(&mut self, anatomy: &Anatomy, around: &impl Around) -> Moment {
        let shapes = [0, 1].map(|side| anatomy.wing(side, self.open[side]));
        let mut weights = anatomy.weights;
        for side in 0..2 {
            weights[WING[side] + ARM] = shapes[side].arm;
            weights[WING[side] + HAND] = shapes[side].hand;
        }
        let places = self.place(anatomy, [shapes[0].wrist, shapes[1].wrist]);
        let world = |p: Vec3A| self.position + p.as_dvec3();
        let chest = world(places.at[NECK]);
        let mut bumps = [(f32::MIN, Vec3A::Y); 6];
        let mut walls = [None; 6];
        for (i, bump) in anatomy.bumps.iter().enumerate() {
            let p = world(places.point(bump.body, bump.at));
            let floor = around.floor(p);
            bumps[i] = ((floor.height - self.position.y) as f32, floor.up.into());
            // A cliff ends at its edge. Whoever flies high above it touches nothing.
            let far = (p.y - floor.height) as f32 * floor.up.y;
            if floor.up.y < 0.8 && far > 0.0 && far < bump.radius + 2.0 * TICK as f32 * self.velocity.length() {
                let near = p - (floor.up * far).as_dvec3();
                if around.floor(near).height < near.y - f64::from(0.5 * bump.radius) {
                    bumps[i].1 = Vec3A::Y;
                }
            }
            walls[i] = around.wall(p).map(|(far, out)| (far - (p - self.position).as_vec3().dot(out), out.into()));
        }
        let water = around.water(chest).map(|level| (level - self.position.y) as f32);
        let wet = water.filter(|level| *level > bumps[0].0);
        let above = ((chest.y - self.position.y) as f32 - wet.unwrap_or(bumps[0].0)) / anatomy.span;
        self.above = above;
        self.clear = above;
        if self.mode == Mode::Air {
            for soon in [4.0, 8.0] {
                let p = chest + (self.velocity.with_y(0.0) * soon * anatomy.pace).as_dvec3();
                let floor = around.water(p).unwrap_or(f64::MIN).max(around.floor(p).height);
                self.clear = self.clear.min((p.y - floor) as f32 / anatomy.span);
            }
        }
        let up = if wet.is_some() { Vec3::Y } else { bumps[0].1.into() };
        self.under = self.under.lerp(up, 0.1).normalize_or(Vec3::Y);
        Moment { shapes, weights, above, bumps, walls, water, tips: [[(f32::MIN, Vec3A::Y); TIPS]; 2], drags: 0.0 }
    }

    /// Passes the wishes of the reflexes on to the wings, and closes them on the ground.
    fn think(&mut self, anatomy: &Anatomy, goal: &Goal, dt: f32) {
        let quick = dt / anatomy.pace;
        let mut aims = self.wants;
        let slope = (goal.go.y / goal.go.length().max(0.1)).clamp(-1.0, 1.0);
        let steep = if goal.land { 0.0 } else { 0.85 * smoothstep(0.2, 0.65, -slope) };
        for (i, aim) in self.dive(anatomy, slope) {
            aims[i] = lerp(aims[i], aim, steep);
        }
        for i in 0..WILLS {
            let [low, high] = RANGES[i];
            let aim = aims[i].clamp(low, high);
            let pace = if i == will::OPEN || i == will::LEGS { 1.6 } else { 2.6 };
            self.will[i] += (aim - self.will[i]) * (1.0 - (-pace * quick).exp());
        }
        let tempo = anatomy.beat * self.will[will::TEMPO];
        self.beat = (self.beat + std::f32::consts::TAU * tempo * dt).rem_euclid(std::f32::consts::TAU);
        let aim = match self.mode {
            Mode::Air => 1.0,
            // It opens them when it crouches to leap.
            Mode::Ground if self.legs.leap > 0.0 => 0.9,
            // After landing they brake.
            Mode::Ground => {
                let speed = self.velocity.with_y(0.0).length() / (GRAVITY * anatomy.size).sqrt();
                let wanted = goal.go.length() / (GRAVITY * anatomy.size).sqrt();
                smoothstep(0.5, 1.6, speed - wanted) * 0.95
            }
            Mode::Water => 0.0,
        };
        let pace = if aim > self.spread { 2.6 } else { 0.55 };
        self.spread += (aim - self.spread) * (1.0 - (-pace * quick).exp());
    }

    /// What wings and tail do in a steep dive, by birth and not by practice. They hold the nose a little
    /// beyond the path, so that the path follows it to the `slope` that is wanted, as a sine.
    fn dive(&self, anatomy: &Anatomy, slope: f32) -> [(usize, f32); 6] {
        let angle = |sine: f32| sine.clamp(-1.0, 1.0).asin();
        let path = angle(self.velocity.normalize_or_zero().y);
        let nose = path + 2.6 * (angle(slope) - path) + 0.7 * (1.0 - slope * slope);
        let turns = self.spin.dot(self.turn * Vec3::X) * anatomy.pace;
        let push = 0.5 * (angle(self.ahead().y) - nose) + 0.45 * turns;
        [
            (will::SWEEP, push),
            (will::PITCH, 2.0 * push - 0.13),
            (will::TAIL_UP, 0.5 * push + 0.43),
            (will::RAISE, 0.06),
            (will::PLANE, -0.28),
            (will::OPEN, 1.0),
        ]
    }

    /// Steps, landings and leaps. Gives where the legs carry the body. Whoever `slides` over the ground is too fast to
    /// run there, and flies on.
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn feet(
        &mut self,
        anatomy: &Anatomy,
        places: &Places,
        around: &impl Around,
        goal: &Goal,
        moment: &Moment,
        slides: bool,
        dt: f32,
    ) -> Way {
        let size = anatomy.size;
        let floor = |p: DVec3| around.floor(p);
        let swims = moment.swims(anatomy);
        if swims && self.mode != Mode::Water && self.legs.leap == 0.0 && self.velocity.y < 1.0 {
            self.plunges(anatomy, moment);
        }
        let heading = level(places.turn[CHEST]);
        let wanted = goal.go.with_y(0.0);
        let wish = |fastest: f32| {
            let speed = wanted.length().min(fastest);
            if speed < 0.05 * (GRAVITY * size).sqrt() {
                return Way { go: Vec3::ZERO, turn: 0.0 };
            }
            let to = heading.transpose() * Vec3A::from(wanted / wanted.length());
            // More than 0 is to the left.
            let off = (-to.x).atan2(-to.z);
            let most = 0.42 / anatomy.pace;
            let turn = (off * 1.3 / anatomy.pace).clamp(-most, most).clamp(-GRAVITY * 0.6 / speed, GRAVITY * 0.6 / speed);
            // It slows down for tight turns, and goes where it looks.
            let ahead = Vec3::from(heading * Vec3A::NEG_Z);
            Way { go: ahead * speed * off.cos().max(0.12), turn }
        };
        match self.mode {
            Mode::Air => {
                // Hanging legs brake, so whoever wants to land lets them out early.
                let out = self.will[will::LEGS].max(if goal.land {
                    lerp(0.7, 1.0, smoothstep(4.0, 1.6, moment.above * anatomy.span / size))
                } else {
                    0.0
                });
                let before = [0, 1].map(|leg| self.legs.feet[leg]);
                self.legs.hang(anatomy, places, self.position, out, dt);
                self.paws(anatomy, places, &before, dt);
                self.stretches(anatomy, places, dt);
                self.slashes(anatomy, places, &before, dt);
                // Its chest may hang over an edge when it wants to land.
                let low = !slides && (goal.land || (moment.above * anatomy.span < 4.0 * size && !self.skims(anatomy)));
                if low && (goal.land || self.since > 1.2 * anatomy.pace) && self.velocity.y < 0.3 {
                    let floors = std::array::from_fn(|leg| floor(self.legs.feet[leg].at + DVec3::Y * f64::from(size)));
                    let touches = self.legs.touch(&floors);
                    if touches > 0 {
                        self.hit = -self.velocity.y;
                        let at = floors.iter().zip(&self.legs.feet).filter(|(_, foot)| foot.planted);
                        let (sum, count) =
                            at.fold((Vec3::ZERO, 0.0), |(sum, count), (_, foot)| (sum + (foot.at - self.position).as_vec3(), count + 1.0));
                        self.touch = Touch { at: sum / f32::max(count, 1.0), out: floors[0].up, slides: self.velocity.with_y(0.0) };
                        self.legs.height = floors.iter().map(|floor| floor.height).sum::<f64>() / LEGS as f64;
                        // The harder it lands, the deeper its legs give.
                        self.legs.crouch = smoothstep(1.0, 4.0, self.hit / (GRAVITY * size).sqrt());
                        self.change(Mode::Ground);
                    }
                }
                Way { go: Vec3::ZERO, turn: 0.0 }
            }
            Mode::Ground => {
                let way = wish(f32::MAX);
                self.legs.walk(anatomy, places, self.position, self.velocity, self.spin, &way, &floor, dt);
                self.ground(anatomy, places, &floor, dt);
                if goal.leap || self.legs.leap > 0.0 {
                    self.legs.leap += dt;
                }
                let crouch = if self.legs.leap > 0.0 { 1.0 } else { 0.0 };
                self.legs.crouch += (crouch - self.legs.crouch) * (1.0 - (-2.4 * dt / anatomy.pace).exp());
                let high = (self.position.y - self.legs.height) as f32;
                let pushed = self.legs.leap > LEAP * anatomy.pace;
                let gone = high > anatomy.stand * 1.16 || self.legs.planted() == 0 || self.legs.leap > LEAP * 2.6 * anatomy.pace;
                // Nobody lets themself fall: the wings open when there is nothing left to stand on.
                let drops = self.velocity.y < -2.6 * (GRAVITY * size).sqrt();
                let falls =
                    if self.legs.planted() == 0 { drops || high > anatomy.stand * 1.45 } else { drops && self.since > anatomy.pace };
                if (pushed && gone) || falls {
                    self.legs.release();
                    self.legs.leap = 0.0;
                    self.beat = 0.0;
                    self.change(Mode::Air);
                }
                way
            }
            Mode::Water => {
                let way = wish(1.1 * (GRAVITY * size).sqrt());
                self.legs.hang(anatomy, places, self.position, 0.75, dt);
                // Legs paddle in turn.
                self.legs.phase = (self.legs.phase + dt * (0.10 + 0.22 * way.go.length()) / anatomy.pace).rem_euclid(1.0);
                for (leg, shift) in [0.0, 0.5, 0.5, 0.0].into_iter().enumerate() {
                    let t = (self.legs.phase + shift) * std::f32::consts::TAU;
                    self.legs.feet[leg].local += Vec3::new(0.0, 0.5 * t.cos().max(-0.2), t.sin()) * (1.3 * size * dt / anatomy.pace);
                }
                if goal.leap {
                    self.legs.leap += dt;
                }
                if self.legs.leap > LEAP * 2.0 * anatomy.pace {
                    self.legs.leap = 0.0;
                    self.beat = 0.0;
                    self.change(Mode::Air);
                } else if !swims {
                    let floors = std::array::from_fn(|leg| floor(self.legs.feet[leg].at + DVec3::Y * f64::from(size)));
                    if self.legs.touch(&floors) >= 2 {
                        self.legs.height = floors.iter().map(|floor| floor.height).sum::<f64>() / LEGS as f64;
                        self.change(Mode::Ground);
                    }
                }
                way
            }
        }
    }

    pub(crate) fn change(&mut self, mode: Mode) {
        self.mode = mode;
        self.since = 0.0;
        if mode == Mode::Air {
            self.wants = CALM;
        }
    }

    /// Learns the slope and the height of the ground from what is under the hips.
    fn ground(&mut self, anatomy: &Anatomy, places: &Places, floor: &impl Fn(DVec3) -> Floor, dt: f32) {
        let forward = level(places.turn[PELVIS]);
        let points: [DVec3; LEGS] = std::array::from_fn(|leg| {
            let foot = &self.legs.feet[leg];
            if foot.planted {
                return foot.at;
            }
            let p = self.position + (forward * anatomy.feet[leg]).with_y(0.0).as_dvec3();
            let ground = floor(p + DVec3::Y * f64::from(0.3 * anatomy.size));
            // A step off a cliff does not pull the body down.
            DVec3::new(p.x, ground.height.max(self.position.y - f64::from(1.6 * anatomy.stand)), p.z)
        });
        let along = ((points[2] + points[3]) - (points[0] + points[1])).as_vec3() * 0.5;
        let across = ((points[0] + points[2]) - (points[1] + points[3])).as_vec3() * 0.5;
        let up = along.cross(across).normalize_or(Vec3::Y);
        let up = if up.y < 0.4 { Vec3::Y } else { up };
        let ease = 1.0 - (-1.8 * dt / anatomy.pace).exp();
        self.legs.slope = self.legs.slope.lerp(up, ease).normalize_or(Vec3::Y);
        let back = (anatomy.feet[2].z / (anatomy.feet[2].z - anatomy.feet[0].z)).clamp(-0.5, 0.5);
        let behind = (points[2] + points[3]) * 0.5;
        let height = behind.y - f64::from(along.y * back);
        self.legs.height += (height - self.legs.height) * f64::from(1.0 - (-3.0 * dt / anatomy.pace).exp());
    }

    /// How much each leg can push, compared with the weight.
    fn strength(&self, anatomy: &Anatomy) -> f32 {
        let most = if self.legs.leap > 0.0 { 1.9 } else { 1.5 };
        most / anatomy.growth.sqrt()
    }

    /// What the legs should do for the body, as a push around the root of the tail.
    fn balance(&self, anatomy: &Anatomy, places: &Places, way: &Way, center: Vec3A, moves: Vec3A) -> Push {
        let (mass, pace, size) = (anatomy.mass, anatomy.pace, anatomy.size);
        let legs = &self.legs;
        let quick = 1.0 / pace;
        let springy = legs.gait * 0.5;
        let high = anatomy.stand * (1.0 - 0.34 * legs.crouch) - size * 0.05 * springy;
        let off = (legs.height - self.position.y) as f32 + high;
        let mut push = Vec3A::Y * GRAVITY;
        push.y += off * (2.6 * quick).powi(2) - moves.y * (1.7 * 2.6 * quick);
        let side = (Vec3A::from(way.go) - moves) * Vec3A::new(1.0, 0.0, 1.0);
        push += (side * (1.3 * quick)).clamp_length_max(0.42 * GRAVITY / anatomy.growth.powf(0.3));
        if way.go == Vec3::ZERO && legs.leap == 0.0 {
            // Who stands stays above the feet, on a slope too.
            push += legs.lean(anatomy, places, self.position) * (1.6 * quick).powi(2);
        }
        let mut aim = {
            let up = Vec3A::from(legs.slope).lerp(Vec3A::Y, 0.25).normalize();
            let back = level(places.turn[CHEST]).z_axis;
            let right = up.cross(back).normalize();
            Mat3A::from_cols(right, up, right.cross(up))
        };
        // In a gallop, the body rocks.
        let gallop = (legs.gait - 1.0).max(0.0);
        let rock = 0.10 * gallop * ((legs.phase - 0.12) * std::f32::consts::TAU).sin();
        aim *= Mat3A::from_rotation_x(rock + 0.10 * legs.crouch);
        if legs.leap > LEAP * pace {
            // Away: up and ahead, as hard as the legs can.
            let ahead = level(places.turn[CHEST]) * Vec3A::NEG_Z;
            let fast = (moves.dot(ahead) + 0.4 * size / pace).max(2.2 * size / pace);
            push = (Vec3A::Y * (2.3 * size / pace) + ahead * fast - moves) * (7.0 * quick) + Vec3A::Y * GRAVITY;
            aim *= Mat3A::from_rotation_x(0.28);
        }
        // Legs that leap with all their strength could not keep it upright any more.
        let most = if legs.leap > 0.0 { 0.80 * legs.planted() as f32 * self.strength(anatomy) * GRAVITY } else { f32::MAX };
        let force = push.clamp_length_max(most) * mass;
        // How it has to turn to stand as it wants to.
        let turn = Quat::from_mat3a(&(aim * middle(places).transpose())).normalize();
        let turn = if turn.w < 0.0 { -turn } else { turn };
        let error = Vec3A::from(turn.to_scaled_axis());
        let spin = (places.spin(PELVIS) + places.spin(CHEST)) * 0.5;
        let quick = 3.4 / pace;
        let faster = error * (quick * quick) + (Vec3A::Y * way.turn - spin) * (1.7 * quick);
        let frame = middle(places);
        let own = frame.transpose() * faster * Vec3A::new(0.95, 1.0, lerp(0.22, 1.1, self.spread)) * (mass * size * size);
        Push { twist: center.cross(force) + frame * own, force }
    }

    pub(crate) fn substep(&mut self, anatomy: &Anatomy, goal: &Goal, way: &Way, moment: &Moment, dt: f32) {
        let shapes = &moment.shapes;
        let weights = &moment.weights;
        let places = self.place(anatomy, [shapes[0].wrist, shapes[1].wrist]);
        let mut pushes = [Push::default(); BODIES];
        let (mut center, mut moves) = (Vec3A::ZERO, Vec3A::ZERO);
        for i in 0..BODIES {
            let mass = weights[i].mass;
            if mass > 0.0 {
                let at = places.point(i, weights[i].center);
                pushes[i].add(at, Vec3A::NEG_Y * (GRAVITY * mass));
                center += at * mass;
                moves += places.speed(i, at) * mass;
            }
        }
        (center, moves) = (center / anatomy.mass, moves / anatomy.mass);

        let grips = self.wings(anatomy, &places, moment, &mut pushes, dt);
        for tube in &anatomy.tubes {
            let at = places.point(tube.body, tube.middle);
            let along = places.turn[tube.body] * tube.along;
            pushes[tube.body].add(at, drag(-places.speed(tube.body, at), tube, along));
        }
        let size = anatomy.size;
        let area = size * size;
        let chest = places.at[NECK];
        pushes[CHEST].add(chest, blunt(-places.speed(CHEST, chest), 0.08 * area));
        for (leg, out) in [(0, 0.5), (1, 0.5), (2, 0.6), (3, 0.6)] {
            let body = Anatomy::leg_body(leg);
            let foot = Vec3A::from(self.legs.feet[leg].local);
            let hip = anatomy.hips[leg] - anatomy.hinges[body].at;
            // A leg along the flow hides behind itself, and a folded one behind the belly.
            let flow = -places.speed(body, places.at[body]);
            let along = (places.turn[body] * (foot - hip)).normalize_or_zero();
            let side = (flow - along * flow.dot(along)).length() / flow.length().max(0.1);
            let long = smoothstep(0.55, 0.95, foot.distance(hip) / anatomy.reach[leg]);
            pushes[body].add(places.point(body, (foot + hip) * 0.5), blunt(flow, out * area * (0.03 + 0.6 * side * long)));
        }

        if self.mode == Mode::Ground {
            let wish = self.balance(anatomy, &places, way, center, moves);
            let (forces, twist) = self.legs.push(anatomy, self.position, wish, self.strength(anatomy));
            pushes[CHEST].twist += twist * 0.5;
            pushes[PELVIS].twist += twist * 0.5;
            for (leg, force) in forces.into_iter().enumerate() {
                pushes[Anatomy::leg_body(leg)].add((self.legs.feet[leg].at - self.position).as_vec3a(), force);
            }
        }
        if let Some(level) = moment.water {
            self.swim(anatomy, &places, way, level, &mut pushes);
        }
        self.bump(anatomy, &places, moment, &mut pushes, dt);

        let drives = if self.crash.tumbles() {
            self.drags(anatomy, &places, &moment.tips, &mut pushes, dt);
            self.slack(anatomy, goal, &places, dt)
        } else {
            self.muscles(anatomy, goal, &places, weights, grips, dt)
        };
        let answer = solve(anatomy, weights, &places, &pushes, &drives);
        let spin = Vec3A::from(self.spin);
        self.velocity += Vec3::from(answer.speed + spin.cross(self.velocity.into())) * dt;
        self.spin += Vec3::from(answer.spin) * dt;
        // Nothing alive gets faster than this. It only guards against broken numbers.
        self.velocity = self.velocity.clamp_length_max(200.0);
        self.spin = self.spin.clamp_length_max(8.0 / anatomy.pace);
        for i in 1..BODIES {
            self.rates[i] = (self.rates[i] + answer.rates[i] * dt).clamp(-14.0 / anatomy.pace, 14.0 / anatomy.pace);
            self.angles[i] += self.rates[i] * dt;
            let [low, high] = stops(i);
            if self.angles[i] < low || self.angles[i] > high {
                self.angles[i] = self.angles[i].clamp(low, high);
                self.rates[i] = 0.0;
            }
        }
        self.position += self.velocity.as_dvec3() * f64::from(dt);
        self.turn = (Quat::from_scaled_axis(self.spin * dt) * self.turn).normalize();
    }

    /// The air on both wings. Gives how strongly it holds each arm and each hand.
    fn wings(&mut self, anatomy: &Anatomy, places: &Places, moment: &Moment, pushes: &mut [Push; BODIES], dt: f32) -> [[f32; 2]; 2] {
        let mut grips = [[0.0; 2]; 2];
        let mut lift = Vec3A::ZERO;
        let much = smoothstep(0.05, 0.45, self.spread);
        let bends = self.twist();
        let washed = Vec3A::from(self.wash);
        let reference = anatomy.mass * GRAVITY;
        for side in 0..2 {
            let mut hand_load = 0.0;
            let shape = &moment.shapes[side];
            for (i, panel) in shape.panels.iter().enumerate() {
                let body = WING[side] + if i < 3 { ARM } else { HAND };
                // Wings are soft: they turn along their length, by will and by the push of the air.
                let twist = panel.out * bends[side];
                let (sin, cos) = twist.sin_cos();
                let turn = places.turn[body];
                let chord = turn * (panel.chord * cos - panel.up * sin);
                let up = turn * (panel.up * cos + panel.chord * sin);
                let front = places.point(body, panel.front);
                let quarter = front + chord * (panel.depth * 0.3);
                let flow = washed - places.speed(body, quarter);
                let blown = blow(flow, chord, up, panel.area, panel.depth, &mut self.attached[side][i], dt);
                let force = blown.force * much;
                let at = front + chord * (panel.depth * blown.at);
                pushes[body].add(at, force);
                lift += force;
                let lever = |hinge: usize| places.axis[hinge].cross(at - places.at[hinge]).length_squared();
                grips[side][0] += blown.grip * lever(WING[side]) * much;
                if i >= 3 {
                    grips[side][1] += blown.grip * lever(WING[side] + HAND) * much;
                    hand_load += force.dot(up);
                }
            }
            let bent = (-0.30 * hand_load / reference).clamp(-0.45, 0.35);
            self.give[side] += (bent - self.give[side]) * (1.0 - (-dt * 9.0 / anatomy.pace * 0.32).exp());
        }
        let free = -Vec3A::from(self.velocity);
        let span = anatomy.span * lerp(0.35, 1.0, (self.open[0] + self.open[1]) * 0.5);
        self.wash = wash(washed, lift, free, span, moment.above, dt).into();
        let up = places.turn[CHEST].y_axis;
        self.load += (lift.dot(up) / reference - self.load) * (1.0 - (-dt * 6.0 / SCALE.sqrt()).exp());
        grips
    }

    fn swim(&mut self, anatomy: &Anatomy, places: &Places, way: &Way, level: f32, pushes: &mut [Push; BODIES]) {
        let mut wet = 0.0;
        let swims = self.mode == Mode::Water;
        for tube in &anatomy.tubes {
            let at = places.point(tube.body, tube.middle);
            let deep = ((level - at.y) / (2.0 * tube.radius) + 0.5).clamp(0.0, 1.0);
            if deep == 0.0 {
                continue;
            }
            let mass = anatomy.weights[tube.body].mass.max(0.0);
            wet += deep * mass;
            let speed = places.speed(tube.body, at);
            let along = places.turn[tube.body] * tube.along;
            let straight = along * speed.dot(along);
            let slow = straight * 0.9 + (speed - straight) * 5.0;
            // Water takes the speed of a dive within a few sizes.
            let fast = if swims { (speed.length() - DIVES * unit(anatomy)).max(0.0) } else { 0.0 };
            let slow = slow / anatomy.pace * 0.45 + speed * (BRAKES * fast / anatomy.size);
            pushes[tube.body].add(at, (Vec3A::Y * (GRAVITY * 1.9) - slow) * (mass * deep));
        }
        let wet = (wet / (0.6 * anatomy.mass)).min(1.0);
        if !swims || wet == 0.0 {
            return;
        }
        // Paddling feet and the tail push it ahead, turn it, and keep its back up.
        let flat = Vec3A::new(1.0, 0.0, 1.0);
        let chest = places.at[NECK];
        let forward = (Vec3A::from(way.go) - Vec3A::from(self.velocity) * flat) / anatomy.pace;
        let mut force = forward.clamp_length_max(0.35 * GRAVITY) * (anatomy.mass * wet);
        if self.legs.leap > LEAP * anatomy.pace {
            force += Vec3A::Y * (2.6 * GRAVITY * anatomy.mass * wet);
        }
        // Whoever is under water wants up.
        let rises = RISES * unit(anatomy) * smoothstep(0.4, 1.4, (level - chest.y) / anatomy.size);
        if rises > 0.0 {
            force += Vec3A::Y * (((rises - self.velocity.y) * 4.0 / anatomy.pace).clamp(0.0, 3.5 * GRAVITY) * anatomy.mass);
        }
        pushes[CHEST].add((places.at[CHEST] + chest) * 0.5, force);
        let up = places.turn[CHEST].y_axis;
        let spin = places.spin(CHEST);
        let turn = up.cross(Vec3A::Y) * 6.0 / anatomy.pace.powi(2) * 0.3 + (Vec3A::Y * way.turn * 0.6 - spin) * (1.6 / anatomy.pace);
        pushes[CHEST].twist += turn * (anatomy.mass * anatomy.size * anatomy.size * 0.8 * wet);
    }

    /// Body parts that hit the ground or a wall.
    fn bump(&mut self, anatomy: &Anatomy, places: &Places, moment: &Moment, pushes: &mut [Push; BODIES], dt: f32) {
        let quick = 0.22 / dt;
        let mut down = 0.0f32;
        // The ground doesn't throw a limp body up again, however deep that is in it.
        let (rubs, throws) = if self.crash.tumbles() { (moment.drags, THROWS * (GRAVITY * anatomy.size).sqrt()) } else { (0.55, f32::MAX) };
        for (i, bump) in anatomy.bumps.iter().enumerate() {
            let at = places.point(bump.body, bump.at);
            let speed = places.speed(bump.body, at);
            let (floor, up) = moment.bumps[i];
            let ground = ((floor - at.y) * up.y + bump.radius, up);
            let wall = moment.walls[i].map(|(far, out)| (bump.radius - far - at.dot(out), out));
            for (deep, out) in [Some(ground), wall].into_iter().flatten() {
                if deep <= 0.0 {
                    continue;
                }
                let into = -speed.dot(out);
                if into > self.hit {
                    self.hit = into;
                    if self.crash.tumbles() {
                        let slides = (speed + out * into).into();
                        self.touch = Touch { at: (at - out * bump.radius).into(), out: out.into(), slides };
                    }
                }
                let press = ((deep.min(bump.radius) * quick).min(throws) * quick + into * 1.2 * quick).max(0.0) * bump.mass;
                let press = press.min(bump.mass * GRAVITY * 60.0);
                let slide = speed + out * into;
                let rub = (slide * (bump.mass * quick)).clamp_length_max(press * rubs);
                pushes[bump.body].add(at, out * press - rub);
                if i < 2 {
                    down = self.crash.tone();
                }
            }
        }
        // Whoever lies on its side pushes itself up with wings and tail.
        let up = places.turn[CHEST].y_axis;
        if down > 0.0 && up.y < 0.8 {
            let spin = places.spin(CHEST);
            let axis = if up.y < -0.95 { places.turn[CHEST].z_axis } else { up.cross(Vec3A::Y).normalize_or_zero() };
            let turn = axis * (1.2 / anatomy.pace.powi(2)) - spin * (1.2 / anatomy.pace);
            pushes[CHEST].twist += turn * (anatomy.mass * anatomy.size * anatomy.size * 0.7 * down);
        }
    }

    fn muscles(
        &mut self,
        anatomy: &Anatomy,
        goal: &Goal,
        places: &Places,
        weights: &[Weight; BODIES],
        grips: [[f32; 2]; 2],
        dt: f32,
    ) -> [Drive; BODIES] {
        let mut drives = [Drive::Pull(0.0, 0.0); BODIES];
        let pace = anatomy.pace;
        let spring = |this: &Self, i: usize, aim: f32, quick: f32, calm: f32, hold: f32| {
            let quick = quick / pace;
            let k = anatomy.inertia[i] * quick * quick;
            let d = anatomy.inertia[i] * 2.0 * calm * quick;
            Drive::Pull(k * (aim - this.angles[i] - dt * this.rates[i]) - d * this.rates[i] + hold, k * dt * dt + d * dt)
        };

        // The pull of gravity on each hinge, which muscles expect and mostly take away.
        let mut held = [(0.0f32, Vec3A::ZERO); BODIES];
        let mut weigh = [0.0; BODIES];
        for i in (1..WING[0]).rev() {
            let own = weights[i].mass;
            held[i].0 += own;
            held[i].1 += places.point(i, weights[i].center) * own;
            let (mass, sum) = held[i];
            weigh[i] = places.axis[i].dot((sum - places.at[i] * mass).cross(Vec3A::Y)) * GRAVITY;
            let parent = anatomy.hinges[i].parent;
            held[parent].0 += mass;
            held[parent].1 += sum;
        }

        let mut posture = self.posture(anatomy, goal, places, dt);
        if let Some(sip) = &goal.sip {
            self.dips(anatomy, places, sip, &mut posture);
        }
        for i in 1..WING[0] {
            let (quick, calm, hold) = match i {
                SPINE..NECK => (7.0, 0.9, 1.0),
                NECK..HEAD => (3.6, 0.75, 0.95),
                HEAD..TAIL => (6.0, 0.9, 0.95),
                _ => ([2.7, 2.3, 2.0, 1.7][(i - TAIL) / 2], 0.70, 0.90),
            };
            drives[i] = spring(self, i, posture[i], quick, calm, weigh[i] * hold);
        }

        let w = self.will;
        let cos = self.beat.cos();
        let beating = (w[will::STROKE] / 0.35).min(1.0);
        let spread = self.spread;
        // It lifts the wings while it crouches, for the first stroke.
        let ready = if self.mode == Mode::Ground { self.legs.crouch * 0.75 } else { 0.0 };
        let brakes = if self.mode == Mode::Ground { smoothstep(0.3, 0.9, spread) * (1.0 - self.legs.crouch) } else { 0.0 };
        // Closed wings rise first and open then, so they don't sweep the ground.
        let [raised, opened] = [smoothstep(0.05, 0.75, spread), smoothstep(0.05, 0.85, spread)];
        let mut work = 0.0;
        for side in 0..2 {
            let right = if side == 0 { 1.0 } else { -1.0 };
            let wing = WING[side];
            let raise = w[will::RAISE] - right * w[will::ROLL_STROKE] * 0.5 + ready + brakes * 0.25;
            let stroke = if self.mode == Mode::Air { w[will::STROKE] * (1.0 - right * w[will::ROLL_STROKE]) } else { 0.0 };
            let flap = lerp(CLOSED[0], raise + stroke * cos, raised);
            let sweep = lerp(CLOSED[1], w[will::SWEEP] - ready * 0.2, opened);
            let pitch = w[will::PITCH] - right * w[will::ROLL_PITCH] + brakes * 0.35;
            let twist = lerp(CLOSED[2], pitch, opened);
            let shut = w[will::FLEX] * beating * (-(self.beat + 0.3).sin()).max(0.0);
            let open = (w[will::OPEN] - right * w[will::ROLL_OPEN] - shut).clamp(0.1, 1.0) * opened;

            // The big muscles: strong when they hold, weaker the faster they move.
            let rate = self.rates[wing];
            let Drive::Pull(torque, soft) = spring(self, wing, flap, lerp(5.0, 7.0, spread), 0.55, 0.0) else { unreachable!() };
            let fast = (rate / anatomy.quickest).clamp(-1.0, 1.0);
            let give = |x: f32| (1.0 - x) / (1.0 + 4.0 * x);
            let awake = goal.effort.clamp(0.0, 1.0).min(STEADY + (1.0 - STEADY) * smoothstep(0.0, 0.12, self.reserve));
            let shorten = |x: f32, awake: f32| (awake * give(x)).max(1.0 - x * 10.0);
            let (down, up) =
                if fast < 0.0 { (shorten(-fast, awake), 1.0) } else { (1.0 + (fast * 5.0).min(1.0) * 0.4, shorten(fast, awake.max(0.6))) };
            let pull = torque.clamp(-anatomy.hold * down, anatomy.hold * 0.45 * up);
            let soft = if pull == torque { soft } else { 0.0 };
            drives[wing] = Drive::Pull(pull, soft + grips[side][0] * dt);
            work += (pull * rate).max(0.0);

            let servo = |this: &Self, i: usize, aim: f32, quick: f32| {
                let quick = quick / pace;
                let most = 60.0 / (pace * pace);
                Drive::Move(((aim - this.angles[i]) * quick * quick - this.rates[i] * 1.7 * quick).clamp(-most, most))
            };
            drives[wing + 1] = servo(self, wing + 1, sweep, 4.0);
            drives[wing + ARM] = servo(self, wing + ARM, twist, 4.5);
            // Fingers are springs. Nothing moves them but the air and their own weight.
            let bent = -0.04 - 0.10 * (1.0 - self.open[side]);
            let Drive::Pull(torque, soft) = spring(self, wing + HAND, bent, 8.5, 0.35, 0.0) else { unreachable!() };
            drives[wing + HAND] = Drive::Pull(torque, soft + grips[side][1] * dt);

            let quick = 4.2 / pace;
            self.opening[side] += ((open - self.open[side]) * quick * quick - self.opening[side] * 1.8 * quick) * dt;
            self.open[side] = (self.open[side] + self.opening[side] * dt).clamp(0.0, 1.0);
            self.elbow[side] += (self.open[side] - self.elbow[side]) * (1.0 - (-6.0 * dt / pace).exp());
        }
        self.power += (work / anatomy.full_power() - self.power) * (1.0 - (-dt * anatomy.beat).exp());
        drives
    }

    /// Whether it moves on key poses, and not on its reflexes.
    pub(crate) fn poses(&self) -> bool {
        self.soar.is_some() || self.tread.is_some()
    }

    /// Where spine, neck, head and tail want to be.
    pub(crate) fn posture(&mut self, anatomy: &Anatomy, goal: &Goal, places: &Places, dt: f32) -> [f32; BODIES] {
        let mut aim = [0.0; BODIES];
        let flies = if self.mode == Mode::Air { smoothstep(0.0, 2.5 * anatomy.pace, self.since) } else { 0.0 };
        let gait = &self.legs;
        let tau = std::f32::consts::TAU;
        let walks = if self.mode == Mode::Ground { smoothstep(0.0, 0.3 / anatomy.pace, gait.pace) } else { 0.0 };
        let gallop = (gait.gait - 1.0).max(0.0);
        let turning = (self.spin.y * anatomy.pace).clamp(-1.0, 1.0);
        let stride = gait.phase * tau;

        // The spine bends sideways with each step, and up and down in a gallop.
        aim[SPINE] = walks * gallop * 0.20 * (stride + 0.6).sin() - 0.10 * gait.crouch;
        aim[SPINE + 1] = walks * (1.0 - gallop) * 0.075 * (stride + 0.4).sin() - turning * 0.35;

        // The eyes stay on their target, and the neck shares the way there.
        let look = goal.look.normalize_or(self.ahead());
        let seen = level(places.turn[CHEST]).transpose() * Vec3A::from(look);
        let yaw = seen.x.atan2(-seen.z);
        // Nobody looks straight back over the shoulder.
        let yaw = if yaw.abs() > 2.4 { 0.0 } else { yaw.clamp(-1.35, 1.35) };
        let pitch = seen.y.clamp(-1.0, 1.0).asin().clamp(-0.9, 0.9);
        let ease = 1.0 - (-1.5 * dt / anatomy.pace).exp();
        self.gaze[0] += (yaw - self.gaze[0]) * ease;
        self.gaze[1] += (pitch - self.gaze[1]) * ease;
        let [mut yaw, mut pitch] = self.gaze;

        // When the body bobs, the neck keeps the head where it was.
        let calm = 1.0 - (-0.8 * dt / anatomy.pace).exp();
        self.bob[0] += (self.velocity.y - self.bob[0]) * calm;
        self.bob[1] = (self.bob[1] + (self.velocity.y - self.bob[0]) * dt) * (1.0 - calm);
        let dip = (self.bob[1] / (2.6 * anatomy.size)).clamp(-0.3, 0.3);

        let back = places.turn[CHEST].z_axis;
        let tilt = (-back.y).clamp(-1.0, 1.0).asin();
        let roll = places.turn[CHEST].x_axis.y.clamp(-1.0, 1.0).asin();
        let mut sum = tilt;
        if self.soar.is_some() {
            // In a steep turn the neck is on its side, so the way to the target is another one.
            let to = level(places.turn[CHEST]) * Vec3A::new(yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos());
            let to = places.turn[CHEST].transpose() * to;
            yaw = to.x.atan2(-to.z).clamp(-1.35, 1.35);
            pitch = to.y.clamp(-1.0, 1.0).asin().clamp(-0.9, 0.9);
            sum = 0.0;
        }
        aim[NECK] = lerp(-0.05, -0.60, flies) - dip + pitch * 0.25;
        aim[NECK + 1] = yaw * 0.32;
        aim[NECK + 2] = lerp(0.05, 0.22, flies) + pitch * 0.25;
        aim[NECK + 3] = yaw * 0.32;
        // The head is level, whatever the neck does.
        sum += aim[NECK] + aim[NECK + 2];
        aim[HEAD] = (pitch * 0.9 - sum).clamp(-0.7, 0.8);
        aim[HEAD + 1] = yaw * 0.36;
        aim[HEAD + 2] = (roll * 0.8).clamp(-0.6, 0.6);

        // A wave runs down the tail with the steps, and it swings out of turns.
        for part in 0..4 {
            let i = part as f32;
            let sway = walks * (1.0 - 0.6 * gallop) * [0.05, 0.08, 0.10, 0.12][part] * (stride + 0.4 - 1.1 * i).sin();
            let up = self.will[will::TAIL_UP] * flies * [0.45, 0.35, 0.2, 0.1][part];
            let side = self.will[will::TAIL_RIGHT] * flies * [0.45, 0.35, 0.25, 0.15][part];
            let hop = walks * gallop * 0.10 * (stride - 0.8 * i).sin();
            aim[TAIL + 2 * part] = up + hop + [0.10, 0.10, 0.06, 0.04][part] * flies + 0.06 * gait.crouch;
            aim[TAIL + 2 * part + 1] = side + sway + turning * 0.16;
        }
        self.writhes(anatomy, &mut aim);
        aim
    }

    /// Uses up the reserve, or fills it. It `lasts` and comes back in so many seconds.
    pub(crate) fn tire_with(&mut self, goal: &Goal, [lasts, returns]: [f32; 2], dt: f32) {
        let legs = if self.mode == Mode::Ground && goal.effort > STEADY { 0.25 * self.legs.gait } else { 0.0 };
        let used = self.power.max(legs);
        let change = if used > STEADY { -(used - STEADY) / (1.0 - STEADY) / lasts } else { (1.0 - used / STEADY) / returns };
        self.reserve = (self.reserve + change * dt).clamp(0.0, 1.0);
    }
}

/// How the trunk as a whole is turned.
fn middle(places: &Places) -> Mat3A {
    let up = (places.turn[PELVIS].y_axis + places.turn[CHEST].y_axis).normalize_or(Vec3A::Y);
    let back = places.turn[PELVIS].z_axis + places.turn[CHEST].z_axis;
    let right = up.cross(back).normalize_or(Vec3A::X);
    Mat3A::from_cols(right, up, right.cross(up))
}

fn stops(i: usize) -> [f32; 2] {
    match i {
        SPINE..NECK => [-0.5, 0.5],
        NECK..HEAD => [-0.9, 0.9],
        HEAD..TAIL => [-1.1, 1.1],
        TAIL..19 => [-0.8, 0.8],
        _ => match (i - WING[0]) % 4 {
            0 => FLAP_STOPS,
            1 => [-1.0, 1.4],
            2 => [-0.9, 1.1],
            _ => [-0.7, 0.75],
        },
    }
}
