//! Effects: what is on a dragon for a while, such as fire.
//!
//! What each one does is said in `ontology/data/effects`, and nothing here knows one by its name. Whatever gives an effect
//! only calls [`Effects::give`] or [`Effects::gets`]. The system `endure` begins them, lets them go on and ends them. Other
//! systems ask [`Effects::times`], [`Effects::stops`] and [`Effects::is`], and never for an effect.

use defs::{Act, Again, ChangeLimit, Changeable, Effect, Give, MeasureName, Motion, Pool, Tag, When};
use dragon_core::TICK;
use flight::Mode;
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::combat::HEALTH;
use crate::components::{BreathReserve, Effects, Fighter, Needs};
use crate::when::{Seen, Tags};

/// An effect that is on a dragon.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Running {
    /// Its place in the list of effects.
    pub which: u32,
    /// How many times as much it does as its entry says.
    pub power: f32,
    /// Seconds until it is over.
    pub left: f32,
}

/// What all effects of a dragon add up to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Sums {
    times: [f32; Changeable::ALL.len()],
    stops: [bool; Act::ALL.len()],
    tags: Tags,
}

impl Default for Sums {
    fn default() -> Self {
        Self { times: [1.0; Changeable::ALL.len()], stops: [false; Act::ALL.len()], tags: Tags::default() }
    }
}

/// How much of something comes or goes in a tick, as a share of all that a dragon can have. By [`Pool`].
pub(crate) type Flows = [f32; Pool::ALL.len()];

/// What is known about a dragon, apart from its effects.
pub(crate) fn look(body: &Body, fighter: &Fighter, needs: &Needs, breath: &BreathReserve, height: f32, hour: f64) -> Seen {
    let Body { anatomy, dragon, .. } = body;
    let motion = match dragon.mode {
        Mode::Ground => Motion::Ground,
        Mode::Air => Motion::Air,
        Mode::Water => Motion::Water,
    };
    let measures = MeasureName::ALL.map(|of| match of {
        MeasureName::Health => fighter.life,
        MeasureName::Food => needs.fed,
        MeasureName::Water => needs.water,
        MeasureName::Fire => breath.fuel,
        MeasureName::Strength => dragon.reserve,
        MeasureName::Speed => dragon.velocity.length(),
        MeasureName::Height => height,
        MeasureName::Weight => anatomy.mass,
    });
    Seen { motion, measures, tags: Tags::default().with(Tag::Beaten, fighter.beaten), hour: hour as f32 }
}

impl Effects {
    /// Puts an effect on a dragon, as strong as `power` says. It begins with the next tick.
    pub fn give(&mut self, which: u32, power: f32) {
        self.given.push((which, power));
    }

    /// The same with all that something gives, such as an attack.
    pub fn gets(&mut self, all: &[Give], power: f32) {
        all.iter().for_each(|one| self.give(one.effect, one.power * power));
    }

    /// How many times as much there is of something because of all effects.
    pub fn times(&self, what: Changeable) -> f32 {
        self.sums.times[what as usize]
    }

    /// Whether an effect keeps a dragon from doing something.
    pub fn stops(&self, act: Act) -> bool {
        self.sums.stops[act as usize]
    }

    /// Whether an effect makes a dragon something, such as burning.
    #[cfg(test)]
    pub fn is(&self, tag: Tag) -> bool {
        self.sums.tags.has(tag)
    }

    /// All that are there, and those that have just been given.
    pub fn shown(&self) -> Vec<protocol::Effect> {
        let mut all: Vec<_> = self.running.iter().map(|&Running { which, power, left }| protocol::Effect { which, power, left }).collect();
        for &(which, power) in &self.given {
            if all.iter().all(|one| one.which != which) {
                all.push(protocol::Effect { which, power, left: 0.0 });
            }
        }
        all
    }

    /// A tick goes by. Gives what comes and goes in it.
    pub fn go_on(&mut self, all: &[Effect], limits: &[ChangeLimit], seen: Seen) -> Flows {
        for (which, power) in std::mem::take(&mut self.given) {
            self.begin(all, which, power);
        }
        let of = |one: &Running| &all[one.which as usize];
        let seen = Seen { tags: self.tags(all).and(seen.tags), ..seen };
        let fits = |when: &When| seen.fits(when);
        let mut next = Vec::new();
        self.running.retain_mut(|one| {
            let effect = of(one);
            let faster: f32 =
                effect.passes_faster.iter().filter(|hurry| hurry.whenever.iter().all(fits)).map(|hurry| hurry.faster).product();
            one.left -= TICK as f32 * faster;
            if one.left <= 0.0 {
                next.extend(&effect.at_end);
            }
            one.left > 0.0 && !effect.ends_when.iter().any(fits)
        });
        // What follows begins with the next tick, so no chain of them can hold up this one.
        next.into_iter().for_each(|which| self.give(which, 1.0));

        let mut flows = Flows::default();
        self.sums = Sums { tags: self.tags(all), ..Sums::default() };
        for one in self.running.iter().filter(|one| of(one).only_while.iter().all(fits)) {
            let effect = of(one);
            for flow in &effect.over_time {
                flows[flow.pool as usize] += flow.each_second / HEALTH * one.power * TICK as f32;
            }
            for change in &effect.changes {
                self.sums.times[change.what as usize] *= change.times.powf(one.power);
            }
            for &act in &effect.stops {
                self.sums.stops[act as usize] = true;
            }
        }
        for (times, limit) in self.sums.times.iter_mut().zip(limits) {
            *times = times.clamp(limit.limit_least, limit.limit_most);
        }
        flows
    }

    /// What a dragon is because of its effects.
    fn tags(&self, all: &[Effect]) -> Tags {
        self.running.iter().flat_map(|one| &all[one.which as usize].makes).fold(Tags::default(), |tags, &tag| tags.with(tag, true))
    }

    fn begin(&mut self, all: &[Effect], which: u32, power: f32) {
        // A save may come from a time when there were more of them.
        let Some(effect) = all.get(which as usize) else { return };
        let of = |one: &Running| &all[one.which as usize];
        if self.running.iter().any(|one| of(one).keeps_off.iter().any(|tag| effect.makes.contains(tag))) {
            return;
        }
        self.running.retain(|one| one.which == which || !effect.clears.iter().any(|tag| of(one).makes.contains(tag)));
        let mut new = Running { which, power, left: effect.lasts_seconds };
        let Some(old) = self.running.iter_mut().find(|old| old.which == which) else {
            self.running.push(new);
            return;
        };
        match effect.again {
            Again::Renews => {}
            Again::AddsUp => new.power = (old.power + power).min(effect.at_most.unwrap_or(f32::MAX)),
            Again::KeepsStronger => new.power = old.power.max(power),
        }
        *old = new;
        if effect.again == Again::AddsUp && effect.at_most.is_some_and(|most| new.power >= most) && !effect.when_full.is_empty() {
            self.running.retain(|one| one.which != which);
            effect.when_full.iter().for_each(|which| self.give(*which, 1.0));
        }
    }
}
