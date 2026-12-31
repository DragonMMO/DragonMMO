//! The exercises: where dragons start, what they are told, and how well they did.

use dragon_core::glam::{DVec3, Quat, Vec3, Vec3A};
use dragon_core::{lerp, smoothstep};
use flight::anatomy::CHEST;
use flight::anatomy::{ADULT, SCALE};
use flight::dragon::{CALM, RANGES, STEADY, WILLS, will};
use flight::mind::{SENSES, sense, wants};
use flight::pilot::{CRUISE, climb, deepest, next, unit};
use flight::{Anatomy, Around, Dragon, Floor, Goal, Mode, Steer};

/// Random numbers.
#[derive(Clone)]
pub struct Dice(pub u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.roll() % n as u64) as usize
    }
    pub fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * (self.roll() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.between(0.0, 1.0) < p
    }
    /// A number around 0, mostly between -1 and 1.
    pub fn bell(&mut self) -> f32 {
        let far = (-2.0 * self.between(1e-7, 1.0).ln()).sqrt();
        far * (std::f32::consts::TAU * self.between(0.0, 1.0)).cos()
    }
    fn way(&mut self) -> Vec3 {
        Vec3::new(self.bell(), self.bell(), self.bell())
    }
}

/// The ground below, level or on a slope.
#[derive(Clone)]
pub struct Hill {
    pub up: Vec3,
}

impl Hill {
    pub fn level() -> Self {
        Self { up: Vec3::Y }
    }

    fn sloping(dice: &mut Dice, steep: f32) -> Self {
        Self { up: (Vec3::Y + dice.way().with_y(0.0) * steep).normalize() }
    }
}

impl Around for Hill {
    fn floor(&self, p: DVec3) -> Floor {
        let height = -(p.x as f32 * self.up.x + p.z as f32 * self.up.z) / self.up.y;
        Floor { height: f64::from(height), up: self.up }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Task {
    /// Fly with exactly this velocity.
    Follow,
    /// Do what a player asks for.
    Steer,
    Land,
    Leap,
}
pub const TASKS: usize = 4;

/// How a step ended.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum End {
    /// It goes on.
    No,
    /// The time is over, but it could have gone on.
    Time,
    Crash,
    Landed,
}

/// One dragon and its exercise.
pub struct Pupil {
    pub dice: Dice,
    pub anatomy: Anatomy,
    pub dragon: Dragon,
    hill: Hill,
    pub task: Task,
    pub goal: Goal,
    steer: Steer,
    /// How the wish itself turns, in radians per second.
    drift: f32,
    /// A wish that is a plain velocity, as speed, rise, and heading.
    plain: [f32; 3],
    effort: f32,
    /// Decisions until the exercise is over, and until it is told something new.
    left: u32,
    next: u32,
    last: [f32; WILLS],
    /// How it flies and how it should, without the ups and downs of each wingbeat.
    calm: [Vec3; 2],
    /// Radians to the left that it still has to turn.
    off: f32,
    /// How far it was from doing what it is told.
    near: f32,
    /// How far its speed was from all that it is told, in units.
    far: f32,
    /// Sums of what the rewards are made of: how many, how well it followed, and each cost.
    pub parts: [f32; 10],
}

/// Radians from one heading to the other, more than 0 to the left.
fn turned(from: Vec3, to: Vec3) -> f32 {
    let (a, b) = (from.with_y(0.0), to.with_y(0.0));
    a.cross(b).y.atan2(a.dot(b))
}

/// How many ticks one decision lasts.
pub const HOLD: usize = 2;
/// Rewards are small, so that their sum is of a size that is easy to learn.
const SMALL: f32 = 0.1;

impl Pupil {
    pub fn new(seed: u64) -> Self {
        let anatomy = Anatomy::new(ADULT);
        let dragon = Dragon::flying(DVec3::Y * 100.0, Vec3::NEG_Z * 20.0, Quat::IDENTITY);
        let mut this = Self {
            dice: Dice(seed),
            anatomy,
            dragon,
            hill: Hill::level(),
            task: Task::Follow,
            goal: Goal::default(),
            steer: Steer::default(),
            drift: 0.0,
            plain: [0.0; 3],
            effort: 0.0,
            left: 0,
            next: 0,
            last: [0.0; WILLS],
            calm: [Vec3::ZERO; 2],
            off: 0.0,
            near: 0.0,
            far: 0.0,
            parts: [0.0; 10],
        };
        this.start();
        // Not all of them should end at the same time.
        this.left = this.dice.below(this.left as usize) as u32 + 1;
        this
    }

    pub fn senses(&self) -> [f32; SENSES] {
        sense(&self.dragon, &self.anatomy, &self.goal)
    }

    /// Begins a new exercise.
    pub fn start(&mut self) {
        let dice = &mut self.dice;
        // Heavy ones have the hardest time, and small ones have to react the fastest, so both practise more.
        let (least, most) = match dice.below(20) {
            0..7 => (0.25f32, 1.6f32),
            7..13 => (0.004, 0.02),
            _ => (0.004, 1.6),
        };
        let mass = dice.between(least.ln(), most.ln()).exp() * ADULT;
        self.anatomy = Anatomy::new(mass);
        let (unit, size) = (unit(&self.anatomy), self.anatomy.size);
        let steep = dice.between(0.05, 0.40);
        self.hill = if dice.chance(0.5) { Hill::sloping(dice, steep) } else { Hill::level() };
        self.task = [Task::Follow, Task::Steer, Task::Steer, Task::Land, Task::Leap][dice.below(5)];
        self.left = (dice.between(240.0, 480.0) * SCALE.sqrt()) as u32;
        self.last = [0.0; WILLS];
        let yaw = dice.between(-3.1, 3.1);
        if self.task == Task::Land {
            if dice.chance(0.4) {
                let steep = dice.between(0.1, 0.5);
                self.hill = Hill::sloping(dice, steep);
            }
            // An adult needs a long way to slow down.
            self.left = (self.left as f32 * (1.0 + 1.2 * self.anatomy.growth)) as u32;
        }
        let facing = Quat::from_rotation_y(yaw);
        self.plain[2] = yaw;
        if self.task == Task::Leap {
            self.leap(facing);
        } else {
            // Some begin in the middle of a dive. Hardly anyone would find out how good one feels.
            let dives = self.task != Task::Land && dice.chance(0.28);
            let down = if dives { dice.between(0.0, 1.3) } else { 0.0 };
            let high = match self.task {
                Task::Land => dice.between(2.5, 30.0),
                _ if dives => dice.between(80.0, 500.0),
                _ if dice.chance(0.3) => dice.between(6.0, 30.0),
                _ => dice.between(30.0, 400.0),
            };
            let wild = if dice.chance(0.12) { 3.0 } else { dice.between(0.2, 1.0) };
            let tilt = Quat::from_scaled_axis(dice.way() * Vec3::new(0.18, 0.12, 0.35) * wild);
            let facing = facing * Quat::from_rotation_x(-down);
            let speed = match self.task {
                Task::Land => dice.between(4.0, 9.0),
                _ if dives => dice.between(6.0, 17.0),
                _ => dice.between(4.0, 13.0),
            };
            let way = facing * (Vec3::NEG_Z + dice.way() * Vec3::new(0.10, 0.18, 0.0) * wild).normalize();
            let at = DVec3::Y * f64::from(high * size);
            let mut dragon = Dragon::flying(at, way * speed * unit, facing * tilt);
            dragon.spin = dice.way() * (0.25 * wild / self.anatomy.pace);
            dragon.beat = dice.between(0.0, 6.2);
            for i in 0..WILLS {
                let [low, high] = RANGES[i];
                dragon.will[i] = (CALM[i] + dice.bell() * (high - low) * 0.18).clamp(low, high);
            }
            let open = dice.between(0.55, 1.0);
            dragon.open = [open; 2];
            dragon.since = dice.between(0.0, 8.0);
            dragon.wants = dragon.will;
            self.dragon = dragon;
        }
        self.dragon.reserve = if self.dice.chance(0.1) { 0.0 } else { self.dice.between(0.2, 1.0) };
        self.told();
        let down = self.dragon.ahead().y;
        let speed = self.dragon.velocity.length() / unit;
        if matches!(self.task, Task::Follow | Task::Steer) && (down < -0.35 || speed > 13.0) {
            // Many go on like that. Others pull up and fly on level, still very fast.
            let on = match self.dice.below(10) {
                0..5 => 1.0,
                5..9 => 0.0,
                _ => return self.ready(),
            };
            let fast = self.dice.between(9.0, 16.0);
            (self.plain[0], self.plain[1]) = (fast, fast * down * on);
            self.steer = Steer { aim: Vec3::Y * down.clamp(-0.98, 0.98).asin() * on, ahead: 0.0, up: 0.0, ..self.steer };
            self.next = self.next.max(80);
        }
        self.ready();
    }

    fn ready(&mut self) {
        self.aim();
        self.calm = [self.dragon.velocity, self.goal.go];
        self.off = turned(self.calm[0], self.calm[1]);
    }

    /// Runs a little and jumps. It starts to fly once it is in the air.
    fn leap(&mut self, facing: Quat) {
        let ahead = facing * Vec3::NEG_Z;
        let dice = &mut self.dice;
        let fast = if dice.chance(0.3) { 0.0 } else { dice.between(0.4, 1.0) };
        let wait = if fast > 0.0 { dice.between(1.5, 5.0) * self.anatomy.pace / 0.32 } else { 0.1 };
        let floor = self.hill.floor(DVec3::ZERO);
        self.dragon = Dragon::standing(&self.anatomy, DVec3::Y * floor.height, ahead);
        let mut time = 0.0;
        while self.dragon.mode != Mode::Air && time < 12.0 * SCALE.sqrt() {
            let up = if time > wait { 1.0 } else { 0.0 };
            let goal = Steer { aim: ahead, walk: ahead * fast, ahead: 1.0, up, burst: true }.plan(&self.dragon, &self.anatomy).0;
            self.dragon.step(&self.anatomy, &self.hill, &goal);
            time += 1.0 / 60.0;
        }
    }

    /// Thinks of something new to ask for.
    fn told(&mut self) {
        let dice = &mut self.dice;
        self.next = (dice.between(25.0, 170.0) * SCALE.sqrt()) as u32;
        self.drift = if dice.chance(0.4) { dice.bell() * 0.25 / self.anatomy.pace } else { 0.0 };
        let fresh = self.dragon.mode == Mode::Air && self.dragon.since < 0.2;
        let turn = if fresh || dice.chance(0.3) { dice.bell() * 0.15 } else { dice.bell() * 1.1 };
        self.plain[2] += turn;
        self.effort = *[0.0, STEADY, 1.0].get(dice.below(3)).unwrap();
        let can = climb(&self.anatomy, self.effort) / unit(&self.anatomy);
        let speed = if dice.chance(0.6) { dice.between(6.0, 10.0) } else { dice.between(4.2, 15.0) };
        let rise = if dice.chance(0.5) { can * dice.between(0.3, 1.1) } else { -dice.between(0.3, 0.75) * dice.between(0.3, 1.0) * speed };
        self.plain[0] = speed;
        self.plain[1] = rise;

        let slope: f32 = match dice.below(10) {
            0..4 => dice.bell() * 0.08,
            4..7 => -dice.between(0.1, 1.2),
            _ => dice.between(0.1, 0.9),
        };
        let (mut ahead, mut up) =
            (*[0.0, 0.0, 1.0, 1.0, 1.0, -1.0].get(dice.below(6)).unwrap(), *[0.0, 0.0, 0.0, 0.0, 1.0, -1.0].get(dice.below(6)).unwrap());
        let mut burst = dice.chance(0.3);
        match self.task {
            Task::Land => (ahead, up, burst) = (0.0, -1.0, false),
            Task::Leap if fresh => {
                (ahead, up, burst) = (1.0, if dice.chance(0.6) { 1.0 } else { 0.0 }, dice.chance(0.8));
                self.next = (dice.between(90.0, 240.0) * SCALE.sqrt()) as u32;
            }
            _ => {}
        }
        let slope = if self.task == Task::Leap && fresh { dice.between(-0.05, 0.4) } else { slope };
        self.steer = Steer { aim: Vec3::Y * slope, walk: Vec3::ZERO, ahead, up, burst };
    }

    /// Turns what it is told into what it can do right now.
    fn aim(&mut self) {
        let heading = Quat::from_rotation_y(self.plain[2]) * Vec3::NEG_Z;
        if self.task == Task::Follow {
            let unit = unit(&self.anatomy);
            let [speed, rise, _] = self.plain;
            let rise = rise.max(deepest(self.dragon.above * self.anatomy.span / self.anatomy.size).min(0.2));
            let level = (speed * speed - rise * rise).max(1.0).sqrt();
            let [level, rise, far] = next(self.dragon.velocity / unit, level, rise);
            let go = (heading * level + Vec3::Y * rise) * unit;
            self.goal = Goal { go, look: go, effort: self.effort, ..Goal::default() };
            self.far = far;
            return;
        }
        let (sin, cos) = self.steer.aim.y.clamp(-1.4, 1.4).sin_cos();
        (self.goal, self.far) = Steer { aim: heading * cos + Vec3::Y * sin, ..self.steer }.plan(&self.dragon, &self.anatomy);
    }

    /// Does what was decided, and says how good that was.
    pub fn act(&mut self, answer: &[f32; WILLS]) -> (f32, End) {
        let unit = unit(&self.anatomy);
        let pace = self.anatomy.pace;
        self.dragon.wants = wants(answer);
        let mut before = self.dragon.velocity;
        let over = before.with_y(0.0).length() / unit;
        let mut hit = 0.0f32;
        for _ in 0..HOLD {
            if self.dragon.mode == Mode::Air {
                before = self.dragon.velocity;
            }
            self.dragon.step(&self.anatomy, &self.hill, &self.goal);
            hit = hit.max(self.dragon.hit);
        }
        let dragon = &self.dragon;
        let places = dragon.places(&self.anatomy);
        let turn = places.turn[CHEST];
        if !(dragon.position.is_finite() && dragon.velocity.is_finite() && dragon.spin.is_finite()) {
            return (0.0, End::Crash);
        }
        let upright = turn.y_axis.y;
        if dragon.mode != Mode::Air {
            // The feet have it now. How well did it come down?
            let sink = (-before.y / unit - 0.45).max(0.0) / 0.5;
            let fast = (before.with_y(0.0).length() / unit - 2.2).max(0.0) / 2.2;
            let crooked = (1.0 - upright).max(0.0) * 3.0;
            // Whoever is much too fast still gains by braking a little.
            let good = 0.7 * (-sink * sink - fast * fast - crooked).exp() + 0.3 * (1.0 - 0.45 * (sink + fast) - crooked).max(0.0);
            let wanted = if self.goal.land && self.steer.up < 0.0 && self.task != Task::Follow { 1.0 } else { 0.25 };
            // It has to be worth more than all that it could still earn in the air, or nobody would come down.
            let hard = ((before.with_y(0.0).length() / unit - 3.8) / 2.0).clamp(0.0, 1.0);
            return (SMALL * (120.0 * good * wanted - 40.0 * hard), End::Landed);
        }
        if hit > 0.5 * unit || dragon.spin.length() * pace > 7.0 || dragon.above < -0.02 {
            return (0.0, End::Crash);
        }

        let way = dragon.velocity;
        let speed = way.length() / unit;
        // The way it goes over a whole beat counts, not each stroke.
        let ease = 1.0 - (-(HOLD as f32) / 60.0 / (1.3 * pace)).exp();
        self.calm[0] += (way - self.calm[0]) * ease;
        self.calm[1] += (self.goal.go - self.calm[1]) * ease;
        let [is, wants] = self.calm.map(|v| v / unit);
        let miss = wants - is;
        let up = miss.y / (0.32 + 0.14 * wants.y.abs());
        // How far it still has to turn, and how far it should lean to do so without a slip.
        let off = turned(way, self.goal.go);
        // The way counts apart from speed and height. Otherwise it would pay to stop before a turn, and
        // nobody would mind how much height a turn costs.
        let [quick, wanted] = [is, wants].map(|v| v.with_y(0.0).length());
        let ahead = (quick - wanted) / (0.17 * wants.length().max(4.5));
        let near = ahead.hypot(up);
        let pull = (1.5 * off * speed / CRUISE).clamp(-1.2, 1.2) * smoothstep(2.5, 4.5, speed);
        let level = way.with_y(0.0).normalize_or(Vec3::NEG_Z);
        let lean = (Vec3::Y + Vec3::Y.cross(level) * pull).normalize();
        let crooked = Vec3::from(turn.y_axis - turn.z_axis * turn.z_axis.dot(lean.into())).normalize_or(Vec3::Y).distance(lean);
        let track = 0.36 * (-near * near * 0.8).exp()
            // Far away, each step nearer still counts.
            + 0.16 * (1.0 - near / 7.0).max(0.0)
            + 0.10 * (-off * off * 8.0).exp()
            + 0.18 * (1.0 - off.abs() / std::f32::consts::PI)
            + 0.18 * (-(crooked / 0.35).powi(2)).exp()
            // Whoever turns the right way is on a good way.
            + 6.0 * (self.off.abs() - off.abs()).clamp(-0.1, 0.1)
            + 1.5 * (self.near - near).clamp(-0.15, 0.15);
        self.near = near;
        let flow = turn.transpose() * Vec3A::from(way) / (speed * unit).max(0.5 * unit);
        let fast = smoothstep(3.0, 7.0, speed);
        let spin = places.spin(CHEST) * pace;
        let jumps: f32 = answer.iter().zip(&self.last).map(|(a, b)| (a - b) * (a - b)).sum();
        let tail = [will::TAIL_UP, will::TAIL_RIGHT].map(|i| (answer[i] - self.last[i]).powi(2)).iter().sum::<f32>();
        let will = &dragon.will;
        let large: f32 = answer.iter().map(|a| (a.abs() - 1.0).max(0.0).powi(2)).sum();
        let costs = [
            // Work is only a waste if nobody asked for it.
            lerp(0.40, 0.04, self.goal.effort.clamp(0.0, 1.0).sqrt()) * dragon.power,
            0.8 * flow.x * flow.x,
            lerp(0.05, 0.6, fast) * flow.y * flow.y,
            0.05 * spin.length_squared(),
            0.012 * jumps,
            0.02 * large,
            0.03 * (1.0 - upright),
            // Wings held high and a busy tail look nervous. Only for a landing, high wings are good brakes.
            if self.goal.land { 0.03 } else { 0.35 } * (will[will::RAISE] - 0.05).powi(2)
                + 0.12 * (will[will::TAIL_UP].powi(2) + will[will::TAIL_RIGHT].powi(2))
                + 0.04 * tail,
        ];
        let cost: f32 = costs.iter().sum();
        self.last = *answer;
        self.parts[0] += 1.0;
        self.parts[1] += track;
        self.parts[2..].iter_mut().zip(costs).for_each(|(sum, cost)| *sum += cost);

        self.left -= 1;
        self.next = self.next.saturating_sub(1);
        self.plain[2] += self.drift * HOLD as f32 / 60.0;
        // A dive takes a while. Each step towards it counts, and so does every moment near to it.
        let far = self.far;
        self.aim();
        let track = if self.task == Task::Land {
            // Each bit that it slows down over the ground counts, until it is slow enough.
            let slower = over.max(3.0) - (self.dragon.velocity.with_y(0.0).length() / unit).max(3.0);
            0.8 * track + 3.0 * slower.clamp(-0.1, 0.1)
        } else {
            track + (far - self.far).clamp(-0.5, 0.5) + 0.35 * (1.0 - self.far / 10.0).max(-0.5)
        };
        if self.next == 0 {
            self.told();
            self.aim();
        }
        self.off = turned(way, self.goal.go);
        ((track - cost) * SMALL, if self.left == 0 { End::Time } else { End::No })
    }
}
