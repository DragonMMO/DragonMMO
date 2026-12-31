//! How a system brings entities into the world and takes them out of it. Plain `Commands` could do anything to anyone, and
//! nobody would see it from outside. Whoever has one of these shows for which kind of entity, and the contract of a system
//! is compared with that.
#![allow(clippy::disallowed_types)] // This is what stands between a system and `Commands`.

use std::marker::PhantomData;

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;

/// Only there so that a system that asks for a [`Spawner`] or a [`Remover`] shows it.
#[derive(Resource)]
pub(crate) struct MaySpawn<K: Send + Sync + 'static>(PhantomData<K>);
#[derive(Resource)]
pub(crate) struct MayRemove<K: Send + Sync + 'static>(PhantomData<K>);

pub(crate) fn permit<K: Send + Sync + 'static>(world: &mut World) {
    world.insert_resource(MaySpawn::<K>(PhantomData));
    world.insert_resource(MayRemove::<K>(PhantomData));
}

/// Brings in entities of one kind. They are there when the next system begins.
#[derive(SystemParam)]
pub(crate) struct Spawner<'w, 's, K: Send + Sync + 'static> {
    commands: Commands<'w, 's>,
    _may: Res<'w, MaySpawn<K>>,
}

impl<K: Send + Sync + 'static> Spawner<'_, '_, K> {
    pub fn spawn(&mut self, bundle: impl Bundle) {
        self.commands.spawn(bundle);
    }
}

/// Takes entities of one kind away. They are gone when the next system begins.
#[derive(SystemParam)]
pub(crate) struct Remover<'w, 's, K: Send + Sync + 'static> {
    commands: Commands<'w, 's>,
    _may: Res<'w, MayRemove<K>>,
}

impl<K: Send + Sync + 'static> Remover<'_, '_, K> {
    pub fn remove(&mut self, entity: Entity) {
        self.commands.entity(entity).despawn();
    }
}
