//! The skeletons of all creatures, by their numbers. Another thread reads the model of each once such an animal comes near,
//! so that hundreds of creatures take no time when the game starts.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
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

enum Stall<R> {
    Empty,
    Opens(JoinHandle<io::Result<R>>),
    Full(Box<R>),
    /// Its model is missing or wrong. That was said once.
    Broken,
}

/// Makes a skeleton out of a model, or says what is wrong with that.
type Reads<R> = Arc<dyn Fn(&Skin) -> Result<R, String> + Send + Sync>;

/// The skeletons of all creatures with the same body plan, by their numbers.
pub struct Stable<R> {
    all: Vec<(PathBuf, Reads<R>, Stall<R>)>,
}

impl<R: Send + 'static> Stable<R> {
    /// From the folder of each creature, and how to read its model.
    pub(crate) fn new(all: impl Iterator<Item = (PathBuf, Reads<R>)>) -> Self {
        Self { all: all.map(|(folder, reads)| (folder.join("model.skin"), reads, Stall::Empty)).collect() }
    }

    /// Starts to read a model, if nobody did.
    pub(crate) fn soon(&mut self, number: u32) {
        let Some((path, reads, stall @ Stall::Empty)) = self.all.get_mut(number as usize) else { return };
        let (path, reads) = (path.clone(), reads.clone());
        *stall = Stall::Opens(std::thread::spawn(move || {
            let wrong = |why: String| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {why}", path.display()));
            reads(&Skin::load(&path).map_err(|error| wrong(error.to_string()))?).map_err(wrong)
        }));
    }

    /// The same for all whose numbers these are. Gives each number once, in their order.
    pub(crate) fn all_soon(&mut self, numbers: impl Iterator<Item = u32>) -> Vec<u32> {
        let all: BTreeSet<u32> = numbers.collect();
        all.iter().for_each(|&number| self.soon(number));
        all.into_iter().collect()
    }

    /// The skeleton of a creature, if it has one. This waits for it.
    pub fn of(&mut self, number: u32) -> Option<&R> {
        self.soon(number);
        let (_, _, stall) = self.all.get_mut(number as usize)?;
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
}

/// Those with hooves.
pub struct Rigs(Stable<Rig>);

impl Rigs {
    pub fn new(assets: &Path, creatures: &[Creature]) -> Self {
        Self(Stable::new(creatures.iter().map(|creature| {
            let own = creature.clone();
            let reads: Reads<Rig> = Arc::new(move |skin| Rig::new(skin, &own));
            (creature.folder(assets), reads)
        })))
    }

    /// The skeleton of a creature, if it has one. This waits for it.
    pub fn of(&mut self, creature: u32) -> Option<&Rig> {
        self.0.of(creature)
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
        let near = animals.iter().filter(|animal| animal.position.distance(eye) < SOON);
        let mut all: Vec<_> = self.0.all_soon(near.map(|animal| animal.creature)).into_iter().map(|one| (one, Vec::new())).collect();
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
}
