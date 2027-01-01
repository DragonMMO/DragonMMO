//! What one dragon looks like, as a list of traits: how long its horns are, how its tail ends, which colour its belly has.
//!
//! Each [`Trait`] is a number of its own, and every mix of numbers makes a whole dragon. So whoever makes a look only has to
//! give numbers: today that is chance ([`Catalogue::any`]), later it can be genes, where each adds a little to some traits.
//! `ontology/data/dragon/traits.jsonld` says how far each trait goes, and `styles.jsonld` what chance makes of them.
//!
//! [`body`] makes the shape of a dragon of its traits, and [`coat`] its colours.

pub mod body;
pub mod chance;
pub mod coat;
mod pieces;
pub mod wardrobe;

use std::ops::Index;

use defs::{Definitions, KnownLook, StyleGroup, TraitRange};
use dragon_core::lerp;
use serde::{Deserialize, Serialize};
pub use wardrobe::{Dress, Wardrobe};

/// A trait. The ontology has the list of them, with what each one means.
pub use defs::TraitName as Trait;

/// How many traits there are.
pub const COUNT: usize = Trait::ALL.len();

/// Its name as the shapes of the model have it, such as `neck_length`.
pub fn shape_of(which: Trait) -> String {
    let mut name = String::new();
    for c in format!("{which:?}").chars() {
        if c.is_uppercase() && !name.is_empty() {
            name.push('_');
        }
        name.extend(c.to_lowercase());
    }
    name
}

/// How one dragon looks. It never changes, however old the dragon gets.
///
/// Each trait is a step from 0 to 255. 0 is the least that the ontology allows, 255 the most, and [`Look::USUAL`] always what is
/// usual there. So numbers of genes can be added up around that.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Look([u8; COUNT]);

impl Look {
    pub const USUAL: u8 = 128;

    pub fn of(&self, which: Trait) -> u8 {
        self.0[which as usize]
    }

    pub fn set(&mut self, which: Trait, step: u8) {
        self.0[which as usize] = step;
    }
}

impl Default for Look {
    /// The dragon that the model shows.
    fn default() -> Self {
        Self([Self::USUAL; COUNT])
    }
}

impl std::fmt::Debug for Look {
    /// Only what is unusual about it.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_map().entries(Trait::ALL.iter().map(|&which| (which, self.of(which))).filter(|(_, step)| *step != Self::USUAL)).finish()
    }
}

/// As bytes, so messages stay small. Traits that a list is too short for are the usual ones.
impl Serialize for Look {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.0.as_slice().serialize(to)
    }
}

impl<'de> Deserialize<'de> for Look {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let steps = Vec::<u8>::deserialize(from)?;
        if steps.len() > COUNT {
            return Err(serde::de::Error::custom("it has traits that this version doesn't know"));
        }
        let mut look = Self::default();
        look.0[..steps.len()].copy_from_slice(&steps);
        Ok(look)
    }
}

/// All traits, and what chance makes of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Catalogue {
    pub traits: Vec<TraitRange>,
    pub groups: Vec<StyleGroup>,
    /// Looks of certain dragons, by name.
    pub known: Vec<KnownLook>,
}

/// The traits of a look in the units of the ontology.
#[derive(Clone, Debug, PartialEq)]
pub struct Values([f32; COUNT]);

impl Index<Trait> for Values {
    type Output = f32;

    fn index(&self, which: Trait) -> &f32 {
        &self.0[which as usize]
    }
}

/// The step that is nearest to a value of a trait.
fn step(about: &TraitRange, value: f32) -> u8 {
    let usual = f32::from(Look::USUAL);
    let share = |from: f32, to: f32| if to > from { ((value - from) / (to - from)).clamp(0.0, 1.0) } else { 0.0 };
    let step = if value < about.usual {
        usual * share(about.least, about.usual)
    } else {
        usual + (255.0 - usual) * share(about.usual, about.most)
    };
    step.round() as u8
}

impl Catalogue {
    pub fn new(defs: &Definitions) -> Self {
        Self { traits: defs.traits.clone(), groups: defs.style_groups.clone(), known: defs.known_looks.clone() }
    }

    pub fn value(&self, look: &Look, which: Trait) -> f32 {
        let about = &self.traits[which as usize];
        let (step, usual) = (f32::from(look.of(which)), f32::from(Look::USUAL));
        if step < usual {
            lerp(about.least, about.usual, step / usual)
        } else {
            lerp(about.usual, about.most, (step - usual) / (255.0 - usual))
        }
    }

    pub fn values(&self, look: &Look) -> Values {
        Values(std::array::from_fn(|i| self.value(look, Trait::ALL[i])))
    }

    /// The step that is nearest to a value.
    pub fn step(&self, which: Trait, value: f32) -> u8 {
        step(&self.traits[which as usize], value)
    }

    /// One of the looks with a name. Whatever is not in it is usual.
    pub fn known(&self, name: &str) -> Option<Look> {
        let known = self.known.iter().find(|known| known.look_name == name)?;
        let mut look = Look::default();
        known.sets.iter().for_each(|set| look.set(set.which, self.step(set.which, 0.5 * (set.from + set.to))));
        Some(look)
    }

    /// A look from words, for tools: `usual`, a name from `known`, or a number for one by chance. More traits can follow, as in
    /// `usual+WingLength=1+Hue=200`.
    pub fn named(&self, words: &str) -> Result<Look, String> {
        let mut parts = words.split('+');
        let name = parts.next().unwrap_or_default();
        let mut look = match name.parse::<u64>() {
            Ok(seed) => self.any(seed),
            Err(_) if name == "usual" => Look::default(),
            Err(_) => self.known(name).ok_or_else(|| format!("no look is called {name}"))?,
        };
        for part in parts {
            let (name, value) = part.split_once('=').ok_or_else(|| format!("{part} has no ="))?;
            let which = Trait::ALL.iter().find(|which| format!("{which:?}") == name).ok_or_else(|| format!("no trait is called {name}"))?;
            look.set(*which, self.step(*which, value.parse().map_err(|_| format!("{value} is no number"))?));
        }
        Ok(look)
    }
}
