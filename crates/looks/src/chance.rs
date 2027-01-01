//! Looks by chance. Each dragon gets a style of every group, and then everything about it moves a little.

use defs::{LookStyle, StyleGroup, TraitRange, TraitValue};
use dragon_core::lerp;

use crate::{Catalogue, Look, Trait, step};

/// Numbers that look random and are the same for the same start.
struct Dice(u64);

impl Dice {
    /// From 0 to 1.
    fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((x ^ (x >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Mostly near 0: two thirds of all are between -1 and 1, and none are beyond 4.3.
    fn swing(&mut self) -> f32 {
        ((0..6).map(|_| self.roll()).sum::<f32>() - 3.0) * std::f32::consts::SQRT_2
    }

    fn style<'a>(&mut self, group: &'a StyleGroup) -> &'a LookStyle {
        let mut left = self.roll() * group.styles.iter().map(|style| style.often.max(0.0)).sum::<f32>();
        let taken = group.styles.iter().find(|style| {
            left -= style.often.max(0.0);
            left < 0.0
        });
        taken.unwrap_or(&group.styles[0])
    }
}

impl Catalogue {
    /// The look of a new dragon. The same seed always gives the same one.
    pub fn any(&self, seed: u64) -> Look {
        any(&self.traits, &self.groups, seed)
    }
}

/// The look of a new dragon, from all traits and groups of styles. The same seed always gives the same one.
pub fn any(traits: &[TraitRange], groups: &[StyleGroup], seed: u64) -> Look {
    let mut dice = Dice(seed);
    let mut values: Vec<f32> = traits.iter().map(|about| about.usual).collect();
    for group in groups {
        let (one, other) = (dice.style(group), dice.style(group));
        let turned = lerp(-one.turns, one.turns, dice.roll());
        for &TraitValue { which, from, to } in &one.sets {
            values[which as usize] = lerp(from, to, dice.roll()) + if turns(which) { turned } else { 0.0 };
        }
        // Hues have no middle, so a mix has each trait of the second style as it is, or not at all.
        if dice.roll() < group.mixes {
            for set in &other.sets {
                if dice.roll() < 0.5 {
                    values[set.which as usize] = lerp(set.from, set.to, dice.roll());
                }
            }
        }
    }
    let mut look = Look::default();
    for ((which, about), value) in Trait::ALL.into_iter().zip(traits).zip(values) {
        let mut value = value + about.spread * dice.swing();
        if turns(which) {
            value = value.rem_euclid(360.0);
        }
        look.set(which, step(about, value));
    }
    look
}

/// Whether it is an angle on a circle of colours, where the most is again the least.
pub fn turns(which: Trait) -> bool {
    format!("{which:?}").ends_with("Hue")
}
