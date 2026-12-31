//! The island as data: terrain tiles, weather, and the formats of models and textures.

pub mod burns;
pub mod cave;
pub mod crag;
pub mod fresh;
pub mod island;
pub mod model;
pub mod nature;
pub mod nets;
pub mod noise;
pub mod packs;
pub mod skin;
pub mod texture;
pub mod tile;
pub mod tiles;
pub mod trunks;
pub mod wind;

use std::io;
use std::path::Path;

/// Reads one of the text files that hold numbers and lists.
pub fn read_text<T: serde::de::DeserializeOwned>(path: impl AsRef<Path>) -> io::Result<T> {
    let path = path.as_ref();
    let wrong = |why: String| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {why}", path.display()));
    let text = std::fs::read_to_string(path).map_err(|error| wrong(error.to_string()))?;
    ron::from_str(&text).map_err(|error| wrong(error.to_string()))
}
