//! All numbers from `assets/data` that the simulation needs.

use std::io;
use std::path::Path;

use defs::Definitions;
use flight::Poses;
use world::read_text;

#[derive(Clone)]
pub struct Numbers {
    pub poses: Poses,
    pub defs: Definitions,
}

impl Numbers {
    /// From the folder `assets/data`.
    pub fn read(data: &Path) -> io::Result<Self> {
        let poses: Poses = read_text(data.join("poses.ron"))?;
        Ok(Self { poses: poses.check().map_err(io::Error::other)?, defs: Definitions::read(data)? })
    }
}
