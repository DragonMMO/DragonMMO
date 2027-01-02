//! Balls of fire in the air, and what is left where one bursts.

use dragon_core::EntityId;
use dragon_core::glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};

/// A ball of fire that flies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ball {
    pub id: EntityId,
    /// Whoever threw it.
    pub by: EntityId,
    pub at: DVec3,
    pub velocity: Vec3,
    /// Compared with one of an adult.
    pub size: f32,
    /// Seconds since it left the jaws.
    pub age: f32,
}

/// What a ball hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Struck {
    /// Nothing. It burned up on its way.
    Air,
    /// Ground, or a rock.
    Land,
    Tree,
    Water,
    Dragon(EntityId),
    Animal(EntityId),
}

/// A ball that burst in this tick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Blast {
    /// The ball that it was, and whoever threw that.
    pub ball: EntityId,
    pub by: EntityId,
    pub at: DVec3,
    /// Away from what it hit.
    pub out: Vec3,
    /// How the ball flew.
    pub velocity: Vec3,
    pub size: f32,
    pub on: Struck,
}

impl Ball {
    /// The ball between this one and a later one. `t` runs from 0 to 1.
    pub fn blend(&self, later: &Self, t: f64) -> Self {
        let s = t as f32;
        let at = self.at.lerp(later.at, t);
        Self { at, velocity: self.velocity.lerp(later.velocity, s), age: self.age + (later.age - self.age) * s, ..later.clone() }
    }

    /// The same on the last bit of its way, before it bursts.
    pub fn ends(&self, blast: &Blast, t: f64) -> Self {
        Self { at: self.at.lerp(blast.at, t), ..self.clone() }
    }
}
