//! Saves hold the whole state of a simulation, and a version for when that changes.

use bevy_ecs::prelude::*;
use dragon_core::{EntityId, PlayerId};
use flight::{Anatomy, Steer, Style};
use serde::{Deserialize, Serialize};

use super::burn::Fire;
use super::{Body, Breath, Clock, Hunt, Id, Needs, NextId, Pilot, Sheep, Simulation, Wish};

/// Raise it whenever [`Save`] changes.
const VERSION: u32 = 13;
/// The matching flight state before hydration was added.
const WITHOUT_WATER: u32 = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Save {
    version: u32,
    clock: Clock,
    next: u64,
    dragons: Vec<Dragon>,
    sheep: Vec<(EntityId, Sheep)>,
    fire: Fire,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Dragon<N = Needs> {
    id: EntityId,
    pilot: Option<PlayerId>,
    wish: Steer,
    mass: f32,
    state: flight::Dragon,
    style: Style,
    breath: Breath,
    hunt: Hunt,
    needs: N,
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
            Self::Version(version) => write!(f, "the save has version {version}, and this game reads {VERSION}"),
        }
    }
}

impl std::error::Error for SaveError {}

impl Save {
    pub fn to_bytes(&self) -> Vec<u8> {
        postcard::to_stdvec(self).expect("a save has nothing that can't be written")
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SaveError> {
        let (version, _) = postcard::take_from_bytes::<u32>(bytes).map_err(|_| SaveError::Damaged)?;
        if version == WITHOUT_WATER {
            // The only field of Needs was the full belly. Keep the rest of the save intact.
            type Previous = (u32, Clock, u64, Vec<Dragon<f32>>, Vec<(EntityId, Sheep)>, Fire);
            let (_, clock, next, old, sheep, fire): Previous = postcard::from_bytes(bytes).map_err(|_| SaveError::Damaged)?;
            let dragons = old
                .into_iter()
                .map(|dragon| {
                    let Dragon { id, pilot, wish, mass, state, style, breath, hunt, needs: fed } = dragon;
                    Dragon { id, pilot, wish, mass, state, style, breath, hunt, needs: Needs { fed, water: 1.0 } }
                })
                .collect();
            return Ok(Self { version: VERSION, clock, next, dragons, sheep, fire });
        }
        if version != VERSION {
            return Err(SaveError::Version(version));
        }
        postcard::from_bytes(bytes).map_err(|_| SaveError::Damaged)
    }
}

impl Simulation {
    pub fn save(&mut self) -> Save {
        let mut all = self.world.query::<(&Id, Option<&Pilot>, &Wish, &Body, &Breath, &Hunt, &Needs)>();
        let mut dragons: Vec<Dragon> = all
            .iter(&self.world)
            .map(|(id, pilot, wish, body, breath, hunt, needs)| Dragon {
                id: id.0,
                pilot: pilot.map(|pilot| pilot.0),
                wish: wish.0,
                mass: body.anatomy.mass,
                state: body.dragon.clone(),
                style: body.style,
                breath: breath.clone(),
                hunt: hunt.clone(),
                needs: needs.clone(),
            })
            .collect();
        dragons.sort_by_key(|dragon| dragon.id);
        let mut all = self.world.query::<(&Id, &Sheep)>();
        let mut sheep: Vec<_> = all.iter(&self.world).map(|(id, sheep)| (id.0, sheep.clone())).collect();
        sheep.sort_by_key(|(id, _)| *id);
        let next = self.world.resource::<NextId>().0;
        let (clock, fire) = (self.world.resource::<Clock>().clone(), self.world.resource::<Fire>().clone());
        Save { version: VERSION, clock, next, dragons, sheep, fire }
    }

    /// Puts everything back as it was.
    pub fn load(&mut self, save: &Save) {
        let old: Vec<Entity> = self.world.query_filtered::<Entity, With<Id>>().iter(&self.world).collect();
        for entity in old {
            self.world.despawn(entity);
        }
        self.world.insert_resource(save.clock.clone());
        self.world.insert_resource(NextId(save.next));
        self.world.insert_resource(save.fire.clone());
        for dragon in &save.dragons {
            let body = Body { anatomy: Anatomy::new(dragon.mass), dragon: dragon.state.clone(), style: dragon.style };
            let own = (dragon.breath.clone(), dragon.hunt.clone(), dragon.needs.clone());
            let mut new = self.world.spawn((Id(dragon.id), Wish(dragon.wish), body, own));
            if let Some(pilot) = dragon.pilot {
                new.insert(Pilot(pilot));
            }
        }
        for (id, sheep) in &save.sheep {
            self.world.spawn((Id(*id), sheep.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dragon_core::glam::{DVec3, Quat, Vec3};

    #[test]
    fn migrating_keeps_each_dragons_food_and_starts_it_hydrated() {
        let old = |id, fed| Dragon {
            id: EntityId(id),
            pilot: None,
            wish: Steer::default(),
            mass: 625.0,
            state: flight::Dragon::flying(DVec3::Y, Vec3::X, Quat::IDENTITY),
            style: Style::default(),
            breath: Breath::default(),
            hunt: Hunt::default(),
            needs: fed,
        };
        let dragons = [old(1, 0.2_f32), old(2, 0.7_f32)];
        let world =
            (WITHOUT_WATER, Clock { tick: 10, hour: 13.0 }, 3u64, dragons.as_slice(), Vec::<(EntityId, Sheep)>::new(), Fire::default());
        let bytes = postcard::to_stdvec(&world).unwrap();
        let save = Save::from_bytes(&bytes).unwrap();
        assert_eq!(save.dragons[0].needs, Needs { fed: 0.2, water: 1.0 });
        assert_eq!(save.dragons[1].needs, Needs { fed: 0.7, water: 1.0 });
        assert_eq!(save, Save::from_bytes(&save.to_bytes()).unwrap());
    }
}
