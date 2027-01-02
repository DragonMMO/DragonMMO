//! Which keys do what. The ontology lists them, and this answers what a key means, and what is held down. Each slot of
//! the hotbar has a key that never changes. What is in a slot is written down apart from that, so that abilities can go to
//! other slots.

use std::collections::HashSet;
use std::sync::Arc;

use glam::Vec3;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

#[cfg(feature = "developer")]
use crate::tuning::ToolMenu;
use crate::tuning::{Ability, AbilityName, Action, ClientDefinitions, HelpLine, HotbarFeel, HotbarSlot, Key, KeyBinding};

/// Whether this build has what only developers need. See the feature `developer` in Cargo.toml.
pub const FOR_DEVELOPERS: bool = cfg!(feature = "developer");

/// What somebody presses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Mouse(MouseButton),
    Key(KeyCode),
}

/// The names of keys in the ontology are those of winit. The compiler sees to it that none is missing here.
macro_rules! buttons {
    ($key:expr, $($name:ident)*) => {
        match $key {
            $(Key::$name => Button::Key(KeyCode::$name),)*
            Key::MouseLeft => Button::Mouse(MouseButton::Left),
            Key::MouseRight => Button::Mouse(MouseButton::Right),
        }
    };
}

fn button(key: Key) -> Button {
    buttons!(key, KeyA KeyC KeyD KeyE KeyF KeyG KeyL KeyM KeyN KeyO KeyP KeyQ KeyR KeyS KeyT KeyV KeyW
        Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 F1 F2 F3 F4 F5 F6 F7 F8 F9 F11
        Space ControlLeft ShiftLeft AltLeft Escape Minus Equal NumpadAdd NumpadSubtract BracketLeft BracketRight)
}

/// What is written on a key, for a menu: KeyT is T, and F5 is F5.
#[cfg(feature = "developer")]
#[allow(dead_code)]
pub fn written_on(key: Key) -> String {
    match key {
        Key::BracketLeft => "[".into(),
        Key::BracketRight => "]".into(),
        _ => format!("{key:?}").trim_start_matches("Key").trim_start_matches("Digit").into(),
    }
}

/// What all keys of this build do.
#[derive(Debug)]
pub struct Keys {
    bindings: Vec<KeyBinding>,
    help: Vec<HelpLine>,
    /// From left to right.
    pub slots: Vec<HotbarSlot>,
    abilities: Vec<Ability>,
}

impl Keys {
    pub fn new(defs: &ClientDefinitions) -> Self {
        let bindings = defs.key_bindings.iter().filter(|one| FOR_DEVELOPERS || !one.for_developers).cloned().collect();
        let help = defs.help_lines.iter().filter(|one| FOR_DEVELOPERS || !one.helps_developers).cloned().collect();
        Self { bindings, help, slots: defs.hotbar_slots.clone(), abilities: defs.abilities.clone() }
    }

    /// Everything that a key does, but for the hotbar.
    pub fn of(&self, pressed: Button) -> impl Iterator<Item = Action> {
        self.bindings.iter().filter(move |one| one.keys.iter().any(|key| button(*key) == pressed)).map(|one| one.does)
    }

    /// What is in a menu of the tools for developers, in its order.
    #[cfg(feature = "developer")]
    #[allow(dead_code)]
    pub fn menu(&self, menu: ToolMenu) -> impl Iterator<Item = &KeyBinding> {
        self.bindings.iter().filter(move |one| one.in_menu == Some(menu))
    }

    /// The slot of a key.
    pub fn slot(&self, pressed: Button) -> Option<&HotbarSlot> {
        self.slots.iter().find(|slot| button(slot.slot_key) == pressed)
    }

    /// What is written on the key of an ability, if that is in a slot.
    pub fn key_of(&self, ability: AbilityName) -> Option<&str> {
        self.slots.iter().find(|slot| slot.holds == Some(ability)).map(|slot| slot.slot_label.as_str())
    }

    /// The lines of the help, with a tab between a key and what it does.
    pub fn help(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for line in &self.help {
            let indent = if line.indented { "    " } else { "" };
            let says = line.says.as_ref().map_or_else(String::new, |says| format!("\t{says}"));
            lines.push(format!("{indent}{}{says}", line.about_keys));
            if line.lists_abilities {
                let held = self.slots.iter().filter_map(|slot| Some((slot, &self.abilities[slot.holds? as usize])));
                lines.extend(held.map(|(slot, ability)| format!("    {}\t{}", slot.slot_label, ability.ability_help)));
            }
        }
        lines
    }
}

/// What the key for the world asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    /// To go for what is there, and to eat or drink it, or to stop that.
    Hunt(bool),
    /// To let go of what it carries.
    Drop,
}

/// Tells a tap of the key for the world from holding it. That only matters while the dragon carries something. All else
/// begins at once.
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
    pub fn follow(&mut self, feel: &HotbarFeel, carries: bool, seconds: f32) -> Option<Wish> {
        let since = self.0.as_mut()?;
        *since += seconds;
        // What it tossed up is to be caught again.
        if carries && *since < feel.key_tap_seconds {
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

/// The keys that are held down.
pub struct Held {
    keys: Arc<Keys>,
    down: HashSet<KeyCode>,
}

impl Held {
    pub fn new(keys: Arc<Keys>) -> Self {
        Self { keys, down: HashSet::new() }
    }

    /// Goes on with what keys mean now.
    #[cfg_attr(not(feature = "developer"), allow(dead_code))]
    pub fn tune(&mut self, keys: Arc<Keys>) {
        self.keys = keys;
    }

    pub fn set(&mut self, key: KeyCode, down: bool) {
        if down {
            self.down.insert(key);
        } else {
            self.down.remove(&key);
        }
    }

    pub fn clear(&mut self) {
        self.down.clear();
    }

    /// Whether any key for this is down.
    pub fn does(&self, action: Action) -> bool {
        self.down.iter().any(|key| self.keys.of(Button::Key(*key)).any(|does| does == action))
    }

    /// Right, up and ahead, each from -1 to 1.
    pub fn wish(&self) -> Vec3 {
        let held = |action| f32::from(self.does(action));
        Vec3::new(
            held(Action::ToTheRight) - held(Action::ToTheLeft),
            held(Action::Rise) - held(Action::Sink),
            held(Action::Ahead) - held(Action::Back),
        )
    }

    pub fn fast(&self) -> bool {
        self.does(Action::Fast)
    }

    /// Only on the ground. In the air the same key goes down.
    pub fn slow(&self) -> bool {
        self.does(Action::Slow)
    }
}

/// A dodge that was asked for. One press is one dodge.
#[derive(Default)]
pub struct Dodge(Option<f32>);

impl Dodge {
    pub fn press(&mut self) {
        self.0 = Some(0.0);
    }

    /// Lets time pass, and says how far to the right, up and back it goes, as soon as that is clear. Without a direction
    /// it goes up, also for whoever only flies ahead.
    pub fn follow(&mut self, feel: &HotbarFeel, held: &Held, seconds: f32) -> Option<[f32; 3]> {
        let waits = self.0.as_mut()?;
        let wish = held.wish();
        let back = (-wish.z).max(0.0);
        let aims = wish.x != 0.0 || wish.y != 0.0 || back != 0.0;
        if !aims && *waits < feel.dodge_waits {
            *waits += seconds;
            return None;
        }
        self.0 = None;
        Some(if aims { [wish.x, wish.y, back] } else { [0.0, 1.0, 0.0] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defs() -> ClientDefinitions {
        ClientDefinitions::read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"))).unwrap()
    }

    /// The build checks that no key does two things. This is for keys that move the dragon while they are down.
    #[test]
    fn no_slot_moves_the_dragon() {
        let keys = Arc::new(Keys::new(&defs()));
        for (i, slot) in keys.slots.iter().enumerate() {
            assert_eq!(keys.slot(button(slot.slot_key)), Some(&keys.slots[i]));
            assert_eq!(keys.of(button(slot.slot_key)).count(), 0, "{slot:?}");
            let Button::Key(key) = button(slot.slot_key) else { continue };
            let mut held = Held::new(keys.clone());
            held.set(key, true);
            assert!(held.wish() == Vec3::ZERO && !held.fast() && !held.slow(), "{slot:?}");
        }
    }

    /// Slots keep their keys. The help and the hints follow the abilities.
    #[test]
    fn an_ability_takes_the_key_of_its_slot() {
        let mut defs = defs();
        let keys = Keys::new(&defs);
        assert_eq!(keys.key_of(AbilityName::Bite), Some("LMB"));
        assert_eq!(keys.key_of(AbilityName::Dodge), Some("Q"));
        assert_eq!(keys.key_of(AbilityName::Claws), Some("2"));
        (defs.hotbar_slots[0].holds, defs.hotbar_slots[6].holds) = (None, Some(AbilityName::Bite));
        let keys = Keys::new(&defs);
        assert_eq!(keys.key_of(AbilityName::Bite), Some("3"));
        assert!(keys.help().iter().any(|line| line.starts_with("    3\tbite")));
        assert!(!keys.help().iter().any(|line| line.starts_with("    LMB\t")));
        defs.hotbar_slots[6].holds = None;
        assert_eq!(Keys::new(&defs).key_of(AbilityName::Bite), None);
    }

    #[test]
    fn a_tap_drops_and_holding_eats() {
        let (feel, mut tap) = (defs().hotbar_feel, Tap::default());
        // With nothing in its claws, it begins at once.
        assert_eq!(tap.press(true, false), Some(Wish::Hunt(true)));
        assert_eq!(tap.follow(&feel, true, 1.0), None, "whoever has just caught something and lets go carries it");
        assert_eq!(tap.press(false, true), Some(Wish::Hunt(false)));

        assert_eq!(tap.press(true, true), None);
        assert_eq!(tap.follow(&feel, true, 0.1), None);
        assert_eq!(tap.press(false, true), Some(Wish::Drop));

        assert_eq!(tap.press(true, true), None);
        assert_eq!(tap.follow(&feel, true, 0.3), Some(Wish::Hunt(true)));
        assert_eq!(tap.follow(&feel, true, 0.3), None, "only once");
        assert_eq!(tap.press(false, true), Some(Wish::Hunt(false)));

        // It lost what it had, or tossed it up.
        assert_eq!(tap.press(true, true), None);
        assert_eq!(tap.follow(&feel, false, 0.01), Some(Wish::Hunt(true)));

        // The window went away.
        assert_eq!(tap.press(true, true), None);
        tap.clear();
        assert_eq!(tap.follow(&feel, true, 1.0), None);
    }

    #[test]
    fn a_dodge_waits_a_moment_for_its_direction() {
        let defs = defs();
        let (feel, mut dodge, mut held) = (defs.hotbar_feel, Dodge::default(), Held::new(Arc::new(Keys::new(&defs))));
        assert_eq!(dodge.follow(&feel, &held, 1.0), None, "nobody asked for one");
        dodge.press();
        assert_eq!(dodge.follow(&feel, &held, 0.05), None);
        held.set(KeyCode::KeyD, true);
        assert_eq!(dodge.follow(&feel, &held, 0.05), Some([1.0, 0.0, 0.0]));
        assert_eq!(dodge.follow(&feel, &held, 0.05), None, "one press is one dodge");
        held.clear();
        dodge.press();
        let up = (0..10).find_map(|_| dodge.follow(&feel, &held, 0.05));
        assert_eq!(up, Some([0.0, 1.0, 0.0]));
        held.set(KeyCode::KeyW, true);
        dodge.press();
        assert_eq!((0..10).find_map(|_| dodge.follow(&feel, &held, 0.05)), Some([0.0, 1.0, 0.0]), "ahead is where it flies anyway");
        held.clear();
        held.set(KeyCode::KeyS, true);
        dodge.press();
        assert_eq!(dodge.follow(&feel, &held, 0.05), Some([0.0, 0.0, 1.0]), "away from what is ahead");
    }
}
