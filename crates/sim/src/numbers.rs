//! All numbers from `assets/data` that the simulation needs.

use std::io;
use std::path::Path;

use defs::Definitions;
use flight::Poses;
use world::read_text;

use crate::hunt::Hunting;
use crate::{Flocks, Spray};

#[derive(Clone)]
pub struct Numbers {
    pub poses: Poses,
    pub spray: Spray,
    pub flocks: Flocks,
    pub hunting: Hunting,
    pub defs: Definitions,
}

impl Numbers {
    /// From the folder `assets/data`.
    pub fn read(data: &Path) -> io::Result<Self> {
        let poses: Poses = read_text(data.join("poses.ron"))?;
        Ok(Self {
            poses: poses.check().map_err(io::Error::other)?,
            spray: read_text(data.join("breath.ron"))?,
            flocks: read_text(data.join("sheep.ron"))?,
            hunting: read_text(data.join("hunt.ron"))?,
            defs: Definitions::read(data)?,
        })
    }
}
