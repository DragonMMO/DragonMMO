//! Effects: what is on a dragon for a while, such as fire.
//!
//! What each one does is said in `ontology/data/effects`, and nothing here knows one by its name. Whatever gives an effect
//! only calls [`Effects::give`] or [`Effects::gets`]. The system `endure` begins them, lets them go on and ends them, and
//! `react` tells them what happened. Other systems ask [`Effects::times`], [`Effects::stops`] and [`Effects::is`], and never for an effect.

use ::deeds::Deed;
use defs::{Act, Again, ChangeLimit, Changeable, Effect, Give, MeasureName, Motion, Pool, Reaction, Tag, When};
use dragon_core::{EntityId, TICK};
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
    /// Seconds until it can react again.
    pub rests: f32,
    /// Whether all is true that it needs to do something.
    pub works: bool,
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

/// How strong one can be. Two that react to each other could make each other stronger without an end.
const STRONGEST: f32 = 100.0; // fixed: far more than anybody gives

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

/// Whether an effect takes health.
pub(crate) fn hurts(effect: &Effect) -> bool {
    effect.over_time.iter().any(|flow| flow.pool == Pool::Health && flow.each_second < 0.0)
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
    pub fn is(&self, tag: Tag) -> bool {
        self.sums.tags.has(tag)
    }

    /// All that are there, and those that have just been given.
    pub fn shown(&self) -> Vec<protocol::Effect> {
        let mut all: Vec<_> =
            self.running.iter().map(|&Running { which, power, left, .. }| protocol::Effect { which, power, left }).collect();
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
        // All that changes something is multiplied, which is a sum of logarithms. So no number is ever too large for that.
        let mut changes = [0.0; Changeable::ALL.len()];
        self.sums = Sums { tags: self.tags(all), ..Sums::default() };
        for one in &mut self.running {
            let effect = of(one);
            one.rests = (one.rests - TICK as f32).max(0.0);
            one.works = effect.only_while.iter().all(fits);
            if !one.works {
                continue;
            }
            for flow in &effect.over_time {
                flows[flow.pool as usize] += flow.each_second / HEALTH * one.power * TICK as f32;
            }
            for change in &effect.changes {
                changes[change.what as usize] += change.times.ln() * one.power;
            }
            for &act in &effect.stops {
                self.sums.stops[act as usize] = true;
            }
        }
        for ((times, change), limit) in self.sums.times.iter_mut().zip(changes).zip(limits) {
            *times = change.exp().clamp(limit.limit_least, limit.limit_most);
        }
        flows
    }

    /// What they do about what happened in this tick. Gives what others get: who, which effect, and how strong.
    pub fn react(&mut self, all: &[Effect], me: EntityId, deeds: &[Deed]) -> Vec<(EntityId, u32, f32)> {
        let (mut own, mut others) = (Vec::new(), Vec::new());
        for one in self.running.iter_mut().filter(|one| one.works && one.rests == 0.0) {
            let effect = &all[one.which as usize];
            for reaction in &effect.reactions {
                // Once, however much happened.
                let Some(other) = deeds.iter().find_map(|deed| other(reaction, me, deed)) else { continue };
                one.rests = effect.reacts_again_seconds.unwrap_or_default();
                own.extend(reaction.self_gets.iter().map(|give| (give.effect, give.power * one.power)));
                others.extend(
                    other.iter().flat_map(|whom| reaction.other_gets.iter().map(|give| (*whom, give.effect, give.power * one.power))),
                );
            }
        }
        own.into_iter().for_each(|(which, power)| self.give(which, power));
        others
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
        let most = effect.at_most.unwrap_or(STRONGEST);
        let old = self.running.iter().position(|one| one.which == which);
        let (had, rests) = old.map_or((0.0, 0.0), |old| (self.running[old].power, self.running[old].rests));
        let power = match effect.again {
            Again::Renews => power,
            Again::AddsUp => had + power,
            Again::KeepsStronger => had.max(power),
        };
        let new = Running { which, power: power.min(most), left: effect.lasts_seconds, rests, works: false };
        if power >= most && !effect.when_full.is_empty() {
            self.running.retain(|one| one.which != which);
            effect.when_full.iter().for_each(|which| self.give(*which, 1.0));
        } else if let Some(old) = old {
            self.running[old] = new;
        } else {
            self.running.push(new);
        }
    }
}

/// Who else had to do with something that an effect reacts to, if anybody. `None` if it doesn't react to that.
fn other(reaction: &Reaction, me: EntityId, deed: &Deed) -> Option<Option<EntityId>> {
    if deed.to == Some(me) && reaction.when_suffers.contains(&deed.deed) {
        Some(deed.who)
    } else if deed.who == Some(me) && reaction.when_does.contains(&deed.deed) {
        Some(deed.to)
    } else {
        None
    }
}
