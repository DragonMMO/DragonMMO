//! What others can see of the effects that are on a dragon.

use serde::{Deserialize, Serialize};

/// An effect that is on a dragon. What it does, and how it looks, is said in the ontology.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    /// Its place in the list of effects.
    pub which: u32,
    /// How many times as much it does as usual.
    pub power: f32,
    /// Seconds until it is over.
    pub left: f32,
}
