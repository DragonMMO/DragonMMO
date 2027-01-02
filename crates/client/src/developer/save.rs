//! Puts changed numbers into the ontology, by running the same `dragon-ontology apply` that one can run by hand. That
//! checks everything first, and changes nothing if something is wrong. The game itself never writes to the data.

use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// What came of it: nothing more to say, or why it didn't work.
pub type Saved = Result<(), String>;

/// A check that is under way. It takes seconds, and the game goes on meanwhile.
pub struct Saving(Receiver<Saved>);

impl Saving {
    /// Hands over the changes, as `Tune::listed` has them.
    pub fn begin(changes: String, ontology: PathBuf) -> Self {
        let (tell, told) = channel();
        // If the game ends before that, nobody wants to know any more, and the command still finishes what it began.
        std::thread::spawn(move || tell.send(apply("uv", &changes, &std::env::temp_dir(), &ontology)));
        Self(told)
    }

    /// What came of it, as soon as that is clear.
    pub fn done(&self) -> Option<Saved> {
        match self.0.try_recv() {
            Ok(saved) => Some(saved),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("The check stopped before it was done".into())),
        }
    }
}

fn apply(uv: &str, changes: &str, folder: &Path, ontology: &Path) -> Saved {
    let (path, mut file) = own_file(folder).map_err(|error| format!("The changes can't be handed over: {error}"))?;
    let handed = file.write_all(changes.as_bytes()).map_err(|error| format!("The changes can't be handed over: {error}"));
    drop(file);
    let done = handed.and_then(|()| run(uv, &path, ontology));
    // It was only for this. What somebody exported is in a file of its own, and stays.
    let _ = std::fs::remove_file(&path);
    done
}

/// A file that nobody had before. Whatever is there already belongs to somebody else.
fn own_file(folder: &Path) -> std::io::Result<(PathBuf, File)> {
    let mut number = 0;
    loop {
        let path = folder.join(format!("dragon-changes-{}-{number}.json", std::process::id()));
        match File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists && number < 100 => number += 1,
            Err(error) => return Err(error),
        }
    }
}

fn run(uv: &str, changes: &Path, ontology: &Path) -> Saved {
    let instead = "\"Only export\" still writes them to tuned.json";
    if !ontology.join("data").is_dir() {
        return Err(format!("There is no ontology beside this game, so they can't go into it. {instead}"));
    }
    let mut command = Command::new(uv);
    command.args(["run", "dragon-ontology", "apply"]).arg(changes).current_dir(ontology).stdin(Stdio::null());
    // Python on Windows would say letters that nobody can read.
    let done = command.env("PYTHONIOENCODING", "utf-8").env("NO_COLOR", "1").output().map_err(|error| match error.kind() {
        ErrorKind::NotFound => format!("Saving needs uv, which isn't installed. {instead}"),
        _ => format!("uv doesn't start: {error}. {instead}"),
    })?;
    if done.status.success() {
        return Ok(());
    }
    let said = [&done.stderr, &done.stdout].map(|said| String::from_utf8_lossy(said).trim().to_string());
    Err(said.iter().filter(|said| !said.is_empty()).cloned().collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_is_told() {
        let folder = std::env::temp_dir().join(format!("dragon-save-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("ontology/data")).unwrap();
        // Somebody else has a file there already.
        let other = folder.join(format!("dragon-changes-{}-0.json", std::process::id()));
        std::fs::write(&other, "theirs").unwrap();
        let none = apply("uv", "{}", &folder, &folder).unwrap_err();
        assert!(none.contains("no ontology") && none.contains("tuned.json"), "{none}");
        let none = apply("a-program-that-nobody-has", "{}", &folder, &folder.join("ontology")).unwrap_err();
        assert!(none.contains("needs uv") && none.contains("tuned.json"), "{none}");
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "theirs");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "its own file is gone again");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
