//! Which keys do what.

use std::collections::HashSet;

use flight::anatomy::{ADULT, HATCHLING};
use glam::Vec3;
use winit::keyboard::KeyCode;

pub const HELP: &[&str] = &[
    "Mouse\twhere to go (click to start, Esc to stop)",
    "Left button\tbreathe fire",
    "E\thold to grab a sheep and eat it, release to carry it",
    "Q\tdrop it, or toss it up",
    "Meters\tfire and stamina above, food left, water right",
    "Drink\tswim in fresh water without breathing fire",
    "Right button\tlook around",
    "On the ground",
    "    W A S D\twalk, with Shift run, with Ctrl slowly",
    "    Space\tleap into the air, best from a run or a cliff",
    "In the air, without a key it glides",
    "    W, S\tbeat the wings, brake",
    "    Look down\tdive, faster with W or Shift",
    "\tlook up, Space or S to pull out",
    "    A, D\tturn",
    "    Space, C\tclimb, go down and land",
    "    Shift\twith all its strength",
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
        let axis = |more: KeyCode, less: KeyCode| f32::from(self.0.contains(&more)) - f32::from(self.0.contains(&less));
        Vec3::new(axis(KeyCode::KeyD, KeyCode::KeyA), axis(KeyCode::Space, KeyCode::KeyC), axis(KeyCode::KeyW, KeyCode::KeyS))
    }

    pub fn fast(&self) -> bool {
        self.0.contains(&KeyCode::ShiftLeft)
    }

    pub fn slow(&self) -> bool {
        self.0.contains(&KeyCode::ControlLeft)
    }
}
