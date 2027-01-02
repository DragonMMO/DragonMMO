//! Hear what the dragon does, independent of who controls it or which flight controller it uses.

use dragon_core::{TICK, lerp, smoothstep};
use flight::Anatomy;
use flight::anatomy::{GRAVITY, HATCHLING, SCALE, WING, size_of};
use glam::{DVec3, Vec3};
use protocol::combat::{Bite, Side};
use protocol::{Dragon, Limb, Mode, Snapshot};
use world::island::Island;
use world::trunks::Trunks;

use super::{Cue, Events, Play, Sound, Source};

/// Seconds until a dragon that cried in pain can do it again.
const CRIES: f64 = 7.0;

/// More weight lowers both the footfalls and the voice. Distances scale with the model.
pub(super) struct Body {
    source: Source,
    pub rate: f32,
    pub gain: f32,
}

impl Body {
    pub fn new(dragon: &Dragon) -> Self {
        let size = size_of(dragon.mass);
        let young = smoothstep(SCALE, size_of(HATCHLING), size);
        Self {
            source: Source::Dragon { id: dragon.id, at: dragon.pose.position, offset: dragon.pose.ahead() * size * 1.4, size },
            rate: lerp(0.91, 1.19, young),
            gain: lerp(1.0, 0.81, young),
        }
    }

    pub fn at(&self, offset: Vec3) -> Source {
        let mut source = self.source;
        if let Source::Dragon { offset: here, .. } = &mut source {
            *here = offset;
        }
        source
    }

    fn play(&self, events: &mut Events, cue: Cue, gain: f32) -> Play {
        events.play(self.source, cue, gain * self.gain, self.rate)
    }
}

fn angle(dragon: &Dragon) -> f32 {
    let [a, b] = WING;
    (dragon.pose.angles[a] + dragon.pose.angles[b]) * 0.5
}

fn feet_down(dragon: &Dragon) -> bool {
    dragon.pose.feet.iter().any(|foot| foot.down >= 0.5)
}

/// The paws that touch down now. Those which do that together share the weight of the same stride.
fn steps(events: &mut Events, body: &Body, island: &Island, old: &Dragon, now: &Dragon, run: f32) {
    // Claws in the skin of another dragon make no sound on the ground.
    let first = match now.fight.clinch {
        Some(_) if now.pose.mode == Mode::Air => return,
        Some(clinch) if clinch.holds || clinch.side == Side::Front => 2,
        _ => 0,
    };
    let steps = now.pose.feet.iter().enumerate().skip(first).filter(|(i, foot)| old.pose.feet[*i].down < 0.5 && foot.down >= 0.5);
    let gain = (0.155 + 0.245 * smoothstep(0.05, 3.1, run)) / (steps.clone().count().max(1) as f32).sqrt();
    for (leg, foot) in steps {
        let cue = surface(island, now.pose.position + foot.at.as_dvec3());
        let weight = if leg < 2 { 0.91 } else { 1.0 };
        events.play(body.at(foot.at), cue, gain * weight * body.gain, body.rate / weight.sqrt());
    }
}

/// The material under this particular paw. Rocks and the nest floor sit on top of the soil map.
fn surface(island: &Island, at: DVec3) -> Cue {
    if island.in_cave(at + DVec3::Y * 0.25) {
        return Cue::Stone;
    }
    if island.water(at.x, at.z).is_some_and(|level| f64::from(level) >= at.y - 0.08) {
        return Cue::Wade;
    }
    if at.y > f64::from(island.bare_height(at.x, at.z)) + 0.16 {
        return Cue::Stone;
    }
    let [grass, moss, soil, mud, pebbles, sand, rock, earth] = island.ground(at.x, at.z);
    let choices = [
        (grass.saturating_add(moss), Cue::Turf),
        (soil, Cue::Litter),
        (mud, Cue::Mud),
        (pebbles, Cue::Grit),
        (sand, Cue::Sand),
        (rock, Cue::Stone),
        (earth, Cue::Earth),
    ];
    choices.into_iter().max_by_key(|item| item.0).unwrap().1
}

pub(super) struct Track {
    /// Extreme since the last reversal. A tiny adjustment to a glide is not a wingbeat.
    extreme: f32,
    down: bool,
    next_sweep: f64,
    next_impact: f64,
    /// How hard the last one was, in units.
    impact: f32,
    next_scrape: f64,
    next_blow: f64,
    next_strain: f64,
    next_pass: f64,
    passing: bool,
    next_adjust: f64,
    next_step: f64,
    jaw_rise: f32,
    quiet_until: f64,
    next_ignite: f64,
    call: Option<(f64, Play)>,
    /// The same for a cry of pain. It never makes a player wait with a call.
    cry: Option<(f64, Play)>,
}

impl Track {
    pub fn new(dragon: &Dragon) -> Self {
        Self {
            extreme: angle(dragon),
            down: false,
            next_sweep: 0.0,
            next_impact: 0.0,
            impact: 0.0,
            next_scrape: 0.0,
            next_blow: 0.0,
            next_strain: 0.0,
            next_pass: 0.0,
            passing: false,
            next_adjust: 0.0,
            next_step: 0.0,
            jaw_rise: 0.0,
            quiet_until: 0.0,
            next_ignite: 0.0,
            call: None,
            cry: None,
        }
    }

    #[expect(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        events: &mut Events,
        (opens_at, again): (f32, f64),
        island: &Island,
        trees: &Trunks,
        old: &Dragon,
        now: &Dragon,
        flames: [bool; 2],
        time: f64,
    ) {
        let body = Body::new(now);
        let size = size_of(now.mass);
        // Even a short puff between pictures must catch. The jet itself follows the drawn mouth.
        if now.breath.length() >= opens_at {
            if old.breath.length() < opens_at && time >= self.next_ignite {
                events.play(body.at(now.pose.ahead() * 4.5 * size), Cue::Ignite, 0.56 * body.gain, body.rate);
                self.next_ignite = time + 0.35;
            }
            self.quiet_until = self.quiet_until.max(time + 0.38);
        }
        let unit = (GRAVITY * size).sqrt();
        let run = now.velocity.with_y(0.0).length() / unit;
        let hit = now.hit.max(-old.velocity.y) / unit;
        let at = now.pose.position;
        let open = |d: &Dragon| (d.pose.open[0] + d.pose.open[1]) * 0.5;
        if open(old) < 0.28 && open(now) >= 0.28 {
            body.play(events, Cue::Open, 0.31);
        } else if open(old) >= 0.33 && open(now) < 0.33 {
            body.play(events, Cue::Fold, 0.24);
        }

        self.fight(events, &body, old, now, flames, (time, again));
        if old.fight.hurls == Vec3::ZERO && now.fight.hurls != Vec3::ZERO {
            // It sucks in the air for a ball of fire, and holds its breath until that is gone.
            events.play(body.at(now.pose.ahead() * 4.5 * size), Cue::Inhale, 0.34 * body.gain, 1.12 * body.rate);
        }
        if now.fight.hurls != Vec3::ZERO {
            self.quiet_until = self.quiet_until.max(time + 0.8);
            // One hears that there won't be more of it.
            if old.fight.hurls.length() < 0.999 && now.fight.hurls.length() >= 0.999 {
                events.play(body.at(now.pose.ahead() * 4.5 * size), Cue::Ignite, 0.36 * body.gain, 1.45 * body.rate);
            }
        }

        // The same landing mustn't also fire four steps and a wall impact.
        if old.pose.mode != now.pose.mode {
            self.passing = false;
            self.next_step = time + 0.18;
            self.next_impact = time + 0.32;
            self.extreme = angle(now);
            self.down = false;
            match (old.pose.mode, now.pose.mode) {
                (Mode::Ground, Mode::Air) => {
                    if now.velocity.y > 0.0 {
                        body.play(events, Cue::Leap, 0.49);
                        self.grunt(events, &body, time, 0.22);
                    }
                }
                // It landed before that, and only runs on.
                (Mode::Air, Mode::Ground) if feet_down(old) && hit < 0.3 => {}
                (Mode::Air, Mode::Ground) => {
                    let force = smoothstep(0.1, 2.3, hit + run * 0.22);
                    let paw = now.pose.feet.iter().find(|foot| foot.down > 0.5).unwrap_or(&now.pose.feet[0]);
                    body.play(events, Cue::Land, 0.35 + 0.45 * force);
                    body.play(events, surface(island, at + paw.at.as_dvec3()), 0.28 + 0.12 * force);
                    if hit > 1.0 {
                        self.grunt(events, &body, time, 0.24);
                    }
                }
                (Mode::Air, Mode::Water) => {
                    body.play(events, Cue::Splash, 0.49 + 0.37 * smoothstep(0.1, 2.0, hit + run * 0.16));
                    let heavy = smoothstep(3.0, 14.0, hit);
                    if heavy > 0.0 {
                        // The water closes over it.
                        events.play(body.at(now.touch.at), Cue::Splash, 0.7 * heavy * body.gain, 0.7 * body.rate);
                        events.play(body.source, Cue::Land, 0.6 * heavy * body.gain, 0.7 * body.rate);
                    }
                }
                (Mode::Water, Mode::Air) => {
                    body.play(events, Cue::Release, 0.59);
                    self.grunt(events, &body, time, 0.23);
                }
                _ => {
                    body.play(events, Cue::Wade, 0.36);
                    body.play(events, Cue::Paddle, 0.26);
                }
            }
            return;
        }

        self.collide(events, &body, island, trees, now, time);

        if old.drinks || now.drinks {
            self.drink(events, &body, old, now, time);
        }

        match now.pose.mode {
            Mode::Ground if time >= self.next_step => {
                // Hatchlings shuffle their folded wings when resting. Opening to leap is much faster.
                if run < 0.25 && open(old) < 0.025 && open(now) >= 0.025 && open(now) - open(old) < 0.008 && time > self.next_adjust {
                    body.play(events, Cue::Adjust, 0.093);
                    self.next_adjust = time + 3.5;
                }
                steps(events, &body, island, old, now, run);
            }
            Mode::Air => {
                // Whoever lands fast runs before it walks. While it slides, only that can be heard.
                if now.touch.out == Vec3::ZERO {
                    steps(events, &body, island, old, now, run);
                }
                // Look a fraction of a second ahead, so the centre of the rush passes the ear
                // as the wing clears the obstacle. Only the first close approach makes a sound.
                let ahead = at + (now.velocity * 0.38).as_dvec3();
                let reach = now.pose.turn * Vec3::X * size * open(now) * 6.7;
                let pass = [reach, -reach]
                    .map(|offset| ahead + offset.as_dvec3())
                    .into_iter()
                    .find(|p| run > 5.0 && (p.y < f64::from(island.height(p.x, p.z)) + 2.5 || trees.near(*p).is_some()));
                if let Some(point) = pass
                    && !self.passing
                    && time >= self.next_pass
                {
                    events.play(Source::Place(point), Cue::Pass, 0.14 + 0.18 * smoothstep(5.0, 12.0, run), body.rate);
                    self.next_pass = time + 1.2;
                }
                self.passing = pass.is_some();
                let arm = angle(now);
                let speed = (arm - angle(old)).abs() / TICK as f32 * size.sqrt();
                self.extreme = if self.down { self.extreme.min(arm) } else { self.extreme.max(arm) };
                let travel = (arm - self.extreme).abs();
                if travel > 0.235 && speed > 0.53 && time >= self.next_sweep {
                    self.down = !self.down;
                    self.extreme = arm;
                    self.next_sweep = time + 0.18;
                    let strength = smoothstep(0.4, 4.2, speed) * 0.67 + smoothstep(0.3, 1.0, now.pose.effort) * 0.33;
                    if self.down {
                        body.play(events, Cue::Stroke, 0.21 + 0.45 * strength);
                    } else {
                        body.play(events, Cue::Recover, 0.08 + 0.16 * strength);
                    }
                }
                // The wings load up in a pull-out or a hard bank, even without flapping.
                if time >= self.next_strain && old.pose.load < 1.56 && now.pose.load >= 1.56 && run > 7.7 {
                    body.play(events, Cue::Strain, 0.21);
                    self.next_strain = time + 3.0;
                }
            }
            Mode::Water if time >= self.next_step && run > 0.09 && (old.paddle < 0.5) != (now.paddle < 0.5) => {
                let foot = &now.pose.feet[usize::from(now.paddle < 0.5)];
                // Most of the stroke is submerged. Only some paws break the surface.
                let gain = 0.068 + 0.117 * smoothstep(0.09, 0.9, run);
                events.play(body.at(foot.at), Cue::Paddle, gain * body.gain, body.rate);
                self.next_step = time + 0.29 + 0.23 * f64::from(events.random());
            }
            _ => {}
        }
    }

    /// The land that it hits, and whatever it slides over after that.
    fn collide(&mut self, events: &mut Events, body: &Body, island: &Island, trees: &Trunks, now: &Dragon, time: f64) {
        let size = size_of(now.mass);
        let hit = now.hit / (GRAVITY * size).sqrt();
        let at = now.pose.position;
        let there = at + now.touch.at.as_dvec3();
        let tree = || {
            let near = [0.0, 2.0, 5.0, -4.0].map(|d| at + (now.pose.ahead() * size * d).as_dvec3());
            near.into_iter().chain([there]).any(|p| trees.near(p).is_some())
        };
        // Feet touch the ground softer than bodies.
        let feet = now.pose.mode == Mode::Air && !now.tumbles && feet_down(now);
        let least = if feet { 0.3 } else { 0.8 };
        if hit > least && (time >= self.next_impact || hit > 1.5 * self.impact) {
            let (force, heavy) = (smoothstep(least, 4.5, hit), smoothstep(3.5, 14.0, hit));
            let tree = tree();
            let deep = body.rate * lerp(1.0, 0.80, heavy);
            events.play(
                body.at(now.touch.at),
                match (tree, feet) {
                    (true, _) => Cue::Branches,
                    (_, true) => Cue::Land,
                    _ => Cue::Strike,
                },
                (0.30 + 0.48 * force) * body.gain,
                deep,
            );
            // The weight of the body behind that, and what breaks loose there.
            if heavy > 0.0 {
                events.play(body.source, Cue::Land, (0.25 + 0.55 * heavy) * body.gain, 0.92 * deep);
                body.play(events, Cue::Fold, 0.35 * heavy);
            }
            if now.touch.out != Vec3::ZERO && force > 0.1 {
                let cue = if tree { Cue::Litter } else { surface(island, there) };
                events.play(body.at(now.touch.at), cue, (0.18 + 0.20 * force + 0.24 * heavy) * body.gain, 0.86 * deep);
            }
            if heavy > 0.15 {
                self.quiet_until = self.quiet_until.min(time);
            }
            if force > 0.3 {
                self.grunt(events, body, time, 0.33 + 0.27 * heavy);
            }
            (self.next_impact, self.impact) = (time + 0.59, hit);
            self.next_scrape = time + 0.16;
            return;
        }
        let slides = now.touch.slides.length() / (GRAVITY * size).sqrt();
        if now.pose.mode == Mode::Air && now.touch.out != Vec3::ZERO && slides > 1.6 && time >= self.next_scrape {
            let cue = if tree() { Cue::Litter } else { surface(island, there) };
            let gain = 0.10 + 0.24 * smoothstep(1.6, 9.0, slides);
            let rate = (0.70 + 0.12 * events.random()) * body.rate;
            events.play(body.at(now.touch.at), cue, gain * body.gain, rate);
            self.next_scrape = time + 0.10 + 0.08 * f64::from(events.random());
        }
    }

    /// Bites and claws that hit it, jaws and paws that shoot ahead, a snap, and roars at somebody.
    fn fight(
        &mut self,
        events: &mut Events,
        body: &Body,
        old: &Dragon,
        now: &Dragon,
        [burned, burns]: [bool; 2],
        (time, again): (f64, f64),
    ) {
        let (before, fight) = (&old.fight, &now.fight);
        if let Some(blow) = fight.blow.filter(|blow| before.blow.is_none_or(|old| old.count != blow.count)) {
            let force = smoothstep(0.02, 0.3, blow.harm);
            if time >= self.next_blow {
                events.play(body.at(blow.at), Cue::Strike, (0.30 + 0.40 * force) * body.gain, body.rate);
                if let Some(scratch) = blow.scratch {
                    // Claws rip over scales.
                    let (gain, rate) = if scratch.both { (0.62, 1.12) } else { (0.40, 1.45) };
                    events.play(body.at(blow.at), Cue::Strain, gain * body.gain, rate * body.rate);
                } else {
                    // The jaws of the other one shut.
                    events.play(body.at(blow.at), Cue::Fold, 0.40 * body.gain, 1.5 * body.rate);
                }
                self.next_blow = time + 0.12;
            }
            self.quiet_until = self.quiet_until.min(time);
            self.grunt(events, body, time, 0.34 + 0.24 * force);
        }
        if burns {
            if !burned {
                // It catches fire with a deep blow.
                body.play(events, Cue::Ignite, 0.62 * body.rate.min(1.0));
                self.cry(events, now, time);
            }
            self.grunt(events, body, time, 0.34);
        }
        if fight.bite == Bite::Lunges && before.bite != Bite::Lunges {
            body.play(events, Cue::Recover, 0.36);
        }
        let rides = fight.clinch.is_some_and(|clinch| clinch.holds && clinch.side == Side::Back);
        if fight.claws.bite == Bite::Winds && before.claws.bite != Bite::Winds && rides {
            // Its wings go up, and it takes a deep breath.
            body.play(events, Cue::Recover, 0.42);
            self.quiet_until = self.quiet_until.min(time);
            self.grunt(events, body, time, 0.52);
        }
        if fight.claws.bite == Bite::Lunges && before.claws.bite != Bite::Lunges {
            // The paw goes through the air.
            events.play(body.source, Cue::Recover, 0.44 * body.gain, 1.35 * body.rate);
        }
        if before.snaps && !fight.snaps {
            if fight.clinch.is_some() {
                body.play(events, Cue::Stroke, 0.74);
            } else {
                // One beat, deeper and harder than all others, and then the air rushes past.
                events.play(body.source, Cue::Stroke, 0.92 * body.gain, 0.80 * body.rate);
                events.play(body.source, Cue::Pass, 0.46 * body.gain, 1.22 * body.rate);
            }
        }
        if fight.calls > before.calls {
            self.call(events, now, time, again);
        }
        match (before.clinch, fight.clinch) {
            // Claws catch, and two bodies hit each other.
            (None, Some(clinch)) => {
                body.play(events, Cue::Strike, if clinch.holds { 0.62 } else { 0.40 });
                body.play(events, Cue::Land, 0.42);
                self.grunt(events, body, time, 0.40);
            }
            (Some(old), Some(new)) if new.jerks > old.jerks => {
                body.play(events, Cue::Strain, 0.42);
                self.quiet_until = self.quiet_until.min(time);
                self.grunt(events, body, time, 0.46);
            }
            (Some(_), None) => {
                body.play(events, Cue::Release, 0.30);
                body.play(events, Cue::Stroke, 0.55);
            }
            _ => {}
        }
    }

    fn grunt(&mut self, events: &mut Events, body: &Body, time: f64, gain: f32) {
        if time >= self.quiet_until {
            body.play(events, Cue::Effort, gain);
            self.quiet_until = time + 1.6;
        }
    }

    /// Count only openings with food already in the jaws. Taking it from a paw isn't a chew.
    pub fn meal(&mut self, events: &mut Events, old: &Dragon, now: &Dragon, snapshot: &Snapshot) {
        let (cue, gain, pause) = if old.pose.gulp == 0.0 && now.pose.gulp > 0.0 {
            self.jaw_rise = 0.0;
            (Cue::Swallow, 0.48, 0.75)
        } else {
            let change = now.pose.gape - old.pose.gape;
            if change == 0.0 {
                return;
            }
            // From the first gulp on, the jaws only close behind the food. And after each bite they press once more, softly.
            let chewing = now.pose.gulp == 0.0
                && snapshot.animals.iter().filter_map(|s| s.loose).any(|s| s.held == Some((now.id, Limb::Jaws)) && s.gone < 0.5);
            if !chewing {
                self.jaw_rise = 0.0;
                return;
            }
            if change > 0.0 {
                self.jaw_rise += change;
                return;
            }
            if std::mem::take(&mut self.jaw_rise) < 0.12 {
                return;
            }
            (Cue::Chomp, 0.52, 0.35)
        };
        let body = Body::new(now);
        let (mouth, _) = now.pose.hold(&Anatomy::new(now.mass), Limb::Jaws);
        events.play(body.at(mouth), cue, gain * body.gain, body.rate);
        self.quiet_until = self.quiet_until.max(snapshot.time + pause);
    }

    /// Lips that dip into the water and come out again, and the gulps between that.
    fn drink(&mut self, events: &mut Events, body: &Body, old: &Dragon, now: &Dragon, time: f64) {
        let anatomy = Anatomy::new(now.mass);
        let at = |dragon: &Dragon| dragon.wet(&anatomy).map(|at| (at - dragon.pose.position).as_vec3());
        let (cue, gain, rate, lips) = match (at(old), at(now)) {
            (None, Some(lips)) => (Cue::Paddle, 0.12, 1.12, lips),
            (Some(lips), None) => (Cue::Release, 0.09, 1.20, lips),
            (Some(_), Some(lips)) if now.pose.gulps[0].floor() > old.pose.gulps[0].floor() => (Cue::Paddle, 0.055, 1.35, lips),
            _ => return,
        };
        events.play(body.at(lips), cue, gain * body.gain, body.rate * rate);
        // Nobody breathes with the mouth in the water.
        self.quiet_until = self.quiet_until.max(time + 0.5);
    }

    pub fn breathe(&mut self, events: &mut Events, dragon: &Dragon, time: f64, before: f32, phase: f32, effort: f32) {
        if time < self.quiet_until {
            return;
        }
        let hard = effort.max(0.64 * (1.0 - dragon.reserve));
        let body = Body::new(dragon);
        let rate = body.rate * (1.0 + 0.29 * effort);
        // The rig fills the chest faster than it empties it.
        let (cue, gain) = if before < 0.42 && phase >= 0.42 {
            if hard > 0.58 { (Cue::Pant, 0.14 + 0.11 * hard) } else { (Cue::Breathe, 0.14 + 0.13 * hard) }
        } else if phase < before {
            (Cue::Inhale, 0.067 + 0.062 * hard)
        } else {
            return;
        };
        events.play(body.at(dragon.pose.ahead() * 4.5 * size_of(dragon.mass)), cue, gain * body.gain, rate);
    }

    /// How ready it is to call again, from 0 to 1.
    /// It takes so many seconds from one call to the next one.
    pub fn voice(&self, time: f64, again: f64) -> f32 {
        self.call.map_or(1.0, |(start, _)| ((time - start) / again).clamp(0.0, 1.0) as f32)
    }

    pub fn call(&mut self, events: &mut Events, dragon: &Dragon, time: f64, again: f64) {
        if self.voice(time, again) < 1.0 {
            return;
        }
        let body = Body::new(dragon);
        let young = dragon.mass < 2.5 * HATCHLING;
        let cue = if young { Cue::Young } else { Cue::Roar };
        let rate = if young { body.rate * 0.88 } else { body.rate };
        let play = events.play(body.at(dragon.pose.ahead() * 4.5 * size_of(dragon.mass)), cue, 0.74 * body.gain, rate);
        self.call = Some((time, play));
        self.quiet_until = time + if young { 2.4 } else { 5.0 };
    }

    /// Shorter and higher than a call.
    fn cry(&mut self, events: &mut Events, dragon: &Dragon, time: f64) {
        if self.call.or(self.cry).is_some_and(|(start, _)| time - start < 3.0) || self.cry.is_some_and(|(start, _)| time - start < CRIES) {
            return;
        }
        let body = Body::new(dragon);
        let young = dragon.mass < 2.5 * HATCHLING;
        let (cue, rate) = if young { (Cue::Young, 1.02) } else { (Cue::Roar, 1.27) };
        let play = events.play(body.at(dragon.pose.ahead() * 4.5 * size_of(dragon.mass)), cue, 0.52 * body.gain, rate * body.rate);
        self.cry = Some((time, play));
        self.quiet_until = time + 2.4;
    }

    /// How wide its voice opens the mouth, from 0 to 1.
    pub fn mouth(&self, time: f64) -> f32 {
        let of = |voice: Option<(f64, Play)>| voice.map_or(0.0, |(start, play)| Self::opens((time - start) as f32 * play.rate, play));
        of(self.call).max(of(self.cry))
    }

    fn opens(t: f32, play: Play) -> f32 {
        let (rise, peak, end) = match (play.sound, play.take) {
            (Sound::Cue(Cue::Young), 0) => (0.25, 1.30, 1.92),
            (Sound::Cue(Cue::Young), _) => {
                let bark = smoothstep(0.08, 0.29, t) * smoothstep(0.62, 0.37, t);
                let cry = smoothstep(0.49, 0.91, t) * smoothstep(2.11, 1.53, t);
                return (0.75 * bark).max(cry);
            }
            (Sound::Cue(Cue::Roar), 0) => (0.51, 2.57, 3.71),
            _ => (0.76, 2.17, 3.04),
        };
        smoothstep(0.0, rise, t) * smoothstep(end, peak, t)
    }

    /// Nearby birds fall quiet when the dragon calls, and return a little at a time.
    pub fn startled(&self, point: DVec3, time: f64) -> f32 {
        let Some((start, Play { source: Source::Dragon { at, .. }, .. })) = self.call else { return 0.0 };
        smoothstep(170.0, 30.0, point.distance(at) as f32) * smoothstep(12.0, 4.0, (time - start) as f32)
    }
}
