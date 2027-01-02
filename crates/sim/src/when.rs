//! Whether something is true right now. What can be asked is `When` in the ontology, in schema/when.ttl.
//!
//! This knows no effect. Whoever asks says what it knows about the one it is about.

use defs::{Measure, MeasureName, Motion, Tag, When};
use serde::{Deserialize, Serialize};

/// Some of the tags that there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tags(u32);

impl Tags {
    pub fn has(self, tag: Tag) -> bool {
        self.0 & (1 << tag as u32) != 0
    }

    /// Whether at least one of them is there.
    pub fn any(self, tags: &[Tag]) -> bool {
        tags.iter().any(|&tag| self.has(tag))
    }

    /// The same with one more, if it is true.
    pub fn with(self, tag: Tag, on: bool) -> Self {
        Self(self.0 | (u32::from(on) << tag as u32))
    }

    pub fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// What is known about somebody in this tick.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen {
    pub motion: Motion,
    /// By [`MeasureName`].
    pub measures: [f32; MeasureName::ALL.len()],
    pub tags: Tags,
    /// From 0 to 24.
    pub hour: f32,
}

impl Seen {
    /// Whether all that it says is true.
    pub fn fits(&self, when: &When) -> bool {
        // Every field has its name here, so the compiler says it if nobody looks at a new one.
        let When { motion, measures, is, is_not, hour_from, hour_until } = when;
        let until = hour_until.unwrap_or(24.0); // fixed: hours in a day
        between(hour_from.unwrap_or(0.0), until, self.hour)
            && (motion.is_empty() || motion.contains(&self.motion))
            && measures.iter().all(|measure| self.measured(measure))
            && is.iter().all(|&tag| self.tags.has(tag))
            && !self.tags.any(is_not)
    }

    fn measured(&self, Measure { of, above, below }: &Measure) -> bool {
        let much = self.measures[*of as usize];
        above.is_none_or(|least| much > least) && below.is_none_or(|most| much < most)
    }
}

/// Whether an hour is between two others, also if midnight is between them.
fn between(from: f32, until: f32, hour: f32) -> bool {
    if from <= until { (from..until).contains(&hour) || from == 0.0 && until >= hour } else { hour >= from || hour < until }
}
