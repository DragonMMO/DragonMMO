//! Which keys do what. The ontology lists them, and this answers what a key means, and what is held down.

use std::collections::HashSet;
use std::sync::Arc;

use glam::Vec3;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use crate::tuning::{Action, ClientDefinitions, HelpLine, Key, KeyBinding};

/// Whether this build has what only developers need. See the feature `developer` in Cargo.toml.
pub const FOR_DEVELOPERS: bool = cfg!(feature = "developer");

/// The names of keys in the ontology are those of winit. The compiler sees to it that none is missing here.
macro_rules! key_codes {
    ($key:expr, $($name:ident)*) => {
        match $key {
            $(Key::$name => Some(KeyCode::$name),)*
            Key::MouseLeft | Key::MouseRight => None,
        }
    };
}

fn code(key: Key) -> Option<KeyCode> {
    key_codes!(key, KeyA KeyC KeyD KeyE KeyF KeyG KeyM KeyQ KeyR KeyS KeyT KeyV KeyW
        Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 F1 F2 F3 F4 F5 F6 F7 F8 F9 F11
        Space ControlLeft ShiftLeft Escape Minus Equal NumpadAdd NumpadSubtract BracketLeft BracketRight
        ArrowUp ArrowDown ArrowLeft ArrowRight PageUp PageDown Backspace Enter)
}

fn button(key: Key) -> Option<MouseButton> {
    match key {
        Key::MouseLeft => Some(MouseButton::Left),
        Key::MouseRight => Some(MouseButton::Right),
        _ => None,
    }
}

/// What all keys of this build do.
#[derive(Debug)]
pub struct Keys {
    bindings: Vec<KeyBinding>,
    help: Vec<HelpLine>,
}

impl Keys {
    pub fn new(defs: &ClientDefinitions) -> Self {
        let bindings = defs.key_bindings.iter().filter(|one| FOR_DEVELOPERS || !one.for_developers).cloned().collect();
        let help = defs.help_lines.iter().filter(|one| FOR_DEVELOPERS || !one.helps_developers).cloned().collect();
        Self { bindings, help }
    }

    /// Everything that a key does, with the place that it leads to.
    pub fn of(&self, pressed: KeyCode) -> impl Iterator<Item = (Action, Option<&str>)> {
        let means = move |one: &&KeyBinding| one.keys.iter().any(|key| code(*key) == Some(pressed));
        self.bindings.iter().filter(means).map(|one| (one.does, one.goes_to.as_deref()))
    }

    pub fn of_button(&self, pressed: MouseButton) -> Option<Action> {
        self.bindings.iter().find(|one| one.keys.iter().any(|key| button(*key) == Some(pressed))).map(|one| one.does)
    }

    /// The lines of the help, with a tab between a key and what it does.
    pub fn help(&self) -> impl Iterator<Item = String> {
        self.help.iter().map(|line| {
            let indent = if line.indented { "    " } else { "" };
            let says = line.says.as_ref().map_or_else(String::new, |says| format!("\t{says}"));
            format!("{indent}{}{says}", line.about_keys)
        })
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
        self.down.iter().any(|key| self.keys.of(*key).any(|(does, _)| does == action))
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
