//! What somebody did. Which deeds there are and what is known about each is in the ontology, in schema/deeds.ttl.

use defs::{DeedName, FormName};
use dragon_core::EntityId;
use dragon_core::glam::DVec3;
use serde::{Deserialize, Serialize};

/// It is only there once, also if it was done to somebody. Whoever wants to know what happened to a dragon looks at `to`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deed {
    pub deed: DeedName,
    /// Nobody, if it happened by itself.
    pub who: Option<EntityId>,
    /// The animal or the dragon that it was done to.
    pub to: Option<EntityId>,
    /// What that is, if it is an animal: the number of its creature, and its form. It may be gone by now.
    pub creature: Option<(u32, FormName)>,
    /// How well done that is: nothing at 0, right at 1, and burnt at 2.
    pub toasted: f32,
    pub at: DVec3,
    /// How much of it there was. What that is in is up to the deed.
    pub much: f32,
}

impl Deed {
    /// Something that has to do with nobody else.
    pub fn new(deed: DeedName, who: EntityId, at: DVec3) -> Self {
        Self { deed, who: Some(who), to: None, creature: None, toasted: 0.0, at, much: 0.0 }
    }

    /// For a fixed order. Nobody does the same to the same one twice in a tick.
    pub fn key(&self) -> (Option<EntityId>, Option<EntityId>, usize) {
        (self.who, self.to, self.deed as usize)
    }
}
