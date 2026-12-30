//! The large assets aren't in Git. They come as packs, and the list of packs that fit this version of the code is in
//! `assets/packs.ron`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Files by their path from the project folder, each with its SHA-256.
pub type Files = BTreeMap<String, String>;

/// What is in `assets/packs.ron`.
#[derive(Serialize, Deserialize)]
pub struct Packs {
    /// The address that the names of the packs are added to.
    pub source: String,
    pub packs: BTreeMap<String, Pack>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Pack {
    pub sha256: String,
    pub bytes: u64,
}

/// What the last pack brought to this PC. It shows later which files somebody has changed here.
#[derive(Serialize, Deserialize)]
pub struct Here {
    /// The SHA-256 of the pack.
    pub pack: String,
    pub files: Files,
}

impl Packs {
    pub fn path(assets: &Path) -> PathBuf {
        assets.join("packs.ron")
    }

    pub fn read(assets: &Path) -> io::Result<Self> {
        crate::read_text(Self::path(assets))
    }
}

impl Pack {
    /// A new version gets a new name, so that the older ones stay where they are.
    pub fn file(&self, name: &str) -> String {
        format!("{name}-{}.tar.gz", self.sha256.get(..12).unwrap_or(&self.sha256))
    }
}

impl Here {
    pub fn path(assets: &Path, name: &str) -> PathBuf {
        assets.join(".packs").join(name).with_extension("ron")
    }

    /// Nothing, if this pack never came to this PC.
    pub fn read(assets: &Path, name: &str) -> io::Result<Option<Self>> {
        let path = Self::path(assets, name);
        if path.is_file() { crate::read_text(path).map(Some) } else { Ok(None) }
    }
}

/// Packs on this PC that belong to another version of the code. Finished builds have no list, and there it is empty.
pub fn behind(assets: &Path) -> Vec<String> {
    let Ok(list) = Packs::read(assets) else { return Vec::new() };
    let old = |(name, pack): &(String, Pack)| matches!(Here::read(assets, name), Ok(Some(here)) if here.pack != pack.sha256);
    list.packs.into_iter().filter(old).map(|(name, _)| name).collect()
}
