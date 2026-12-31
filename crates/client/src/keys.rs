//! Which keys do what. Each slot of the bar has a key that never changes. What a slot does is written down apart
//! from that, so that moves can go to other slots.

use std::collections::HashSet;

use flight::anatomy::{ADULT, HATCHLING};
use glam::Vec3;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

/// What F1 shows before and after the moves.
const HELP: [&[&str]; 2] = [
    &[
        "Mouse\twhere to go (click to start, Esc to stop)",
        "Left Alt\tlook around, or at your opponent, and fly on as before",
        "E in the air\thold and fly low over a sheep or a deer to grab it, keep holding to eat it, release to carry it",
        "E with a catch\thold to eat it, tap to drop it or to toss it up",
        "E close to a dragon\thold to grab it, in the air or on the ground, and let go to get away",
        "    from behind\tyou hang on its back: that costs stamina, but bites need no rest",
        "    from the front\tyou hold each other, and fall together in the air",
        "    if it grabs you\tdodge to break free, more than once if you have to",
        "E at a lake or river\thold to drink",
        "Moves, in the slots of the bar",
    ],
    &[
        "Meters\tfire and stamina above the bar, food left, water right",
        "On the ground",
        "    W A S D\twalk, with Shift run, with Ctrl slowly",
        "    Space\tleap into the air, best from a run or a cliff",
        "In the air, without a key it glides, or stays in place once you have braked",
        "    W\tfly where you look, with Shift fast",
        "    W and look down\tdive, look up to pull out",
        "    A, D\tturn and fly to the sides",
        "    S\tbrake until it stays in place, then back",
        "    Space, Ctrl\trise, go down and land (C does too)",
        "O, L\tcall an opponent as large as you to where you look, send it away",
        "M, - and =\tmute, quieter and louder",
        "Wheel\tdistance, or speed of the free camera",
        "[ ]\tyounger, older",
        "P\tfree camera",
        "T, G\tan hour later, earlier",
        "F1\tthis help",
        "F2\tLow, Medium, High",
        "F3\tnumbers",
        "F4\thow messages travel",
        "F5\tread shaders and numbers again",
        "F6, F9\tsave, load",
        "F7\tmove on key poses, or on trained reflexes",
        "F8\tlook like another dragon",
        "F11\twhole screen",
        "V\twait for the screen",
    ],
];

/// What the dragon can do besides moving. Each of these moves can be in any slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ability {
    Bite,
    Fire,
    Fireball,
    Dodge,
    Roar,
}

impl Ability {
    fn help(self) -> &'static str {
        match self {
            Self::Bite => "bite where you look, or whoever is right in front of you",
            Self::Fire => "breathe fire",
            Self::Fireball => "hold it to charge a ball of fire, and let go to throw it at what is above the dragon",
            Self::Dodge => "dodge with one hard wingbeat, to where A, D, Space or Ctrl point",
            Self::Roar => "roar",
        }
    }
}

/// What a slot is used with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Mouse(MouseButton),
    Key(KeyCode),
}

/// The slots of the bar from left to right, four on each half: their keys, and what is written on those. The keys
/// are the ones that most online games have for this, as far as a hand on W, A, S and D reaches them.
pub const SLOTS: [(Button, &str); 8] = [
    (Button::Mouse(MouseButton::Left), "LMB"),
    (Button::Mouse(MouseButton::Right), "RMB"),
    (Button::Key(KeyCode::KeyQ), "Q"),
    (Button::Key(KeyCode::KeyR), "R"),
    (Button::Key(KeyCode::Digit1), "1"),
    (Button::Key(KeyCode::Digit2), "2"),
    (Button::Key(KeyCode::Digit3), "3"),
    (Button::Key(KeyCode::Digit4), "4"),
];

/// Which move is in each slot.
pub type Moves = [Option<Ability>; SLOTS.len()];

/// The moves as long as nobody arranges them. The empty slots wait for claws and tail.
pub const MOVES: Moves =
    [Some(Ability::Bite), Some(Ability::Fire), Some(Ability::Dodge), Some(Ability::Roar), Some(Ability::Fireball), None, None, None];

/// The slot of a key.
pub fn slot(button: Button) -> Option<usize> {
    SLOTS.iter().position(|(own, _)| *own == button)
}

/// What is written on the key of a move, if that is in a slot.
pub fn key_of(moves: &Moves, ability: Ability) -> Option<&'static str> {
    moves.iter().position(|own| *own == Some(ability)).map(|slot| SLOTS[slot].1)
}

/// What F1 shows.
pub fn help(moves: &Moves) -> Vec<String> {
    let own = moves.iter().zip(SLOTS).filter_map(|(ability, (_, key))| Some(format!("    {key}\t{}", (*ability)?.help())));
    let [before, after] = HELP.map(|lines| lines.iter().map(|line| line.to_string()));
    before.chain(own).chain(after).collect()
}

/// For everything that is in the world: another dragon, a sheep, or water to drink. No move takes this key away.
pub const USE: KeyCode = KeyCode::KeyE;
/// Held down, it looks around.
pub const LOOK: KeyCode = KeyCode::AltLeft;

/// Seconds that [`USE`] is down before that is more than a tap.
const TAP: f32 = 0.25;

/// What [`USE`] asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    /// To go for what is there, and to eat or drink it, or to stop that.
    Hunt(bool),
    /// To let go of what it carries.
    Drop,
}

/// Tells a tap of [`USE`] from holding it. That only matters while the dragon carries something. All else begins at
/// once.
#[derive(Default)]
pub struct Tap(Option<f32>);

impl Tap {
    /// The key goes down or up.
    pub fn press(&mut self, down: bool, carries: bool) -> Option<Wish> {
        let taps = self.0.take().is_some();
        match (down, carries) {
            (true, true) => {
                self.0 = Some(0.0);
                None
            }
            (false, _) if taps => Some(Wish::Drop),
            _ => Some(Wish::Hunt(down)),
        }
    }

    /// Lets time pass.
    pub fn follow(&mut self, carries: bool, seconds: f32) -> Option<Wish> {
        let since = self.0.as_mut()?;
        *since += seconds;
        // What it tossed up is to be caught again.
        if carries && *since < TAP {
            return None;
        }
        self.0 = None;
        Some(Wish::Hunt(true))
    }

    /// Forgets a press.
    pub fn clear(&mut self) {
        self.0 = None;
    }
}

/// Kilograms of the ages to try.
pub const AGES: [f32; 7] = [HATCHLING, 0.18 * ADULT, 0.25 * ADULT, 0.36 * ADULT, 0.5 * ADULT, 0.71 * ADULT, ADULT];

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
        for (i, (button, text)) in SLOTS.into_iter().enumerate() {
            assert_eq!(slot(button), Some(i), "{text}");
            assert!(![USE, LOOK].map(Button::Key).contains(&button), "{text}");
            // No slot is on a key that moves the dragon.
            let Button::Key(key) = button else { continue };
            let mut held = Held::default();
            held.set(key, true);
            assert!(held.wish() == Vec3::ZERO && !held.fast() && !held.slow(), "{text}");
        }
        for ability in MOVES.into_iter().flatten() {
            assert_eq!(MOVES.iter().filter(|own| **own == Some(ability)).count(), 1, "{ability:?}");
        }
    }

    /// Slots keep their keys. The help and the hints follow the moves.
    #[test]
    fn a_move_takes_the_key_of_its_slot() {
        assert_eq!(key_of(&MOVES, Ability::Bite), Some("LMB"));
        assert_eq!(key_of(&MOVES, Ability::Dodge), Some("Q"));
        let mut moves = MOVES;
        moves.swap(0, 6);
        assert_eq!(key_of(&moves, Ability::Bite), Some("3"));
        assert!(help(&moves).iter().any(|line| line.starts_with("    3\tbite")));
        assert!(!help(&moves).iter().any(|line| line.starts_with("    LMB\t")));
        moves[6] = None;
        assert_eq!(key_of(&moves, Ability::Bite), None);
    }

    #[test]
    fn a_tap_drops_and_holding_eats() {
        let mut tap = Tap::default();
        // With nothing in its claws, it begins at once.
        assert_eq!(tap.press(true, false), Some(Wish::Hunt(true)));
        assert_eq!(tap.follow(true, 1.0), None, "whoever has just caught something and lets go carries it");
        assert_eq!(tap.press(false, true), Some(Wish::Hunt(false)));

        assert_eq!(tap.press(true, true), None);
        assert_eq!(tap.follow(true, 0.1), None);
        assert_eq!(tap.press(false, true), Some(Wish::Drop));

        assert_eq!(tap.press(true, true), None);
        assert_eq!(tap.follow(true, 0.3), Some(Wish::Hunt(true)));
        assert_eq!(tap.follow(true, 0.3), None, "only once");
        assert_eq!(tap.press(false, true), Some(Wish::Hunt(false)));

        // It lost what it had, or tossed it up.
        assert_eq!(tap.press(true, true), None);
        assert_eq!(tap.follow(false, 0.01), Some(Wish::Hunt(true)));

        // The window went away.
        assert_eq!(tap.press(true, true), None);
        tap.clear();
        assert_eq!(tap.follow(true, 1.0), None);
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
