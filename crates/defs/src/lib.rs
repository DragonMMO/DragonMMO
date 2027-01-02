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
    contents: String,
    definitions: T,
}

/// A number for what a file says after its first lines (FNV-1a), the same as the build writes. Line ends don't count.
fn sum(text: &str) -> String {
    let bytes = text.bytes().filter(|byte| *byte != b'\r');
    format!("{:016x}", bytes.fold(0xCBF2_9CE4_8422_2325_u64, |sum, byte| (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3)))
}

/// Reads a generated data file. Refuses one that was made for other types, and one that was changed by hand: only the build
/// knows whether the numbers in it fit together.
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
    let said = text.split_once("contents: \"").and_then(|(_, rest)| rest.split_once("\",\n").or_else(|| rest.split_once("\",\r\n")));
    if said.is_none_or(|(said, rest)| said != sum(rest)) {
        return Err(wrong("was changed by hand. Change ontology/data and run `uv run dragon-ontology build` in ontology/".into()));
    }
    ron::from_str::<File<T>>(&text).map(|file| file.definitions).map_err(|error| wrong(error.to_string()))
}

impl Definitions {
    /// From the folder `assets/data`.
    pub fn read(data: &Path) -> io::Result<Self> {
        read(&data.join("game.ron"), FINGERPRINT)
    }
}

impl Definitions {
    /// The number of a creature by its name, for files and for programs for developers. The game itself goes by numbers.
    pub fn creature(&self, name: &str) -> Option<u32> {
        self.creatures.iter().position(|creature| creature.name == name).map(|number| number as u32)
    }
}

impl Creature {
    /// The body of one of its forms. One that it doesn't have is like its first.
    pub fn form(&self, name: FormName) -> &Form {
        self.forms.iter().find(|form| form.form == name).unwrap_or(&self.forms[0])
    }

    /// Where its model, its pictures and its voice are. `assets` is the folder of all that the game loads.
    pub fn folder(&self, assets: &Path) -> std::path::PathBuf {
        assets.join("creatures").join(&self.name)
    }

    /// How large one of its forms is next to its model. The model of a young one is as large as an adult, so that the same
    /// bones fit both.
    pub fn scale(&self, name: FormName) -> f32 {
        if name == FormName::Young { self.form(name).size / self.forms[0].size } else { 1.0 }
    }
}

impl Fish {
    /// The same for a fish.
    pub fn folder(&self, assets: &Path) -> std::path::PathBuf {
        assets.join("creatures").join(&self.name)
    }
}

/// The body of an animal, by the number of its creature and by its form.
pub fn body_of(creatures: &[Creature], creature: u32, form: FormName) -> &Form {
    creatures[creature as usize].form(form)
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
    fn a_file_that_was_changed_by_hand_is_refused() {
        let text = std::fs::read_to_string(data().join("game.ron")).unwrap();
        let path = std::env::temp_dir().join(format!("dragon-defs-{}.ron", std::process::id()));
        let read = |text: String| {
            std::fs::write(&path, text).unwrap();
            let read = super::read::<Definitions>(&path, FINGERPRINT).map(|_| ()).map_err(|error| error.to_string());
            std::fs::remove_file(&path).unwrap();
            read
        };
        assert_eq!(read(text.replace("\r\n", "\n").replace('\n', "\r\n")), Ok(()), "line ends don't count");
        let error = read(text.replace("day_minutes: ", "day_minutes: 1")).unwrap_err();
        assert!(error.contains("changed by hand") && error.contains("ontology/data"), "{error}");
    }

    #[test]
    fn a_file_for_other_types_is_refused_with_a_way_out() {
        let error = read::<Definitions>(&data().join("game.ron"), "another").unwrap_err().to_string();
        assert!(error.contains("game.ron") && error.contains("dragon-ontology build"), "{error}");
    }
}
