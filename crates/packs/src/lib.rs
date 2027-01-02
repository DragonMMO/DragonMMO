//! Makes and gets the packs of large assets. Git would keep every old version of them forever, so they are files of a
//! release on GitHub instead.

mod list;
mod start;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use rayon::prelude::*;
use serde::Serialize;
use sha2::{Digest, Sha256};

use list::{Files, Here, Pack, Packs};
pub use start::{find, in_project, ready};

/// What these packs hold. Creatures have packs by a rule, so that a new one needs no change here:
/// - `creature-<name>` is all that the game loads for one, which is the folder `assets/creatures/<name>`.
/// - `<name>` is the work on its model that Git doesn't keep, which is [`WORK`] in `art/<name>`.
///
/// `.gitignore` names the same places. A file anywhere else shows up in Git as new, so none is forgotten.
const PACKS: [(&str, &[&str]); 5] = [
    ("textures", &["assets/textures"]),
    ("models", &["assets/models"]),
    ("island", &["assets/island"]),
    ("sounds", &["assets/sounds"]),
    (
        "dragon",
        &[
            "art/dragon/Dragon.blend",
            "art/dragon/Dragon.fbx",
            "art/dragon/Dragon.glb",
            "art/dragon/DragonBaby.glb",
            "art/dragon/DragonFemale.glb",
            "art/dragon/DragonGrowth.glb",
            "art/dragon/DragonLooks.bin",
            "art/dragon/renders",
            "art/dragon/textures",
        ],
    ),
];
const CREATURE: &str = "creature-";
/// Folders, and the ends of files that lie next to them.
const WORK: ([&str; 2], [&str; 2]) = (["renders", "textures"], [".blend", ".glb"]);

/// The README shows it, so it stays in Git.
const PICTURE: &str = "art/dragon/renders/dragon_family.png";

const HEAD: &str = "\
// The packs of large assets that fit this version of the code. `tools fetch` gets them, and `tools pack` writes this
// file. Don't edit the packs by hand.
";

/// Whether the game runs without it. It is for work on a model.
fn art(name: &str) -> bool {
    name == "dragon" || !name.starts_with(CREATURE) && !PACKS.iter().any(|(own, _)| *own == name)
}

/// All packs that there are: those in the list, and those that the files on this PC would make.
fn names(root: &Path, list: &Packs) -> io::Result<BTreeSet<String>> {
    let mut names: BTreeSet<String> = PACKS.iter().map(|(name, _)| name.to_string()).chain(list.packs.keys().cloned()).collect();
    for (place, before, holds) in [("assets/creatures", CREATURE, ""), ("art", "", "model.json")] {
        let place = root.join(place);
        for entry in if place.is_dir() { fs::read_dir(place)?.collect() } else { Vec::new() } {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() && entry.path().join(holds).exists() && plain(&name) {
                names.insert(format!("{before}{name}"));
            }
        }
    }
    Ok(names)
}

/// Whether this can be the name of a creature. Packs come from others, and their names become folders.
fn plain(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|letter| matches!(letter, 'a'..='z' | '0'..='9' | '_' | '-'))
}

/// Makes a pack of everything that has changed, and writes the new ones into the list. The words can name packs, and
/// then it leaves out the others.
pub fn pack(root: &Path, folder: &Path, words: &[String]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let assets = root.join("assets");
    let mut list = Packs::read(&assets)?;
    let mut names = names(root, &list)?;
    known(&names, words)?;
    names.retain(|name| words.is_empty() || words.contains(name));
    let made: Vec<Option<(Pack, Files)>> =
        names.par_iter().map(|name| make(root, folder, name, list.packs.get(name))).collect::<io::Result<_>>()?;
    let mut paths = Vec::new();
    for (name, made) in names.iter().zip(made) {
        let Some((pack, files)) = made else { continue };
        paths.push(format!("\"{}\"", folder.join(pack.file(name)).display()));
        save(&Here::path(&assets, name), "", &Here { pack: pack.sha256.clone(), files })?;
        list.packs.insert(name.clone(), pack);
    }
    if paths.is_empty() {
        println!("Nothing has changed.");
        return Ok(());
    }
    save(&Packs::path(&assets), HEAD, &list)?;
    println!("\nassets/packs.ron names the new packs. Publish them before you push it:\n");
    println!("gh release upload assets {}", paths.join(" "));
    Ok(())
}

fn known(names: &BTreeSet<String>, words: &[String]) -> io::Result<()> {
    let Some(other) = words.iter().find(|word| !names.contains(*word)) else { return Ok(()) };
    let all: Vec<&str> = names.iter().map(String::as_str).collect();
    Err(wrong(format!("there is no pack {other}. There are {}", all.join(", "))))
}

fn make(root: &Path, folder: &Path, name: &str, known: Option<&Pack>) -> io::Result<Option<(Pack, Files)>> {
    let here = Here::read(&root.join("assets"), name)?;
    let now = files(root, name)?;
    if now.is_empty() && here.is_none() && known.is_some() {
        println!("{name}: not on this PC, stays as it is");
        return Ok(None);
    }
    let before = match (known, here) {
        // Without this, a pack made from old or missing files would take away the work of others.
        (Some(known), here) => here
            .filter(|here| here.pack == known.sha256)
            .map(|here| here.files)
            .ok_or_else(|| wrong(format!("{name}: assets/packs.ron names a pack that isn't on this PC. Run `tools fetch {name}` first")))?,
        (None, _) => Files::new(),
    };
    if now == before {
        println!("{name}: no change");
        return Ok(None);
    }
    if now.is_empty() {
        return Err(wrong(format!("{name}: has no files")));
    }

    let part = folder.join(format!("{name}.part"));
    let mut archive = tar::Builder::new(GzEncoder::new(BufWriter::new(File::create(&part)?), Compression::default()));
    for path in now.keys() {
        // No dates and no owner, so that the same files always make the same pack.
        let bytes = fs::read(root.join(path))?;
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        archive.append_data(&mut header, path, &bytes[..])?;
    }
    archive.into_inner()?.finish()?.flush()?;
    let pack = Pack { sha256: hash(File::open(&part)?)?, bytes: fs::metadata(&part)?.len() };
    fs::rename(&part, folder.join(pack.file(name)))?;

    let new = now.keys().filter(|path| !before.contains_key(*path)).count();
    let gone = before.keys().filter(|path| !now.contains_key(*path)).count();
    let changed = now.iter().filter(|(path, sum)| before.get(*path).is_some_and(|old| old != *sum)).count();
    println!("{name}: {new} new, {changed} changed, {gone} gone, {} MB", pack.bytes.div_ceil(1 << 20));
    Ok(Some((pack, now)))
}

/// Gets the packs that fit this version of the code. The words can name packs, `replace` puts files back that were
/// changed here, and `from` takes the packs out of a folder and not from the net.
pub fn fetch(root: &Path, words: &[String]) -> io::Result<()> {
    let assets = root.join("assets");
    let list = Packs::read(&assets)?;
    let mut names = Vec::new();
    let (mut replace, mut from) = (false, None);
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "replace" => replace = true,
            "from" => from = Some(Path::new(words.next().ok_or_else(|| wrong("from needs a folder"))?)),
            _ => names.push(word.clone()),
        }
    }
    known(&list.packs.keys().cloned().collect(), &names)?;
    if names.is_empty() {
        let wanted = |name: &&String| !art(name) || Here::path(&assets, name).is_file();
        names.extend(list.packs.keys().filter(wanted).cloned());
    }
    bring(root, &names, from, replace)
}

fn bring(root: &Path, names: &[String], from: Option<&Path>, replace: bool) -> io::Result<()> {
    let list = Packs::read(&root.join("assets"))?;
    // One pack that can't come shouldn't hold up the others.
    let failed: Vec<String> =
        names.iter().filter_map(|name| get(root, name, &list, from, replace).err().map(|error| format!("{name}: {error}"))).collect();
    if failed.is_empty() { Ok(()) } else { Err(wrong(failed.join("\n"))) }
}

fn get(root: &Path, name: &str, list: &Packs, from: Option<&Path>, replace: bool) -> io::Result<()> {
    let pack = list.packs.get(name).ok_or_else(|| wrong("isn't in assets/packs.ron"))?;
    let assets = root.join("assets");
    let here = Here::read(&assets, name)?;
    let same = here.as_ref().is_some_and(|here| here.pack == pack.sha256);
    let before = here.map(|here| here.files).unwrap_or_default();
    let now = files(root, name)?;
    // Files that were changed here and would be lost.
    let clash = |new: &Files| -> io::Result<Vec<String>> {
        let ours = |path: &String, sum: &String| now.get(path).is_some_and(|mine| mine != sum && before.get(path) != Some(mine));
        let clash: Vec<String> = new.iter().filter(|(path, sum)| ours(path, sum)).map(|(path, _)| path.clone()).collect();
        if clash.is_empty() || replace {
            return Ok(clash);
        }
        let some = clash.iter().take(5).cloned().collect::<Vec<_>>().join("\n    ");
        Err(wrong(format!(
            "{} files were changed on this PC, so nothing was replaced:\n    {some}\n  \
             `tools fetch {name} replace` gets the others and moves yours to assets/.packs/replaced",
            clash.len()
        )))
    };
    if same {
        clash(&before)?;
        if before.iter().all(|(path, sum)| now.get(path) == Some(sum)) {
            println!("{name}: already here");
            return Ok(());
        }
    }

    let folder = assets.join(".packs");
    fs::create_dir_all(&folder)?;
    let archive = from.unwrap_or(&folder).join(pack.file(name));
    if from.is_none() {
        println!("{name}: {} MB", pack.bytes.div_ceil(1 << 20));
        download(&format!("{}{}", list.source, pack.file(name)), &archive, pack.bytes)?;
    }
    let open = |error| wrong(format!("{}: {error}", archive.display()));
    if hash(File::open(&archive).map_err(open)?)? != pack.sha256 {
        if from.is_none() {
            fs::remove_file(&archive)?;
        }
        return Err(wrong("the pack arrived damaged. Try again"));
    }

    let mut new = Files::new();
    read(&archive, name, |path, bytes| {
        new.insert(path, hash(bytes)?);
        Ok(())
    })?;
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
    for path in clash(&new)? {
        let aside = folder.join("replaced").join(time.to_string()).join(&path);
        fs::create_dir_all(aside.parent().unwrap_or(&folder))?;
        fs::rename(root.join(&path), aside)?;
    }
    // Each file appears whole or not at all, so that a fetch that was cut off can simply run again.
    let part = folder.join(format!("{name}.part"));
    read(&archive, name, |path, bytes| {
        if now.get(&path) != new.get(&path) {
            let to = root.join(&path);
            fs::create_dir_all(to.parent().unwrap_or(root))?;
            fs::write(&part, bytes)?;
            fs::rename(&part, to)?;
        }
        Ok(())
    })?;
    for (path, sum) in &before {
        if !new.contains_key(path) && now.get(path) == Some(sum) {
            fs::remove_file(root.join(path))?;
        }
    }
    println!("{name}: {} files are in place", new.len());
    save(&Here::path(&assets, name), "", &Here { pack: pack.sha256.clone(), files: new })?;
    if from.is_none() {
        fs::remove_file(&archive)?;
    }
    Ok(())
}

/// Goes on where an earlier try stopped. Windows and nearly every Linux have curl.
fn download(from: &str, to: &Path, bytes: u64) -> io::Result<()> {
    let length = || fs::metadata(to).map_or(0, |file| file.len());
    if length() > bytes {
        fs::remove_file(to)?;
    }
    loop {
        let before = length();
        if before == bytes {
            return Ok(());
        }
        let mut curl = Command::new(curl());
        curl.args(["--fail", "--location", "--retry", "5", "--continue-at", "-", "--progress-bar", "--output"]).arg(to).arg(from);
        let status = curl.status().map_err(|error| wrong(format!("the program curl does the download, but it didn't start: {error}")))?;
        if status.success() {
            return Ok(());
        }
        if length() <= before {
            return Err(wrong(format!("couldn't download {from}. The next try goes on where this one stopped")));
        }
        println!("The connection broke off. It goes on from there.");
    }
}

/// The one of Windows. By its name alone, Windows would first take a file next to the game, such as another download.
fn curl() -> PathBuf {
    let own = std::env::var_os("SystemRoot").map(|root| Path::new(&root).join("System32/curl.exe"));
    own.filter(|path| path.is_file()).unwrap_or_else(|| "curl".into())
}

fn read(archive: &Path, name: &str, mut each: impl FnMut(String, &[u8]) -> io::Result<()>) -> io::Result<()> {
    let mut archive = tar::Archive::new(GzDecoder::new(BufReader::new(File::open(archive)?)));
    let mut bytes = Vec::new();
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        if !entry.header().entry_type().is_file() || !belongs(name, &path) {
            return Err(wrong(format!("the pack holds {path}, which doesn't belong in it")));
        }
        bytes.clear();
        entry.read_to_end(&mut bytes)?;
        each(path, &bytes)?;
    }
    Ok(())
}

/// Whether a pack may write this path. Without this, one from a stranger could write anywhere on the disk.
fn belongs(name: &str, path: &str) -> bool {
    let simple = !path.contains(['\\', ':']) && path.split('/').all(|part| !matches!(part, "" | "." | ".."));
    let within = |place: &str| path.strip_prefix(place).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    let work = |rest: &str| match rest.split_once('/') {
        Some((folder, _)) => WORK.0.contains(&folder),
        None => WORK.1.iter().any(|end| rest.ends_with(end)),
    };
    let own = match PACKS.iter().find(|(pack, _)| *pack == name) {
        Some((_, places)) => places.iter().any(|place| within(place)),
        None if name.starts_with(CREATURE) => within(&places(name)[0]),
        None => path.strip_prefix(&places(name)[0]).and_then(|rest| rest.strip_prefix('/')).is_some_and(work),
    };
    simple && plain(name) && path != PICTURE && own
}

/// Where the files of a pack are, maybe next to others.
fn places(name: &str) -> Vec<String> {
    match (PACKS.iter().find(|(pack, _)| *pack == name), name.strip_prefix(CREATURE)) {
        (Some((_, places)), _) => places.iter().map(|place| place.to_string()).collect(),
        (None, Some(creature)) => vec![format!("assets/creatures/{creature}")],
        (None, None) => vec![format!("art/{name}")],
    }
}

/// The files of a pack that are on this PC.
fn paths(root: &Path, name: &str) -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    for place in places(name) {
        walk(root, place, &mut found)?;
    }
    found.retain(|path| belongs(name, path));
    Ok(found)
}

fn files(root: &Path, name: &str) -> io::Result<Files> {
    paths(root, name)?.into_par_iter().map(|path| Ok((path.clone(), hash(File::open(root.join(path))?)?))).collect()
}

fn walk(root: &Path, place: String, found: &mut Vec<String>) -> io::Result<()> {
    let path = root.join(&place);
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            let name = entry?.file_name();
            let name = name.to_str().ok_or_else(|| wrong(format!("{place} has a file with a name that isn't text")))?;
            // What systems leave behind in folders.
            if !name.starts_with('.') && !matches!(name, "desktop.ini" | "Thumbs.db") {
                walk(root, format!("{place}/{name}"), found)?;
            }
        }
    } else if path.is_file() {
        found.push(place);
    }
    Ok(())
}

fn hash(mut from: impl Read) -> io::Result<String> {
    let mut sum = Sha256::new();
    let mut piece = vec![0; 1 << 16];
    loop {
        match from.read(&mut piece)? {
            0 => return Ok(sum.finalize().iter().map(|byte| format!("{byte:02x}")).collect()),
            count => sum.update(&piece[..count]),
        }
    }
}

fn save(path: &Path, head: &str, what: &impl Serialize) -> io::Result<()> {
    let text = ron::ser::to_string_pretty(what, ron::ser::PrettyConfig::new().new_line("\n")).map_err(io::Error::other)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let part = PathBuf::from(format!("{}.part", path.display()));
    fs::write(&part, format!("{head}{text}\n"))?;
    fs::rename(part, path)
}

fn wrong(why: impl Into<String>) -> io::Error {
    io::Error::other(why.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CREATURES: [&str; 2] = ["goat", "sheep"];
    /// The packs that the game runs without.
    pub const ART: [&str; 3] = ["dragon", "goat", "sheep"];

    /// An empty project folder that goes away after the test.
    pub struct Project(pub PathBuf);

    impl Project {
        /// Not even a folder.
        pub fn empty(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("dragon-packs-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            Self(root)
        }

        pub fn new(name: &str) -> Self {
            let project = Self::empty(name);
            project.put("assets/packs.ron", "(source: \"\", packs: {})");
            project
        }

        /// One with a file in every pack.
        pub fn full(name: &str) -> Self {
            let project = Self::new(name);
            for (_, places) in PACKS {
                for place in places {
                    let path = if place.contains('.') { place.to_string() } else { format!("{place}/deep/one") };
                    project.put(&path, place);
                }
            }
            for name in CREATURES {
                project.put(&format!("assets/creatures/{name}/model.skin"), name);
                for path in ["model.json", "README.md", "Body.glb", "textures/wool.png", "renders/side/one.png"] {
                    project.put(&format!("art/{name}/{path}"), name);
                }
            }
            project.put("assets/textures/two", "two");
            project
        }

        pub fn put(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        /// The names of all packs in its list.
        pub fn list(&self) -> Vec<String> {
            Packs::read(&self.0.join("assets")).unwrap().packs.into_keys().collect()
        }

        pub fn text(&self, path: &str) -> Option<String> {
            fs::read_to_string(self.0.join(path)).ok()
        }

        pub fn packs(&self) -> PathBuf {
            self.0.join("made")
        }

        pub fn pack(&self) -> io::Result<()> {
            pack(&self.0, &self.packs(), &[])
        }

        /// Takes over the list of another project, as `git pull` would, and gets its packs.
        fn follow(&self, other: &Self, words: &[&str]) -> io::Result<()> {
            fs::copy(other.0.join("assets/packs.ron"), self.0.join("assets/packs.ron")).unwrap();
            let folder = other.packs().display().to_string();
            fetch(&self.0, &[words, &["from", &folder]].concat().iter().map(|word| word.to_string()).collect::<Vec<_>>())
        }
    }

    impl Drop for Project {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn packs_bring_every_file_to_another_pc() {
        let (a, b) = (Project::full("bring-a"), Project::new("bring-b"));
        a.put(PICTURE, "stays in Git");
        a.pack().unwrap();
        b.follow(&a, &[]).unwrap();
        assert_eq!(b.text("assets/textures/two").as_deref(), Some("two"));
        for name in ART {
            assert!(paths(&b.0, name).unwrap().is_empty(), "the game doesn't need the art");
        }
        b.follow(&a, &ART).unwrap();
        assert_eq!(a.list(), ["creature-goat", "creature-sheep", "dragon", "goat", "island", "models", "sheep", "sounds", "textures"]);
        for name in &a.list() {
            assert_eq!(files(&a.0, name).unwrap(), files(&b.0, name).unwrap());
        }
        assert_eq!(b.text("art/goat/Body.glb").as_deref(), Some("goat"));
        for path in [PICTURE, "art/goat/model.json", "art/goat/README.md"] {
            assert_eq!(b.text(path), None, "that is in Git");
        }
    }

    #[test]
    fn only_changed_packs_are_made_again() {
        let a = Project::full("again");
        a.pack().unwrap();
        let first = Packs::read(&a.0.join("assets")).unwrap().packs;
        a.put("assets/sounds/new", "new");
        a.pack().unwrap();
        let second = Packs::read(&a.0.join("assets")).unwrap().packs;
        for name in &a.list() {
            assert_eq!(first[name] == second[name], name != "sounds", "{name}");
        }
        fs::remove_file(a.0.join("assets/sounds/new")).unwrap();
        a.pack().unwrap();
        assert_eq!(first, Packs::read(&a.0.join("assets")).unwrap().packs, "the same files make the same pack");
    }

    #[test]
    fn one_can_make_only_some_packs() {
        let a = Project::full("some");
        let words = ["creature-goat", "goat"].map(String::from);
        pack(&a.0, &a.packs(), &words).unwrap();
        assert_eq!(a.list(), words);
        let error = pack(&a.0, &a.packs(), &["cow".into()]).unwrap_err().to_string();
        assert!(error.contains("no pack cow") && error.contains("creature-sheep"), "{error}");
    }

    #[test]
    fn a_new_version_replaces_only_what_nobody_changed() {
        let (a, b) = (Project::full("replace-a"), Project::new("replace-b"));
        a.pack().unwrap();
        b.follow(&a, &[]).unwrap();
        b.put("assets/textures/two", "mine");
        b.put("assets/textures/extra", "mine too");
        a.put("assets/textures/two", "theirs");
        a.put("assets/models/deep/one", "newer");
        fs::remove_file(a.0.join("assets/textures/deep/one")).unwrap();
        a.pack().unwrap();
        fs::copy(a.0.join("assets/packs.ron"), b.0.join("assets/packs.ron")).unwrap();

        let error = b.follow(&a, &[]).unwrap_err().to_string();
        assert!(error.contains("assets/textures/two") && !error.contains("extra"), "{error}");
        assert_eq!(b.text("assets/textures/two").as_deref(), Some("mine"));
        assert_eq!(b.text("assets/models/deep/one").as_deref(), Some("newer"), "the other packs come all the same");
        assert!(b.pack().is_err(), "a pack without the work of others can't be made");

        b.follow(&a, &["replace"]).unwrap();
        assert_eq!(b.text("assets/textures/two").as_deref(), Some("theirs"));
        assert_eq!(b.text("assets/textures/extra").as_deref(), Some("mine too"));
        assert_eq!(b.text("assets/textures/deep/one"), None);
        let aside = fs::read_dir(b.0.join("assets/.packs/replaced")).unwrap().next().unwrap().unwrap().path();
        assert_eq!(fs::read_to_string(aside.join("assets/textures/two")).unwrap(), "mine");
    }

    #[test]
    fn lost_files_come_back_and_damaged_packs_dont() {
        let (a, b) = (Project::full("lost-a"), Project::new("lost-b"));
        a.pack().unwrap();
        b.follow(&a, &[]).unwrap();
        fs::remove_file(b.0.join("assets/island/deep/one")).unwrap();
        b.follow(&a, &[]).unwrap();
        assert_eq!(b.text("assets/island/deep/one").as_deref(), Some("assets/island"));

        fs::remove_file(b.0.join("assets/island/deep/one")).unwrap();
        for file in fs::read_dir(a.packs()).unwrap() {
            fs::write(file.unwrap().path(), "damaged").unwrap();
        }
        assert!(b.follow(&a, &[]).unwrap_err().to_string().contains("damaged"));
        assert_eq!(b.text("assets/island/deep/one"), None);
    }

    #[test]
    fn a_pack_writes_only_into_its_own_places() {
        for path in ["assets/textures/a.tex", "assets/textures/trees/a.tex"] {
            assert!(belongs("textures", path), "{path}");
        }
        for path in ["assets/textures/../../x", "/assets/textures/a", "C:/x", "assets/textures/a:b", "assets/data/a", ""] {
            assert!(!belongs("textures", path), "{path}");
        }
        assert!(belongs("creature-goat", "assets/creatures/goat/model.skin") && belongs("goat", "art/goat/renders/a/b.png"));
        for path in ["art/goat/model.json", "art/goat/a/Goat.glb", "art/goat", "art/goats/Goat.glb", "assets/creatures/goat/model.skin"] {
            assert!(!belongs("goat", path), "{path}");
        }
        for name in ["creature-..", "creature-", "creature-goat/..", "..", ""] {
            assert!(!belongs(name, "assets/creatures/goat/model.skin") && !belongs(name, "art/x.glb"), "{name}");
        }
        assert!(
            belongs("dragon", "art/dragon/Dragon.glb") && !belongs("dragon", "art/dragon/Dragon.glb.exe") && !belongs("dragon", PICTURE)
        );
    }

    #[test]
    fn git_ignores_what_is_in_the_packs() {
        let ignored = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.gitignore")).unwrap();
        for place in PACKS.iter().flat_map(|(_, places)| *places) {
            let lines = [format!("/{place}"), format!("/{place}/"), format!("/{place}/*")];
            assert!(ignored.lines().any(|line| lines.iter().any(|wanted| wanted == line)), "{place} is missing in .gitignore");
        }
        let (folders, ends) = WORK;
        let work = folders.iter().map(|folder| format!("/art/*/{folder}/*")).chain(ends.iter().map(|end| format!("/art/*/*{end}")));
        for place in work.chain(["/assets/creatures/".into()]) {
            assert!(ignored.lines().any(|line| line == place), "{place} is missing in .gitignore");
        }
    }

    /// Without its pack, the game of everybody else would have no model for it.
    #[test]
    fn every_creature_has_a_pack() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let creatures = fs::read_to_string(root.join("ontology/creature-numbers.txt")).unwrap();
        let packs = Packs::read(&root.join("assets")).unwrap().packs;
        for name in creatures.lines().filter_map(|line| line.split_once("Creature_")).map(|(_, name)| name.trim().to_lowercase()) {
            let pack = format!("{CREATURE}{name}");
            assert!(packs.contains_key(&pack), "assets/packs.ron has no {pack}. `tools pack <folder> {pack}` makes it");
        }
    }
}
