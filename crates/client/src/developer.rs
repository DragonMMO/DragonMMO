//! What only builds for development can do: orders that change the world at once, other ways to move, and looking under
//! the hood. Everything of this kind is in this file, and the feature `developer` brings it in. The ontology's build
//! refuses such an order anywhere else in the client, so a release can't have it by accident.

mod knobs;
pub mod tune;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use defs::Definitions;
use flight::Style;
use protocol::Command;

use crate::Playing;
use crate::game::{Game, ME};
use crate::keys::Keys;
use crate::sound::Cue;
use crate::tuning::{Action, ClientDefinitions};

impl Playing {
    /// Does what a key for developers means, if it is one.
    pub fn develop(&mut self, action: Action) {
        match action {
            Action::Opponent => {
                self.game.duel();
                self.game.sounds.toggle(true);
                self.duel.call(true, self.game.caved());
            }
            Action::Part => {
                if self.game.part() {
                    self.game.sounds.toggle(false);
                    self.duel.call(false, false);
                }
            }
            Action::Later | Action::Earlier => {
                let shown = self.game.pass(0.0);
                let step = if action == Action::Later { 1.0 } else { -1.0 };
                self.game.send(Command::SetHour((shown.hour + step).rem_euclid(24.0)));
                self.game.sounds.toggle(step > 0.0);
            }
            Action::Younger | Action::Older => {
                let shown = self.game.pass(0.0);
                let Some(mass) = self.game.me(&shown).map(|dragon| dragon.mass) else { return };
                let mut ages = self.game.defs.ages.iter().map(|age| age.age_mass);
                let next = if action == Action::Older { ages.find(|&age| age > mass * 1.01) } else { ages.rfind(|&age| age < mass * 0.99) };
                if let Some(mass) = next {
                    self.game.send(Command::SetMass(mass));
                    self.game.sounds.toggle(action == Action::Older);
                    self.say(format!("{mass:.0} kg"));
                }
            }
            Action::Numbers => {
                self.numbers = !self.numbers;
                self.game.sounds.toggle(self.numbers);
            }
            Action::Transport => {
                self.game.link.carry = self.game.link.carry.next();
                self.game.sounds.ui(Cue::On);
                self.say(format!("Messages travel through {}", self.game.link.carry.name()));
            }
            Action::Reload => {
                let numbers = self.reload().map_err(|error| error.to_string());
                let read = numbers.and_then(|restart| self.renderer.reload().map(|()| restart));
                self.tell(read, "Reloaded shaders, data and sound levels");
            }
            Action::Style => {
                let shown = self.game.pass(0.0);
                let Some(style) = self.game.me(&shown).map(|dragon| dragon.style) else { return };
                let (style, text) = match style {
                    Style::Reflexes => (Style::Poses, "Flies on key poses"),
                    Style::Poses => (Style::Reflexes, "Flies on trained reflexes"),
                };
                self.game.send(Command::SetStyle(style));
                self.game.sounds.ui(Cue::On);
                self.say(text);
            }
            Action::AnotherLook => {
                self.game.send(Command::SetLook(None));
                self.game.sounds.ui(Cue::On);
            }
            Action::Tune => {
                self.panel.open = !self.panel.open;
                self.game.sounds.toggle(self.panel.open);
            }
            _ => self.turn_knob(action),
        }
    }

    /// What the panel does with a key, while it is open.
    pub fn turn_knob(&mut self, action: Action) {
        if !self.panel.open {
            return;
        }
        if action == Action::TuneExport {
            let path = self.game.assets.join("../tuned.json");
            let done = self.panel.export(&path, &self.game.numbers, &self.game.defs);
            self.game.sounds.ui(if done.is_ok() { Cue::Saved } else { Cue::Error });
            match done {
                Ok(count) => {
                    self.say(format!("{count} changes are in tuned.json. In ontology/: uv run dragon-ontology apply ../tuned.json"))
                }
                Err(error) => self.say(format!("Not exported: {error}")),
            }
            return;
        }
        let (mut numbers, mut client) = (self.game.numbers.clone(), self.game.defs.clone());
        if self.panel.act(action, self.held.fast(), &mut numbers, &mut client) {
            self.game.defs = client;
            self.game.tune(numbers);
            self.refresh();
        }
    }

    /// Everything that keeps a copy of numbers gets the new ones.
    fn refresh(&mut self) {
        let (client, numbers) = (&self.game.defs, &self.game.numbers);
        self.audio.mix(client.sound_mix);
        self.eye.feel = client.camera_feel;
        self.eye.aiming = numbers.aiming;
        self.hints.tune(client, numbers);
        self.marks.tune(client.herd_mark, &numbers.creatures);
        self.pools.tune(client.herd_mark);
        self.duel.tune(client.hint_times);
        self.hotbar.tune(client, numbers);
    }

    /// Takes the numbers that a build of the ontology wrote a moment ago, such as `dragon-ontology watch` does it.
    pub fn take_new_numbers(&mut self) {
        if !self.fresh.look() {
            return;
        }
        let tuned = !self.panel.changes(&self.game.numbers, &self.game.defs).is_empty();
        // What F8 changed is only here, unless `dragon-ontology apply` has just put it into the data.
        if tuned && self.game.read().is_ok_and(|(client, defs)| client != self.game.defs || defs != self.game.numbers) {
            self.game.sounds.ui(Cue::Error);
            self.say("There are new numbers. F5 takes them, and forgets what you changed with F8");
            return;
        }
        let read = self.reload().map_err(|error| format!("The new numbers don't fit, so the old ones stay: {error}"));
        self.tell(read, "Took the new numbers");
    }

    /// Says what came of reading everything again: whether some of it needs a restart, or what is wrong.
    fn tell(&mut self, read: Result<bool, String>, done: &str) {
        self.game.sounds.ui(if read.is_ok() { Cue::On } else { Cue::Error });
        self.say(match read {
            Ok(false) => done.into(),
            Ok(true) => format!("{done}. Trees, plants, and how many animals and fish there are only count after a restart"),
            Err(error) => error,
        });
    }

    /// Reads all numbers again. Says whether some of them only count after a restart.
    fn reload(&mut self) -> std::io::Result<bool> {
        let restart = self.game.reload()?;
        self.fresh = Fresh::new(&self.game.assets);
        self.panel = self.panel.renewed(&self.game.numbers, &self.game.defs);
        self.keys = Arc::new(Keys::new(&self.game.defs));
        self.held.tune(self.keys.clone());
        self.refresh();
        Ok(restart)
    }
}

/// When the data files were written, and how long they are.
type Stamps = [Option<(SystemTime, u64)>; 2];

/// Notices new numbers in the data files.
pub struct Fresh {
    files: [PathBuf; 2],
    /// What the game has.
    taken: Stamps,
    /// What was there at the last look, if that was something else.
    coming: Option<Stamps>,
    next: Instant,
}

impl Fresh {
    pub fn new(assets: &Path) -> Self {
        let files = ["data/game.ron", "data/client.ron"].map(|file| assets.join(file));
        let taken = Self::stamps(&files);
        Self { files, taken, coming: None, next: Instant::now() }
    }

    fn stamps(files: &[PathBuf; 2]) -> Stamps {
        files.each_ref().map(|file| {
            let about = file.metadata().ok()?;
            Some((about.modified().ok()?, about.len()))
        })
    }

    /// Looks now and then. Says once that there is something new, as soon as nobody writes it any more.
    fn look(&mut self) -> bool {
        if Instant::now() < self.next {
            return false;
        }
        self.next = Instant::now() + Duration::from_millis(300);
        let now = Self::stamps(&self.files);
        self.settles(now)
    }

    fn settles(&mut self, now: Stamps) -> bool {
        if now == self.taken {
            self.coming = None;
            return false;
        }
        // Both files are written one after the other, so only what stays the same for a while is complete.
        let done = self.coming == Some(now) && now.iter().all(Option::is_some);
        self.coming = Some(now);
        if done {
            (self.taken, self.coming) = (now, None);
        }
        done
    }
}

impl Game {
    fn read(&self) -> std::io::Result<(ClientDefinitions, Definitions)> {
        let data = self.assets.join("data");
        Ok((ClientDefinitions::read(&data)?, Definitions::read(&data)?))
    }

    /// Reads the numbers in the data files again. Says whether some of them only count after a restart.
    pub fn reload(&mut self) -> std::io::Result<bool> {
        let (client, defs) = self.read()?;
        let old = &self.numbers;
        let restart = old.scenery != defs.scenery
            || old.plants != defs.plants
            || old.regions != defs.regions
            || old.habitats != defs.habitats
            || old.fish_waters != defs.fish_waters;
        self.defs = client;
        self.tune(defs);
        Ok(restart)
    }

    /// Calls an opponent as large as the own dragon to where the player looks. Whichever was there before goes.
    pub fn duel(&mut self) {
        self.part();
        self.send(Command::Duel(self.new.of(ME).map(|me| me.mass)));
    }

    /// Sends all opponents away. Says whether there was one.
    pub fn part(&mut self) -> bool {
        self.send(Command::Duel(None));
        self.new.dragons.iter().any(|dragon| dragon.player.is_none())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use flight::anatomy::{ADULT, HATCHLING};

    use super::Fresh;

    #[test]
    fn new_numbers_are_noticed_once_when_both_files_are_complete() {
        let mut fresh = Fresh::new(std::path::Path::new("nowhere"));
        let at = |second| Some((SystemTime::UNIX_EPOCH + Duration::from_secs(second), 100));
        fresh.taken = [at(1), at(1)];
        assert!(!fresh.settles([at(1), at(1)]), "nothing is new");
        assert!(!fresh.settles([at(5), at(1)]), "the other one may still come");
        assert!(!fresh.settles([at(5), at(6)]), "and there it is");
        assert!(fresh.settles([at(5), at(6)]));
        assert!(!fresh.settles([at(5), at(6)]), "only once");
        assert!(!fresh.settles([None, at(6)]) && !fresh.settles([None, at(6)]), "a file that is gone is nothing to read");
        assert!(!fresh.settles([at(5), at(6)]), "it is back, and still the same");
    }

    #[test]
    fn ages_go_from_a_hatchling_to_an_adult() {
        let data = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"));
        let ages: Vec<_> = crate::tuning::ClientDefinitions::read(data).unwrap().ages.iter().map(|age| age.age_mass).collect();
        assert_eq!((ages[0], ages[6]), (HATCHLING, ADULT));
        assert!(ages.is_sorted(), "{ages:?}");
    }
}
