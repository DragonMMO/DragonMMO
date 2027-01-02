//! How a system brings entities into the world and takes them out of it. Plain `Commands` could do anything to anyone, and
//! nobody would see it from outside. Whoever has one of these shows for which kind of entity, and the contract of a system
//! is compared with that.
#![allow(clippy::disallowed_types)] // This is what stands between a system and `Commands`.

use std::marker::PhantomData;

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use defs::Diet;
use flight::{Anatomy, Dragon};

use crate::Id;
use crate::appearance::by_chance;
use crate::body::{Body, NewDragonBundle, hatched};
use crate::components::{DragonEntity, NextId, SheepEntity, SheepIs};
use crate::sheep::NewSheep;

/// A kind of entity that systems may bring in or take away.
pub(crate) trait Kind: Send + Sync + 'static {
    /// All that a new one has.
    type New: Bundle;
    /// What only this kind has.
    type Mark: Component;
}

impl Kind for SheepEntity {
    type New = (Id, NewSheep);
    type Mark = SheepIs;
}

impl Kind for DragonEntity {
    type New = NewDragonBundle;
    type Mark = Body;
}

/// Only there so that a system that asks for a [`Spawner`] or a [`Remover`] shows it.
#[derive(Resource)]
pub(crate) struct MaySpawn<K: Kind>(PhantomData<K>);
#[derive(Resource)]
pub(crate) struct MayRemove<K: Kind>(PhantomData<K>);

pub(crate) fn permit<K: Kind>(world: &mut World) {
    world.insert_resource(MaySpawn::<K>(PhantomData));
    world.insert_resource(MayRemove::<K>(PhantomData));
}

/// Brings in entities of one kind. They are there when the next system begins.
#[derive(SystemParam)]
pub(crate) struct Spawner<'w, 's, K: Kind> {
    commands: Commands<'w, 's>,
    _may: Res<'w, MaySpawn<K>>,
}

impl<K: Kind> Spawner<'_, '_, K> {
    pub fn spawn(&mut self, new: K::New) {
        self.commands.spawn(new);
    }
}

/// Takes entities of one kind away. They are gone when the next system begins.
#[derive(SystemParam)]
pub(crate) struct Remover<'w, 's, K: Kind> {
    commands: Commands<'w, 's>,
    _may: Res<'w, MayRemove<K>>,
}

impl<K: Kind> Remover<'_, '_, K> {
    pub fn remove(&mut self, entity: Entity) {
        self.commands.entity(entity).queue(|entity: EntityWorldMut| {
            assert!(entity.contains::<K::Mark>(), "a system may only take away what it says");
            entity.despawn();
        });
    }
}

/// A new dragon with a look by chance, for whoever has the whole world.
pub(crate) fn hatch(world: &mut World, anatomy: Anatomy, dragon: Dragon) -> Entity {
    let id = Id(world.resource_mut::<NextId>().take());
    let look = by_chance(world, id.0, 0);
    let new = hatched(id, world.resource::<Diet>(), anatomy, dragon, look);
    world.spawn(new).id()
}
