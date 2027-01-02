//! What the game does about its large assets when it starts: it gets those that are missing or old.
//!
//! In the project folder they go to where the tools make them. A downloaded game keeps them in the folder of its saves,
//! so that the next download finds them there and gets only what has changed.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::{Here, Packs, art, bring, paths};

/// What Git holds of `assets`, and what a download comes with.
const SMALL: [&str; 3] = ["data", "fonts", "packs.ron"];

/// The folder `assets` at one of these places, or in a folder around them.
pub fn find(starts: &[PathBuf]) -> Option<PathBuf> {
    let mut folders = starts.iter().flat_map(|start| start.ancestors()).map(|folder| folder.join("assets"));
    folders.find(|assets| Packs::path(assets).is_file() || whole(assets))
}

/// Whether these assets belong to the project folder, and not to a finished game.
pub fn in_project(assets: &Path) -> bool {
    assets.parent().is_some_and(|root| root.join("Cargo.toml").is_file())
}

/// Gets what is missing or old, and says where the assets of the game are. `home` is the folder of its saves.
pub fn ready(assets: &Path, home: &Path) -> io::Result<PathBuf> {
    ready_from(assets, home, None)
}

fn ready_from(assets: &Path, home: &Path, from: Option<&Path>) -> io::Result<PathBuf> {
    if in_project(assets) {
        let root = assets.parent().unwrap_or(assets);
        let wanted = wanted(root, false)?;
        announce(assets, &wanted)?;
        if let Err(error) = bring(root, &wanted, from, false) {
            // Whoever works on an asset, or is on a train, can still play with what is there.
            if wanted.iter().any(|name| paths(root, name).is_ok_and(|paths| paths.is_empty())) {
                return Err(error);
            }
            println!("{error}\nThe game starts with the files that are here.");
        }
        return Ok(assets.to_path_buf());
    }
    // Somebody put everything into one folder.
    if whole(assets) {
        return Ok(assets.to_path_buf());
    }
    let own = home.join("assets");
    for name in SMALL {
        copy(&assets.join(name), &own.join(name))?;
    }
    let wanted = wanted(home, true)?;
    announce(&own, &wanted)?;
    bring(home, &wanted, from, true)?;
    Ok(own)
}

fn whole(assets: &Path) -> bool {
    assets.join("island/island.ron").is_file()
}

/// The packs to get. A pack with files that no pack brought is left alone, because somebody made them here. With
/// `repair`, one that has lost a file comes again.
fn wanted(root: &Path, repair: bool) -> io::Result<Vec<String>> {
    let assets = root.join("assets");
    let list = Packs::read(&assets)?;
    let mut wanted = Vec::new();
    for (name, pack) in list.packs.iter().filter(|(name, _)| !art(name)) {
        let old = match Here::read(&assets, name)? {
            Some(here) => here.pack != pack.sha256 || repair && here.files.keys().any(|path| !root.join(path).is_file()),
            // The archive goes away when all of its files are in place.
            None => assets.join(".packs").join(pack.file(name)).is_file() || paths(root, name)?.is_empty(),
        };
        if old {
            wanted.push(name.clone());
        }
    }
    Ok(wanted)
}

fn announce(assets: &Path, wanted: &[String]) -> io::Result<()> {
    if !wanted.is_empty() {
        let list = Packs::read(assets)?;
        let bytes: u64 = wanted.iter().filter_map(|name| list.packs.get(name)).map(|pack| pack.bytes).sum();
        println!("The game gets its large files now: {}, {} MB.", wanted.join(", "), bytes.div_ceil(1 << 20));
        println!("This happens once, and again only for what has changed. If it stops, start the game again and it goes on.");
    }
    Ok(())
}

/// Copies a file or a folder, but only what is different.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    let bytes = fs::read(from).map_err(|error| crate::wrong(format!("{}: {error}", from.display())))?;
    if fs::read(to).ok().as_ref() == Some(&bytes) { Ok(()) } else { fs::write(to, bytes) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{ART, Project};

    /// The packs that are in the list of a project and that the game needs.
    const NEEDED: [&str; 4] = ["textures", "models", "island", "sounds"];

    /// What somebody has after unpacking a download of the project `of`.
    fn download(of: &Project, name: &str) -> Project {
        let game = Project::new(name);
        game.put("assets/packs.ron", &of.text("assets/packs.ron").unwrap());
        game.put("assets/data/numbers.ron", "1");
        game.put("assets/fonts/letters", "abc");
        game
    }

    fn made(name: &str) -> Project {
        let a = Project::full(name);
        a.put("assets/island/island.ron", "island");
        a.pack().unwrap();
        a
    }

    fn start(game: &Project, home: &Project, from: &Project) -> io::Result<PathBuf> {
        let assets = find(&[game.0.join("some/folder/in/it")]).expect("there are assets");
        ready_from(&assets, &home.0, Some(&from.packs()))
    }

    #[test]
    fn a_download_fills_the_folder_of_the_saves_once() {
        let (a, home) = (made("first-a"), Project::empty("first-home"));
        let game = download(&a, "first-game");
        assert_eq!(start(&game, &home, &a).unwrap(), home.0.join("assets"));
        assert_eq!(home.text("assets/island/island.ron").as_deref(), Some("island"));
        assert_eq!(home.text("assets/data/numbers.ron").as_deref(), Some("1"));
        assert_eq!(game.text("assets/island/island.ron"), None, "nothing is written next to the game");
        // There is no pack left to get, so it must not look for one.
        start(&game, &home, &Project::empty("first-nothing")).unwrap();

        fs::remove_file(home.0.join("assets/textures/two")).unwrap();
        start(&game, &home, &a).unwrap();
        assert_eq!(home.text("assets/textures/two").as_deref(), Some("two"), "a lost file comes back");
    }

    #[test]
    fn the_next_download_gets_only_what_has_changed() {
        let (a, home) = (made("next-a"), Project::empty("next-home"));
        start(&download(&a, "next-old"), &home, &a).unwrap();
        a.put("assets/sounds/roar", "roar");
        a.pack().unwrap();
        let game = download(&a, "next-new");
        game.put("assets/data/numbers.ron", "2");
        for name in SMALL {
            copy(&game.0.join("assets").join(name), &home.0.join("assets").join(name)).unwrap();
        }
        assert_eq!(wanted(&home.0, true).unwrap(), ["sounds"]);
        // Players don't mend files. What is in the way moves aside.
        home.put("assets/sounds/deep/one", "changed");
        a.put("assets/sounds/deep/one", "newer");
        a.pack().unwrap();
        game.put("assets/packs.ron", &a.text("assets/packs.ron").unwrap());
        start(&game, &home, &a).unwrap();
        assert_eq!(home.text("assets/sounds/roar").as_deref(), Some("roar"));
        assert_eq!(home.text("assets/sounds/deep/one").as_deref(), Some("newer"));
        assert_eq!(home.text("assets/data/numbers.ron").as_deref(), Some("2"));
    }

    #[test]
    fn a_new_project_folder_fills_itself() {
        let (a, home) = (made("clone-a"), Project::empty("clone-home"));
        let b = download(&a, "clone-b");
        b.put("Cargo.toml", "");
        assert!(start(&b, &home, &Project::empty("clone-nothing")).is_err(), "it can't start without them");
        assert_eq!(start(&b, &home, &a).unwrap(), b.0.join("assets"));
        assert_eq!(b.text("assets/island/island.ron").as_deref(), Some("island"));
        assert_eq!(home.text("assets/packs.ron"), None);
        for name in ART {
            assert!(paths(&b.0, name).unwrap().is_empty(), "the game doesn't need the art");
        }
    }

    #[test]
    fn work_in_a_project_folder_is_safe() {
        let (a, home) = (made("work-a"), Project::empty("work-home"));
        let b = download(&a, "work-b");
        b.put("Cargo.toml", "");
        start(&b, &home, &a).unwrap();
        b.put("assets/textures/two", "mine");
        fs::remove_file(b.0.join("assets/models/deep/one")).unwrap();
        a.put("assets/textures/two", "theirs");
        a.pack().unwrap();
        b.put("assets/packs.ron", &a.text("assets/packs.ron").unwrap());
        start(&b, &home, &a).unwrap();
        assert_eq!(b.text("assets/textures/two").as_deref(), Some("mine"));
        assert_eq!(b.text("assets/models/deep/one"), None, "what somebody took out stays out");
    }

    #[test]
    fn files_that_no_pack_brought_stay_as_they_are() {
        let (a, home) = (made("made-a"), Project::empty("made-home"));
        let b = download(&a, "made-b");
        b.put("Cargo.toml", "");
        for name in NEEDED {
            b.put(&format!("assets/{name}/mine"), "mine");
        }
        b.put("assets/creatures/sheep/mine", "mine");
        assert_eq!(wanted(&b.0, false).unwrap(), ["creature-goat"], "a new creature comes, and a changed one stays");
        b.put("assets/creatures/goat/mine", "mine");
        assert!(wanted(&b.0, false).unwrap().is_empty());
        // Unless they come from a pack that was cut off halfway.
        let list = Packs::read(&b.0.join("assets")).unwrap();
        b.put(&format!("assets/.packs/{}", list.packs["models"].file("models")), "half");
        assert_eq!(wanted(&b.0, false).unwrap(), ["models"]);
        assert_eq!(start(&b, &home, &a).unwrap(), b.0.join("assets"));
        assert_eq!(b.text("assets/models/deep/one").as_deref(), Some("assets/models"));
    }

    #[test]
    fn a_folder_with_everything_needs_nothing() {
        let (game, home) = (Project::empty("whole-game"), Project::empty("whole-home"));
        game.put("assets/island/island.ron", "island");
        assert_eq!(start(&game, &home, &home).unwrap(), game.0.join("assets"));
        assert!(!home.0.exists());
    }
}
