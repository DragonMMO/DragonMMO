//! The skeletons of all creatures, by their numbers. Another thread reads the model of each once such an animal comes near,
//! so that hundreds of creatures take no time when the game starts.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use defs::Creature;
use dragon_core::EntityId;
use dragon_core::glam::DVec3;
use protocol::Animal;
use world::skin::Skin;

use crate::cast::Shown;
use crate::hoofed::{Motion, Rig};
use crate::limp::Held;

/// Farther away than this, an animal is too small to see.
pub const SEEN: f64 = 900.0;
/// From here on, what is needed to draw it gets ready. No dragon flies from here to there before that is done.
pub const SOON: f64 = 1200.0;

enum Stall {
    Empty,
    Opens(JoinHandle<io::Result<Rig>>),
    Full(Box<Rig>),
    /// Its model is missing or wrong. That was said once.
    Broken,
}

/// One for each creature.
pub struct Rigs {
    assets: PathBuf,
    all: Vec<(Creature, Stall)>,
}

impl Rigs {
    pub fn new(assets: &Path, creatures: &[Creature]) -> Self {
        Self { assets: assets.into(), all: creatures.iter().map(|creature| (creature.clone(), Stall::Empty)).collect() }
    }

    /// Starts to read a model, if nobody did.
    pub fn soon(&mut self, creature: u32) {
        let Some((creature, stall @ Stall::Empty)) = self.all.get_mut(creature as usize) else { return };
        let (path, creature) = (creature.folder(&self.assets).join("model.skin"), creature.clone());
        *stall = Stall::Opens(std::thread::spawn(move || {
            let wrong = |why: String| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {why}", path.display()));
            let skin = Skin::load(&path).map_err(|error| wrong(error.to_string()))?;
            Rig::new(&skin, &creature).map_err(wrong)
        }));
    }

    /// The skeleton of a creature, if it has one. This waits for it.
    pub fn of(&mut self, creature: u32) -> Option<&Rig> {
        self.soon(creature);
        let (_, stall) = self.all.get_mut(creature as usize)?;
        if let Stall::Opens(_) = stall {
            let Stall::Opens(opens) = std::mem::replace(stall, Stall::Broken) else { return None };
            match opens.join() {
                Ok(Ok(rig)) => *stall = Stall::Full(Box::new(rig)),
                Ok(Err(error)) => eprintln!("{error}"),
                Err(_) => eprintln!("A model could not be read."),
            }
        }
        if let Stall::Full(rig) = stall { Some(rig) } else { None }
    }

    /// All animals that one can see from a place, as the renderer needs them, by the number of their creature. One whose
    /// animals are only near enough to come into sight soon is there without any. `held` says how far what holds an
    /// animal is drawn from where the simulation has it, and `motions` remembers each of them until the next time.
    pub fn show(
        &mut self,
        animals: &[Animal],
        motions: &mut HashMap<EntityId, Motion>,
        eye: DVec3,
        seconds: f32,
        held: impl Fn(&Animal) -> Option<Held>,
        ground: impl Fn(DVec3) -> f64,
    ) -> Vec<(u32, Vec<Shown>)> {
        let mut all: Vec<_> = self.near(animals, eye).into_iter().map(|creature| (creature, Vec::new())).collect();
        let seen: Vec<_> = animals.iter().filter(|animal| animal.position.distance(eye) < SEEN).collect();
        let ids: HashSet<_> = seen.iter().map(|animal| animal.id).collect();
        motions.retain(|id, _| ids.contains(id));
        for (creature, shown) in &mut all {
            for animal in seen.iter().filter(|animal| animal.creature == *creature) {
                let Some(rig) = self.of(*creature) else { break };
                shown.push(rig.show(animal, motions.entry(animal.id).or_default(), seconds, held(animal), &ground));
            }
        }
        all
    }

    /// The creatures of all animals that one can see from a place, or could soon.
    fn near(&mut self, animals: &[Animal], eye: DVec3) -> Vec<u32> {
        let near = animals.iter().filter(|animal| animal.position.distance(eye) < SOON);
        let mut all: Vec<u32> = near.map(|animal| animal.creature).collect();
        all.sort_unstable();
        all.dedup();
        all.iter().for_each(|&creature| self.soon(creature));
        all
    }
}
