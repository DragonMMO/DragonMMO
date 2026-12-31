//! Trees, rocks and ground plants. The ontology lists them.

use std::io;
use std::path::Path;

use defs::{Definitions, Plant, Scenery};

/// Kinds of trees and rocks.
pub use defs::SceneryKind as Sort;

#[derive(Clone, Debug)]
pub struct Nature {
    /// Trees and rocks, which the land places one by one. Tiles name them by their place here.
    pub objects: Vec<Scenery>,
    /// Plants that the renderer scatters around the camera.
    pub plants: Vec<Plant>,
}

impl Nature {
    pub fn new(defs: &Definitions) -> Self {
        Self { objects: defs.scenery.clone(), plants: defs.plants.clone() }
    }

    /// From the folder `assets/data`.
    pub fn read(data: &Path) -> io::Result<Self> {
        Ok(Self::new(&Definitions::read(data)?))
    }
}

/// How wide the crown is, from its middle to its edge as a share of the height. Nothing for what has
/// no leaves.
// fixed: they follow from the models of the trees
pub fn crown(sort: Sort) -> Option<f32> {
    match sort {
        Sort::Grand => Some(0.13),
        Sort::Pine => Some(0.15),
        Sort::Broadleaf => Some(0.27),
        Sort::Young => Some(0.3),
        Sort::Dead | Sort::Rock | Sort::Cliff => None,
    }
}
