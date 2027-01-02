//! The body of a dragon in the simulation, and how it gets to a place. How it moves is the business of `flight`.

use bevy_ecs::prelude::*;
use defs::Diet;
use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::pilot::{CRUISE, unit};
use flight::{Anatomy, Dragon, Style};
use looks::Look;
use serde::{Deserialize, Serialize};
use world::island::Island;

use crate::Id;
use crate::breath::Jet;
use crate::components::{Appearance, BreathReserve, Effects, Fighter, Hunt, Intent, Needs, Thirst};
use crate::grapple::Grip;

/// All joints of a body are solved together, so this stays in one piece.
#[derive(Component, Clone, Debug, Serialize, Deserialize)]
#[serde(from = "Saved", into = "Saved")]
pub(crate) struct Body {
    /// Follows from its mass.
    pub anatomy: Anatomy,
    pub dragon: Dragon,
    pub style: Style,
}

/// All that a new dragon has, but for whoever controls it.
pub(crate) type NewDragonBundle = (Id, Intent, Body, Appearance, BreathReserve, Jet, Hunt, Needs, Thirst, Fighter, Effects, Grip);

/// A dragon that wants nothing yet.
pub(crate) fn hatched(id: Id, diet: &Diet, anatomy: Anatomy, dragon: Dragon, look: Look) -> NewDragonBundle {
    let body = Body { anatomy, dragon, style: Style::default() };
    let own = (BreathReserve::full(), Jet::default(), Hunt::default(), Needs::new(diet), Thirst::default(), Fighter::new());
    let (breath, jet, hunt, needs, thirst, fighter) = own;
    (id, Intent::default(), body, Appearance { look }, breath, jet, hunt, needs, thirst, fighter, Effects::default(), Grip::default())
}

/// What a save keeps of it.
#[derive(Serialize, Deserialize)]
struct Saved {
    mass: f32,
    dragon: Dragon,
    style: Style,
}

impl From<Saved> for Body {
    fn from(Saved { mass, dragon, style }: Saved) -> Self {
        Self { anatomy: Anatomy::new(mass), dragon, style }
    }
}

impl From<Body> for Saved {
    fn from(Body { anatomy, dragon, style }: Body) -> Self {
        Self { mass: anatomy.mass, dragon, style }
    }
}

impl PartialEq for Body {
    fn eq(&self, other: &Self) -> bool {
        self.anatomy.mass == other.anatomy.mass && self.dragon == other.dragon && self.style == other.style
    }
}

/// Whether the cave has room for a dragon that stands there, from its head to the end of its tail, and
/// a little more to move.
// fixed: they follow from the shape of the model, in metres ahead and up
fn fits(island: &Island, anatomy: &Anatomy, floor: DVec3, ahead: Vec3) -> bool {
    [(7.0, 4.5), (0.0, 3.5), (-7.5, 1.5)].into_iter().all(|(far, high)| {
        let p = (ahead * far + Vec3::Y * high) * anatomy.size;
        island.in_cave(floor + p.as_dvec3())
    })
}

/// A dragon at a place: on its feet if there is ground close below, and else in a glide.
// fixed: they only keep a dragon that somebody put there out of the ground
pub(crate) fn put(island: &Island, anatomy: &Anatomy, at: DVec3, ahead: Vec3) -> Dragon {
    let ahead = ahead.with_y(0.0).normalize_or(Vec3::NEG_Z);
    let floor = island.floor(at);
    if island.in_cave(at) && !fits(island, anatomy, at.with_y(floor), ahead) {
        // Whoever has outgrown the nest is in the air in front of it.
        let out = island.info.cave.out;
        let outside = island.place("cliffs").unwrap_or(at + out.as_dvec3() * 140.0);
        return put(island, anatomy, outside, out);
    }
    let dry = island.in_cave(at) || island.water(at.x, at.z).is_none_or(|level| f64::from(level) < floor + 0.3);
    if dry && at.y - floor < f64::from(3.0 + anatomy.stand * 2.0) {
        return Dragon::standing(anatomy, at.with_y(floor), ahead);
    }
    let yaw = (-ahead.x).atan2(-ahead.z);
    Dragon::flying(at, ahead * CRUISE * unit(anatomy), Quat::from_rotation_y(yaw))
}
