//! Saves hold the whole state of a simulation, and a version for when that changes.

use bevy_ecs::prelude::*;
use dragon_core::{EntityId, PlayerId};
use flight::{Anatomy, Steer, Style};
use looks::Look;
use serde::{Deserialize, Serialize};

use super::burn::Fire;
use super::fireball::Fireballs;
use super::{
    Body, Breath, Clock, Fighter, Grip, Hunt, Id, Needs, NextId, Pilot, Rival, Seed, Sheep, Simulation, Thirst, Traits, Trout, Wish,
};

/// Raise it whenever [`Save`] changes.
const VERSION: u32 = 24;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Save {
    version: u32,
    clock: Clock,
    next: u64,
    seed: u64,
    dragons: Vec<Dragon>,
    sheep: Vec<(EntityId, Sheep)>,
    trout: Vec<(EntityId, Trout)>,
    balls: Fireballs,
    fire: Fire,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Dragon {
    id: EntityId,
    pilot: Option<PlayerId>,
    wish: Steer,
    mass: f32,
    state: flight::Dragon,
    style: Style,
    look: Look,
    breath: Breath,
    hunt: Hunt,
    needs: Needs,
    thirst: Thirst,
    fighter: Fighter,
    grip: Grip,
    mind: Option<Rival>,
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

    /// For tests: the first dragon is behind the second one, which has no mind and glides on. It is faster by so
    /// many metres per second.
    #[doc(hidden)]
    pub fn place_behind(&mut self, faster: f32) {
        let [first, second, ..] = &mut self.dragons[..] else { return };
        let (anatomy, ahead, turn) = (Anatomy::new(second.mass), second.state.ahead(), second.state.turn);
        // However it came, it has the speed of a long glide now.
        let velocity = ahead * flight::pilot::CRUISE * flight::pilot::unit(&anatomy);
        second.state = flight::Dragon::flying(second.state.position, velocity, turn);
        let behind = ahead * (6.0 * anatomy.size + 1.2 * faster);
        first.state = flight::Dragon::flying(second.state.position - behind.as_dvec3(), velocity + ahead * faster, turn);
        second.wish = Steer { aim: ahead, ahead: 1.0, ..Steer::default() };
        second.mind = None;
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SaveError> {
        let (version, _) = postcard::take_from_bytes::<u32>(bytes).map_err(|_| SaveError::Damaged)?;
        if version != VERSION {
            return Err(SaveError::Version(version));
        }
        postcard::from_bytes(bytes).map_err(|_| SaveError::Damaged)
    }
}

impl Simulation {
    pub fn save(&mut self) -> Save {
        let mut all = self.world.query::<(
            &Id,
            Option<&Pilot>,
            &Wish,
            (&Body, &Traits),
            (&Breath, &Hunt, &Needs, &Thirst),
            (&Fighter, &Grip),
            Option<&Rival>,
        )>();
        let mut dragons: Vec<Dragon> = all
            .iter(&self.world)
            .map(|(id, pilot, wish, (body, traits), (breath, hunt, needs, thirst), (fighter, grip), mind)| Dragon {
                id: id.0,
                pilot: pilot.map(|pilot| pilot.0),
                wish: wish.0,
                mass: body.anatomy.mass,
                state: body.dragon.clone(),
                style: body.style,
                look: traits.0,
                breath: breath.clone(),
                hunt: hunt.clone(),
                needs: needs.clone(),
                thirst: thirst.clone(),
                fighter: fighter.clone(),
                grip: grip.clone(),
                mind: mind.cloned(),
            })
            .collect();
        dragons.sort_by_key(|dragon| dragon.id);
        let mut all = self.world.query::<(&Id, &Sheep)>();
        let mut sheep: Vec<_> = all.iter(&self.world).map(|(id, sheep)| (id.0, sheep.clone())).collect();
        sheep.sort_by_key(|(id, _)| *id);
        let mut all = self.world.query::<(&Id, &Trout)>();
        let mut trout: Vec<_> = all.iter(&self.world).map(|(id, trout)| (id.0, trout.clone())).collect();
        trout.sort_by_key(|(id, _)| *id);
        let (next, seed) = (self.world.resource::<NextId>().0, self.world.resource::<Seed>().0);
        let (clock, fire) = (self.world.resource::<Clock>().clone(), self.world.resource::<Fire>().clone());
        let balls = self.world.resource::<Fireballs>().clone();
        Save { version: VERSION, clock, next, seed, dragons, sheep, trout, balls, fire }
    }

    /// Puts everything back as it was.
    pub fn load(&mut self, save: &Save) {
        let old: Vec<Entity> = self.world.query_filtered::<Entity, With<Id>>().iter(&self.world).collect();
        for entity in old {
            self.world.despawn(entity);
        }
        self.world.insert_resource(save.clock.clone());
        self.world.insert_resource(NextId(save.next));
        self.world.insert_resource(Seed(save.seed));
        self.world.insert_resource(save.fire.clone());
        self.world.insert_resource(save.balls.clone());
        for dragon in &save.dragons {
            let body = Body { anatomy: Anatomy::new(dragon.mass), dragon: dragon.state.clone(), style: dragon.style };
            let own = (dragon.breath.clone(), dragon.hunt.clone(), dragon.needs.clone(), dragon.thirst.clone());
            let fights = (dragon.fighter.clone(), dragon.grip.clone());
            let mut new = self.world.spawn((Id(dragon.id), Wish(dragon.wish), body, Traits(dragon.look), own, fights));
            if let Some(pilot) = dragon.pilot {
                new.insert(Pilot(pilot));
            }
            if let Some(mind) = &dragon.mind {
                new.insert(mind.clone());
            }
        }
        for (id, sheep) in &save.sheep {
            self.world.spawn((Id(*id), sheep.clone()));
        }
        for (id, trout) in &save.trout {
            self.world.spawn((Id(*id), trout.clone()));
        }
    }
}
