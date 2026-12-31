//! Looks by chance. Each dragon gets a style of every group in `looks.ron`, and then everything about it moves a little.

use dragon_core::lerp;

use crate::{Catalogue, Group, Look, Style, Trait, Value};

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

    fn style<'a>(&mut self, group: &'a Group) -> &'a Style {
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
        let mut dice = Dice(seed);
        let mut values: Vec<f32> = self.traits.iter().map(|about| about.usual).collect();
        for group in &self.groups {
            let (one, other) = (dice.style(group), dice.style(group));
            let turned = lerp(-one.turns, one.turns, dice.roll());
            for &Value(which, from, to) in &one.traits {
                values[which as usize] = lerp(from, to, dice.roll()) + if which.turns() { turned } else { 0.0 };
            }
            // Hues have no middle, so a mix has each trait of the second style as it is, or not at all.
            if dice.roll() < group.mixed {
                for value in &other.traits {
                    if dice.roll() < 0.5 {
                        values[value.0 as usize] = lerp(value.1, value.2, dice.roll());
                    }
                }
            }
        }
        let mut look = Look::default();
        for (about, value) in self.traits.iter().zip(values) {
            let mut value = value + about.spread * dice.swing();
            if about.name.turns() {
                value = value.rem_euclid(360.0);
            }
            look.set(about.name, self.step(about.name, value));
        }
        look
    }
}

impl Trait {
    /// Whether it is an angle on a circle of colours, where the most is again the least.
    pub fn turns(self) -> bool {
        format!("{self:?}").ends_with("Hue")
    }
}
