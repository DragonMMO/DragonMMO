//! What the ontology says there is: the types and the numbers that everything in the game shares. The types are generated
//! from `ontology/`, and so is the file with the numbers. This only reads it.

mod generated;

use std::io;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub use generated::*;

/// All definitions of one kind, for a system that uses them.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "ecs", derive(bevy_ecs::prelude::Resource))]
pub struct Every<T: Send + Sync + 'static>(pub Vec<T>);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File<T> {
    fingerprint: String,
    definitions: T,
}

/// Reads a generated data file, and refuses one that was made for other types.
pub fn read<T: DeserializeOwned>(path: &Path, fingerprint: &str) -> io::Result<T> {
    let wrong = |what: String| io::Error::other(format!("{}: {what}", path.display()));
    let text = std::fs::read_to_string(path).map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
    // The types may not fit, so only the fingerprint counts at first.
    let other = text.lines().find_map(|line| line.trim().strip_prefix("fingerprint: \"")?.strip_suffix("\","));
    if other != Some(fingerprint) {
        return Err(wrong(
            "belongs to another version of the game. Run `uv run dragon-ontology build` in ontology/ and compile again".into(),
        ));
    }
    ron::from_str::<File<T>>(&text).map(|file| file.definitions).map_err(|error| wrong(error.to_string()))
}

impl Definitions {
    /// From the folder `assets/data`.
    pub fn read(data: &Path) -> io::Result<Self> {
        read(&data.join("game.ron"), FINGERPRINT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"))
    }

    #[test]
    fn the_generated_file_fits_the_generated_types() {
        Definitions::read(data()).unwrap();
    }

    #[test]
    fn a_file_for_other_types_is_refused_with_a_way_out() {
        let error = read::<Definitions>(&data().join("game.ron"), "another").unwrap_err().to_string();
        assert!(error.contains("game.ron") && error.contains("dragon-ontology build"), "{error}");
    }
}
