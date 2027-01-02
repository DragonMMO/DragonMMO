//! Saves hold the whole state of a simulation, and a version for when that changes. What belongs to it is in the ontology:
//! the components of each kind of entity, and what is saved of the world.

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::components::{AnimalEntity, DragonEntity, SAVE_VERSION, SavedWorld, TroutEntity};
use crate::{Id, Simulation};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Save {
    version: u32,
    world: SavedWorld,
    dragons: Vec<DragonEntity>,
    animals: Vec<AnimalEntity>,
    trout: Vec<TroutEntity>,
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

    /// For tests: the first dragon is behind the second one, which has no mind and glides on. It is faster by so
    /// many metres per second.
    // fixed: about as far apart as in a chase
    #[doc(hidden)]
    pub fn place_behind(&mut self, faster: f32) {
        let [first, second, ..] = &mut self.dragons[..] else { return };
        let (anatomy, ahead, turn) = (&second.body.anatomy, second.body.dragon.ahead(), second.body.dragon.turn);
        // However it came, it has the speed of a long glide now.
        let velocity = ahead * flight::pilot::CRUISE * flight::pilot::unit(anatomy);
        let behind = ahead * (6.0 * anatomy.size + 1.2 * faster);
        second.body.dragon = flight::Dragon::flying(second.body.dragon.position, velocity, turn);
        first.body.dragon = flight::Dragon::flying(second.body.dragon.position - behind.as_dvec3(), velocity + ahead * faster, turn);
        second.intent.steer = flight::Steer { aim: ahead, ahead: 1.0, ..Default::default() };
        second.rival = None;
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
        let (dragons, animals, trout) = (DragonEntity::all(world), AnimalEntity::all(world), TroutEntity::all(world));
        Save { version: SAVE_VERSION, world: SavedWorld::of(world), dragons, animals, trout }
    }

    /// Puts everything back as it was.
    pub fn load(&mut self, save: &Save) {
        let old: Vec<Entity> = self.world.query_filtered::<Entity, With<Id>>().iter(&self.world).collect();
        for entity in old {
            self.world.despawn(entity);
        }
        let Save { world, dragons, animals, trout, .. } = save.clone();
        world.insert_into(&mut self.world);
        dragons.into_iter().for_each(|dragon| dragon.spawn(&mut self.world));
        animals.into_iter().for_each(|animal| animal.spawn(&mut self.world));
        trout.into_iter().for_each(|trout| trout.spawn(&mut self.world));
        // There may be herds by now that the save doesn't know. They come one after the other.
        crate::pasture::settle(&mut self.world);
    }
}

#[cfg(test)]
mod tests {
    use dragon_core::EntityId;
    use dragon_core::glam::{DVec3, Quat, Vec3};
    use flight::{Limb, Part};
    use protocol::fireball::Struck;
    use world::burns::{Burns, Lit, Square, Tree};

    use crate::breath::Drop;
    use crate::carcass::Loose;
    use crate::fireball::{Ball, Blast};
    use crate::splash::Met;

    /// What a save only holds while something happens. `tests/headless.rs` measures all the rest.
    #[test]
    fn drops_balls_carcasses_and_fires_are_as_long_as_their_version_was() {
        fn length(of: &impl serde::Serialize) -> usize {
            postcard::to_stdvec(of).unwrap().len()
        }
        let drop = Drop { at: DVec3::ZERO, velocity: Vec3::ZERO, age: 0.0, met: Met::Glanced };
        let held = Some((EntityId(1), Limb::Jaws));
        let (turn, velocity, spin, off) = (Quat::IDENTITY, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
        let loose = Loose { turn, velocity, spin, held, off, alive: true, gone: 0.0, since: 0.0, by: Some(EntityId(1)), lies: 0.0 };
        let tree = Tree { lit: Some(1), at: Vec3::ZERO, reach: 0.0, gone: 0.0 };
        let mut burns = Burns::default();
        burns.light(Square(1), 1, 1);
        burns.light_tree(1, tree.clone());
        let lit = Lit { land: vec![(Square(1), 1)], trees: vec![(1, tree)] };
        let (id, by, mass, oil, charge) = (EntityId(1), EntityId(1), 0.0, 0.0, 0.0);
        let ball = Ball { id, by, mass, oil, charge, at: DVec3::ZERO, velocity, age: 0.0, leaves: 0.0 };
        let (on, part) = (Struck::Air, Some((Part::Body, 1)));
        let blast = Blast { ball: id, by, mass, oil, charge, at: DVec3::ZERO, out: Vec3::ZERO, velocity, on, part };
        let all = [length(&drop), length(&loose), length(&burns), length(&lit), length(&ball), length(&blast)];
        let now = (crate::Save::VERSION, all);
        assert_eq!(
            now,
            (32, [41, 70, 37, 27, 58, 66]),
            "if one of these types has changed, raise saveVersion in ontology/data/world.jsonld, and then write it here"
        );
    }
}
