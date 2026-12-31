//! All numbers from `assets/data` that the simulation needs.

use std::io;
use std::path::Path;

use flight::Poses;
use looks::Catalogue;
use world::read_text;
use world::wind::Weather;

use crate::combat::Rules;
use crate::hunt::Hunting;
use crate::minds::Minds;
use crate::needs::Diet;
use crate::{Flocks, Shoals, Spray, Start};

#[derive(Clone)]
pub struct Numbers {
    pub weather: Weather,
    pub poses: Poses,
    pub start: Start,
    pub spray: Spray,
    pub flocks: Flocks,
    pub shoals: Shoals,
    pub hunting: Hunting,
    pub diet: Diet,
    pub rules: Rules,
    pub minds: Minds,
    pub looks: Catalogue,
}

impl Numbers {
    /// From the folder `assets/data`.
    pub fn read(data: &Path) -> io::Result<Self> {
        let poses: Poses = read_text(data.join("poses.ron"))?;
        let looks: Catalogue = read_text(data.join("looks.ron"))?;
        Ok(Self {
            weather: read_text(data.join("weather.ron"))?,
            poses: poses.check().map_err(io::Error::other)?,
            start: read_text(data.join("dragon.ron"))?,
            spray: read_text(data.join("breath.ron"))?,
            flocks: read_text(data.join("sheep.ron"))?,
            shoals: read_text(data.join("trout.ron"))?,
            hunting: read_text(data.join("hunt.ron"))?,
            diet: read_text(data.join("needs.ron"))?,
            rules: read_text(data.join("combat.ron"))?,
            minds: read_text(data.join("minds.ron"))?,
            looks: looks.check().map_err(|error| io::Error::other(format!("looks.ron: {error}")))?,
        })
    }
}
