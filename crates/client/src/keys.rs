//! Which keys do what.

use std::collections::HashSet;

use flight::anatomy::{ADULT, HATCHLING};
use glam::Vec3;
use winit::keyboard::KeyCode;

pub const HELP: &[&str] = &[
    "Mouse\twhere to go (click to start, Esc to stop)",
    "Right button\tlook around, or at your opponent, and fly on as before",
    "Abilities",
    "    Left button\tbreathe fire",
    "    F\tbite where you look, or whoever is right in front of you",
    "    X\tdodge with one hard wingbeat, to where A, D, Space or Ctrl point",
    "    E\thold and fly low over a sheep to grab it, keep holding to eat it, release to carry it",
    "    Q\tdrop it, or toss it up",
    "    R\troar",
    "Meters\tfire and stamina above the bar, food left, water right",
    "Drink\tswim in fresh water without breathing fire",
    "On the ground",
    "    W A S D\twalk, with Shift run, with Ctrl slowly",
    "    Space\tleap into the air, best from a run or a cliff",
    "In the air, without a key it stays in place",
    "    W\tfly where you look, with Shift fast",
    "    W and look down\tdive, look up to pull out",
    "    A, D\tto the sides",
    "    S\tbrake, then back",
    "    Space, Ctrl\trise, go down and land (C does too)",
    "O, L\tcall an opponent as large as you to where you look, send it away",
    "M, - and =\tmute, quieter and louder",
    "Wheel\tdistance, or speed of the free camera",
    "[ ]\tyounger, older",
    "P\tfree camera",
    "1 to 8\tnest, cliffs, summit, beach, lake, meadow, lookout, plateau",
    "T, G\tan hour later, earlier",
    "F1\tthis help",
    "F2\tLow, Medium, High",
    "F3\tnumbers",
    "F4\thow messages travel",
    "F5\tread shaders and numbers again",
    "F6, F9\tsave, load",
    "F7\tmove on key poses, or on trained reflexes",
    "F11\twhole screen",
    "V\twait for the screen",
];

/// What the dragon can do besides moving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ability {
    Bite,
    Fire,
    Dodge,
    /// Goes for a sheep. Whoever holds one eats it.
    Catch,
    Drop,
    Roar,
}

/// What an ability is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Of the mouse.
    Left,
    /// A key, and what is written on it.
    Key(KeyCode, &'static str),
}

/// The abilities and their keys. What the bar shows and what the keys do both come
/// from here. A key has one ability only.
pub const ABILITIES: [(Ability, Button); 6] = [
    (Ability::Fire, Button::Left),
    (Ability::Bite, Button::Key(KeyCode::KeyF, "F")),
    (Ability::Dodge, Button::Key(KeyCode::KeyX, "X")),
    (Ability::Catch, Button::Key(KeyCode::KeyE, "E")),
    (Ability::Drop, Button::Key(KeyCode::KeyQ, "Q")),
    (Ability::Roar, Button::Key(KeyCode::KeyR, "R")),
];

/// The ability on a key.
pub fn ability(key: KeyCode) -> Option<Ability> {
    ABILITIES.iter().find(|(_, button)| matches!(button, Button::Key(own, _) if *own == key)).map(|(ability, _)| *ability)
}

/// Kilograms of the ages to try.
pub const AGES: [f32; 7] = [HATCHLING, 0.18 * ADULT, 0.25 * ADULT, 0.36 * ADULT, 0.5 * ADULT, 0.71 * ADULT, ADULT];

/// Places on the keys 1 to 8.
pub const PLACES: [(KeyCode, &str); 8] = [
    (KeyCode::Digit1, "nest"),
    (KeyCode::Digit2, "cliffs"),
    (KeyCode::Digit3, "summit"),
    (KeyCode::Digit4, "beach"),
    (KeyCode::Digit5, "lake"),
    (KeyCode::Digit6, "meadow"),
    (KeyCode::Digit7, "lookout"),
    (KeyCode::Digit8, "plateau"),
];

/// The keys that are held down.
#[derive(Default)]
pub struct Held(HashSet<KeyCode>);

impl Held {
    pub fn set(&mut self, key: KeyCode, down: bool) {
        if down {
            self.0.insert(key);
        } else {
            self.0.remove(&key);
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn down(&self, key: KeyCode) -> bool {
        self.0.contains(&key)
    }

    /// Right, up and ahead, each from -1 to 1.
    pub fn wish(&self) -> Vec3 {
        let held = |key: KeyCode| f32::from(self.0.contains(&key));
        let down = held(KeyCode::ControlLeft).max(held(KeyCode::KeyC));
        Vec3::new(held(KeyCode::KeyD) - held(KeyCode::KeyA), held(KeyCode::Space) - down, held(KeyCode::KeyW) - held(KeyCode::KeyS))
    }

    pub fn fast(&self) -> bool {
        self.0.contains(&KeyCode::ShiftLeft)
    }

    /// Only on the ground. In the air the same key goes down.
    pub fn slow(&self) -> bool {
        self.0.contains(&KeyCode::ControlLeft)
    }
}

/// Seconds that a dodge waits for its direction, as nobody presses two keys at once.
const WAITS: f32 = 0.1;

/// A dodge that was asked for. One press is one dodge.
#[derive(Default)]
pub struct Dodge(Option<f32>);

impl Dodge {
    pub fn press(&mut self) {
        self.0 = Some(0.0);
    }

    /// Lets time pass, and says how far to the right and up it goes, as soon as that is clear. Without a direction
    /// it goes up.
    pub fn follow(&mut self, held: &Held, seconds: f32) -> Option<[f32; 2]> {
        let waits = self.0.as_mut()?;
        let wish = held.wish();
        let aims = wish.x != 0.0 || wish.y != 0.0;
        if !aims && *waits < WAITS {
            *waits += seconds;
            return None;
        }
        self.0 = None;
        Some(if aims { [wish.x, wish.y] } else { [0.0, 1.0] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_does_one_thing() {
        let of = |ability: Ability| ABILITIES.iter().filter(move |(own, _)| *own == ability).count();
        for (ability, button) in ABILITIES {
            assert_eq!(of(ability), 1, "{ability:?}");
            assert_eq!(ABILITIES.iter().filter(|(_, other)| *other == button).count(), 1, "{button:?}");
            let Button::Key(key, text) = button else { continue };
            assert_eq!(super::ability(key), Some(ability));
            assert!(PLACES.iter().all(|(place, _)| *place != key), "{text}");
            // The help says the same.
            assert!(HELP.iter().any(|line| line.trim_start().starts_with(&format!("{text}\t"))), "{text}");
        }
    }

    #[test]
    fn a_dodge_waits_a_moment_for_its_direction() {
        let (mut dodge, mut held) = (Dodge::default(), Held::default());
        assert_eq!(dodge.follow(&held, 1.0), None, "nobody asked for one");
        dodge.press();
        assert_eq!(dodge.follow(&held, 0.05), None);
        held.set(KeyCode::KeyD, true);
        assert_eq!(dodge.follow(&held, 0.05), Some([1.0, 0.0]));
        assert_eq!(dodge.follow(&held, 0.05), None, "one press is one dodge");
        held.clear();
        dodge.press();
        let up = (0..10).find_map(|_| dodge.follow(&held, 0.05));
        assert_eq!(up, Some([0.0, 1.0]));
    }
}
