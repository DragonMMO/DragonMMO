//! Saves hold the whole state of a simulation, and a version for when that changes. What belongs to it is in the ontology:
//! the components of each kind of entity, and what is saved of the world.

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::components::{DragonEntity, SAVE_VERSION, SavedWorld, SheepEntity};
use crate::{Id, Simulation};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Save {
    version: u32,
    world: SavedWorld,
    dragons: Vec<DragonEntity>,
    sheep: Vec<SheepEntity>,
}

#[derive(Debug)]
pub enum SaveError {
    Damaged,
    /// Made by a version that this one can't read.
    Version(u32),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Damaged => write!(f, "the save is damaged"),
            Self::Version(version) => write!(f, "the save has version {version}, and this game reads {SAVE_VERSION}"),
        }
    }
}

impl std::error::Error for SaveError {}

impl Save {
    /// Belongs into the name of its file, so that games of different versions leave each other's saves alone.
    pub const VERSION: u32 = SAVE_VERSION;

    pub fn to_bytes(&self) -> Vec<u8> {
        postcard::to_stdvec(self).expect("a save has nothing that can't be written")
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SaveError> {
        let (version, _) = postcard::take_from_bytes::<u32>(bytes).map_err(|_| SaveError::Damaged)?;
        if version != SAVE_VERSION {
            return Err(SaveError::Version(version));
        }
        postcard::from_bytes(bytes).map_err(|_| SaveError::Damaged)
    }
}

impl Simulation {
    pub fn save(&mut self) -> Save {
        let world = &mut self.world;
        Save { version: SAVE_VERSION, world: SavedWorld::of(world), dragons: DragonEntity::all(world), sheep: SheepEntity::all(world) }
    }

    /// Puts everything back as it was.
    pub fn load(&mut self, save: &Save) {
        let old: Vec<Entity> = self.world.query_filtered::<Entity, With<Id>>().iter(&self.world).collect();
        for entity in old {
            self.world.despawn(entity);
        }
        let Save { world, dragons, sheep, .. } = save.clone();
        world.insert_into(&mut self.world);
        dragons.into_iter().for_each(|dragon| dragon.spawn(&mut self.world));
        sheep.into_iter().for_each(|sheep| sheep.spawn(&mut self.world));
    }
}
