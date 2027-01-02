//! What is on the own dragon and can't be seen there, such as a good meal: a small symbol above the hotbar for each, with a
//! ring that runs out.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use defs::{Again, Effect};
use protocol::Dragon;

use crate::tuning::EffectLook;

/// A symbol comes from a data file, and the sheet of letters knows it by its outline. There are few, and they stay.
pub fn kept(text: &str) -> &'static str {
    static ALL: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = all.get(text) {
        return known;
    }
    let new: &'static str = Box::leak(text.into());
    all.insert(new);
    new
}

#[derive(Clone, Copy, Debug)]
pub struct Badge {
    pub symbol: &'static str,
    pub caption: &'static str,
    pub does_good: bool,
    lasts: f32,
    adds_up: bool,
}

/// How much of one is there.
#[derive(Clone, Copy, Debug)]
pub struct Worn {
    pub badge: Badge,
    /// Of its time, from 0 to 1.
    pub left: f32,
    /// How many of it, if that is more than one.
    pub count: Option<u32>,
}

/// One for each effect of the game. Whatever one sees on the dragon has none.
pub struct Badges(Vec<Option<Badge>>);

impl Badges {
    pub fn new(looks: &[EffectLook], effects: &[Effect]) -> Self {
        let badge = |(which, effect): (usize, &Effect)| {
            let look = looks.iter().find(|look| look.looks_of as usize == which)?;
            Some(Badge {
                symbol: kept(look.symbol.as_deref()?),
                caption: kept(look.caption.as_deref().unwrap_or_default()),
                does_good: look.does_good == Some(true),
                lasts: effect.lasts_seconds,
                adds_up: effect.again == Again::AddsUp,
            })
        };
        Self(effects.iter().enumerate().map(badge).collect())
    }

    /// Those of a dragon, in the order in which they came.
    pub fn on(&self, dragon: &Dragon) -> Vec<Worn> {
        let worn = dragon.effects.iter().filter_map(|on| {
            let badge = (*self.0.get(on.which as usize)?)?;
            // What is given again all the time doesn't run out. It would only flicker.
            let left = if badge.lasts < 1.0 { 1.0 } else { (on.left / badge.lasts).clamp(0.0, 1.0) };
            let count = Some(on.power.round() as u32).filter(|count| badge.adds_up && *count > 1);
            Some(Worn { badge, left, count })
        });
        worn.collect()
    }
}
