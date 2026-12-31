//! Which keys do what.

use std::collections::HashSet;

use flight::anatomy::{ADULT, HATCHLING};
use glam::Vec3;
use winit::keyboard::KeyCode;

pub const HELP: &[&str] = &[
    "Mouse\twhere to go (click to start, Esc to stop)",
    "Left button\tbreathe fire",
    "E\thold and fly low over a sheep to grab it, keep holding to eat it, release to carry it",
    "Q\tdrop it, or toss it up",
    "Meters\tfire and stamina above, food left, water right",
    "Drink\tswim in fresh water without breathing fire",
    "Right button\tlook around",
    "On the ground",
    "    W A S D\twalk, with Shift run, with Ctrl slowly",
    "    Space\tleap into the air, best from a run or a cliff",
    "In the air, without a key it stays in place",
    "    W\tfly where you look, with Shift fast",
    "    W and look down\tdive, look up to pull out",
    "    A, D\tto the sides",
    "    S\tbrake, then back",
    "    Space, Ctrl\trise, go down and land (C does too)",
    "R\tcall",
    "M, - and =\tmute, quieter and louder",
    "Wheel\tdistance, or speed of the free camera",
    "[ ]\tyounger, older",
    "F\tfree camera",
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
