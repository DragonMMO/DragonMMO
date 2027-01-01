//! Keeps the shapes and colours of all dragons that are to be seen, so each is only made once.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rayon::prelude::*;
use world::skin::Skin;

use crate::body::{Figure, Point, Tailor};
use crate::coat::Coat;
use crate::{Catalogue, Look};

/// Steps from an adult to a hatchling. A dragon that grows gets a new shape with each.
const AGES: f32 = 160.0;
/// How many calls long a shape stays that nobody asks for. The game calls once or twice for each picture.
const KEPT: u64 = 600;

/// What one dragon looks like at its age.
#[derive(Clone, Debug, Default)]
pub struct Dress {
    pub figure: Figure,
    pub points: Vec<Point>,
    pub coat: Coat,
}

pub struct Wardrobe {
    tailor: Tailor,
    catalogue: Catalogue,
    /// Each with the last call that asked for it.
    made: HashMap<(Look, u16), (Arc<Dress>, u64)>,
    calls: u64,
}

impl Wardrobe {
    /// `skin` is the model of a dragon.
    pub fn new(skin: &Skin, catalogue: Catalogue) -> Result<Self, String> {
        Ok(Self { tailor: Tailor::new(skin)?, catalogue: catalogue.check()?, made: HashMap::new(), calls: 0 })
    }

    /// From now on traits mean something else.
    pub fn tune(&mut self, catalogue: Catalogue) -> Result<(), String> {
        (self.catalogue, self.made) = (catalogue.check()?, HashMap::new());
        Ok(())
    }

    pub fn catalogue(&self) -> &Catalogue {
        &self.catalogue
    }

    /// One for each dragon: its look, and how young it is, from 0 to 1. Those that nobody asked for in a while go away.
    pub fn dress(&mut self, dragons: &[(Look, f32)]) -> Vec<Arc<Dress>> {
        let key = |&(look, young): &(Look, f32)| (look, (young.clamp(0.0, 1.0) * AGES).round() as u16);
        self.calls += 1;
        let now = self.calls;
        let mut missing: Vec<(Look, u16)> = dragons.iter().map(key).filter(|key| !self.made.contains_key(key)).collect();
        if !missing.is_empty() {
            self.made.retain(|_, (_, last)| *last + KEPT > now);
            let mut seen = HashSet::new();
            missing.retain(|key| seen.insert(*key));
            let make = |&(look, age): &(Look, u16)| {
                let (values, young) = (self.catalogue.values(&look), f32::from(age) / AGES);
                let points = self.tailor.points(&values, young);
                let figure = self.tailor.figure(&values, young, &points);
                ((look, age), (Arc::new(Dress { figure, points, coat: Coat::new(&values, young) }), now))
            };
            let made: Vec<_> = missing.par_iter().map(make).collect();
            self.made.extend(made);
        }
        let mut wears = |dragon: &(Look, f32)| {
            let (dress, last) = self.made.get_mut(&key(dragon))?;
            *last = now;
            Some(dress.clone())
        };
        dragons.iter().filter_map(&mut wears).collect()
    }
}
