//! What only builds for development can do: orders that change the world at once, other ways to move, and looking under
//! the hood. Everything of this kind is in this file, and the feature `developer` brings it in. The ontology's build
//! refuses such an order anywhere else in the client, so a release can't have it by accident.

mod knobs;
pub mod overlay;
mod save;
pub mod tune;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use defs::Definitions;
use flight::Style;
use protocol::{Command, Snapshot};
use winit::event::WindowEvent;
use winit::keyboard::PhysicalKey;

use crate::Playing;
use crate::duel::Duel;
use crate::game::{Game, ME};
use crate::keys::{Button, Keys};
use crate::sound::Cue;
use crate::tuning::{Action, ClientDefinitions};
use overlay::{Sees, Timings, Want};
use save::Saving;
use tune::Numbers;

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
            Action::Overlay => self.switch_tools(),
            Action::Tune | Action::Changes | Action::Numbers => {
                let hidden = !self.overlay.on;
                let open = self.overlay.toggle(action).unwrap_or_default();
                if hidden {
                    self.overlay.point(&self.window);
                }
                if self.overlay.is_done_for(action) {
                    self.switch_tools();
                } else {
                    self.game.sounds.toggle(open);
                }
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
            _ => {}
        }
    }

    /// Shows the tools, or hides all of them. They need the pointer, and the game gets it back after them.
    fn switch_tools(&mut self) {
        if self.overlay.on {
            if self.overlay.hide(&self.window) {
                self.look(true);
            }
        } else {
            let took = self.looking;
            if took {
                self.let_go();
                self.look(false);
            }
            self.overlay.show(took);
            self.overlay.point(&self.window);
        }
        self.game.sounds.toggle(self.overlay.on);
    }

    /// Whether an event is for the tools alone.
    pub fn tools_take(&mut self, event: &WindowEvent) -> bool {
        // Whoever types a number can still hide everything.
        if let WindowEvent::KeyboardInput { event, .. } = event
            && let PhysicalKey::Code(key) = event.physical_key
            && self.keys.of(Button::Key(key)).any(|action| action == Action::Overlay)
        {
            return false;
        }
        let takes = self.overlay.takes(&self.window, event, self.looking);
        if takes && matches!(event, WindowEvent::CursorMoved { .. }) {
            // Nothing below a panel is under the pointer.
            self.cursor = None;
        }
        takes
    }

    /// Does what somebody asked for with the tools since the last picture.
    pub fn follow_tools(&mut self, seconds: f64) {
        self.pace += (seconds - self.pace) * 0.05;
        for want in self.overlay.wants() {
            match want {
                Want::Act(action) => {
                    self.act(action);
                    self.develop(action);
                }
                Want::Set(new) => {
                    let (mut numbers, mut client) = (self.game.numbers.clone(), self.game.defs.clone());
                    new.iter().for_each(|(knob, value)| (knob.set)(&mut numbers, &mut client, *value));
                    self.game.defs = client;
                    self.game.tune(numbers);
                    self.refresh();
                }
                Want::Export => {
                    let path = self.game.assets.with_file_name("tuned.json");
                    let done = std::fs::write(&path, self.overlay.tune.listed(&self.game.numbers, &self.game.defs));
                    self.game.sounds.ui(if done.is_ok() { Cue::Saved } else { Cue::Error });
                    self.overlay.tune.said = Some(match done {
                        Ok(()) => {
                            (true, format!("They are in {}. In ontology/: uv run dragon-ontology apply ../tuned.json", path.display()))
                        }
                        Err(error) => (false, format!("Not written: {error}")),
                    });
                }
                Want::Save => {
                    let tune = &mut self.overlay.tune;
                    // Which numbers count is still to be said.
                    if tune.may_save() {
                        let changes = tune.listed(&self.game.numbers, &self.game.defs);
                        (tune.said, tune.saved) = (None, Some((self.game.numbers.clone(), self.game.defs.clone())));
                        tune.saving = Some(Saving::begin(changes, self.game.assets.with_file_name("ontology")));
                    }
                }
                Want::Take => {
                    if let Some((data, both)) = self.overlay.tune.chosen(&self.game.numbers, &self.game.defs) {
                        let restart = self.take(data, both);
                        self.tell(Ok(restart), "Took the new numbers");
                    }
                }
                Want::Leave => self.overlay.tune.leave(&self.game.numbers, &self.game.defs),
            }
        }
        if let Some(saved) = self.overlay.tune.saving.as_ref().and_then(Saving::done) {
            self.overlay.tune.saving = None;
            if saved.is_err() {
                self.overlay.tune.saved = None;
            }
            self.game.sounds.ui(if saved.is_ok() { Cue::Saved } else { Cue::Error });
            self.overlay.tune.said = Some(match saved {
                Ok(()) => (true, "Saved to the ontology.".into()),
                Err(error) => (false, error),
            });
        }
        self.take_new_numbers();
    }

    /// Lays the tools out above the picture that comes next.
    pub fn show_tools(&mut self, shown: &Snapshot) {
        if !self.overlay.draws() {
            return;
        }
        let me = self.game.me(shown);
        let sees = Sees {
            keys: &self.keys,
            numbers: &self.game.numbers,
            client: &self.game.defs,
            hour: shown.hour,
            pace: self.pace,
            quality: self.quality,
            free_camera: self.eye.free.is_some(),
            carry: self.game.link.carry.name(),
            moves: match me.map(|dragon| dragon.style) {
                Some(Style::Reflexes) => "trained reflexes",
                _ => "key poses",
            },
            note: self.note.as_ref().filter(|note| note.1 > Instant::now()).map(|note| note.0.as_str()),
            timings: if self.overlay.times() { self.timings(shown) } else { Timings::default() },
        };
        if let Some(drawn) = self.overlay.draw(&self.window, &sees, self.looking) {
            self.renderer.overlay(drawn);
        }
    }

    fn timings(&self, shown: &Snapshot) -> Timings {
        let times = self.renderer.times();
        let whole = times.iter().map(|time| time.1).sum::<f32>();
        let mut steps = vec![("a whole frame".into(), (self.pace * 1000.0) as f32), ("the card for it".into(), whole)];
        steps.extend(times.iter().map(|(name, time)| (format!("    {name}"), *time)));
        steps.push(("a simulation tick".into(), self.game.tick_time as f32));
        let mut lines = vec![self.audio.status()];
        if let Some(dragon) = self.game.me(shown) {
            let p = dragon.pose.position;
            lines.push(format!("{:.0} kg, {:.0} m high at {:.0}, {:.0}", dragon.mass, p.y, p.x, p.z));
            lines.push(format!("{:.0} m/s, {:+.1} up", dragon.velocity.length(), dragon.velocity.y));
            let [stamina, fire, fed, water] = [dragon.reserve, dragon.fuel, dragon.fed, dragon.water].map(|share| share * 100.0);
            lines.push(format!("stamina {stamina:.0}%, fire {fire:.0}%"));
            lines.push(format!("food {fed:.0}%, water {water:.0}%"));
            if let Some(foe) = Duel::foe(Some(dragon), shown) {
                let far = foe.pose.position.distance(p);
                let [own, other] = [dragon, foe].map(|dragon| dragon.fight.life * 100.0);
                lines.push(format!("life {own:.0}%, opponent {other:.0}%, {far:.0} m away"));
            }
        }
        Timings { steps, lines }
    }

    /// Everything that keeps a copy of numbers gets the new ones.
    fn refresh(&mut self) {
        let (client, numbers) = (&self.game.defs, &self.game.numbers);
        self.audio.mix(client.sound_mix);
        self.eye.feel = client.camera_feel;
        self.eye.aiming = numbers.aiming;
        self.hints.tune(client, numbers);
        self.marks.tune(client.flock_mark);
        self.pools.tune(client.flock_mark);
        self.duel.tune(client.hint_times);
        self.hotbar.tune(client);
    }

    /// Takes the numbers that a build of the ontology wrote a moment ago, such as `dragon-ontology watch` does it. If some were
    /// changed here too, somebody has to choose.
    fn take_new_numbers(&mut self) {
        // They wait for whoever is typing or dragging a number.
        if self.overlay.tune.busy() || !self.fresh.look() {
            return;
        }
        let read = match self.game.read() {
            Ok((client, defs)) => match self.overlay.tune.comes((defs, client), &self.game.numbers, &self.game.defs) {
                Some((data, both)) => Ok(self.take(data, both)),
                None => {
                    self.game.sounds.ui(Cue::Error);
                    self.say("Some numbers changed in the data, and you changed them here too. The tools (F8) ask which ones count");
                    return;
                }
            },
            Err(error) => {
                self.overlay.tune.saved = None;
                Err(format!("The new numbers don't fit, so the old ones stay: {error}"))
            }
        };
        self.tell(read, "Took the new numbers");
    }

    /// Says what came of reading everything again: whether some of it needs a restart, or what is wrong.
    fn tell(&mut self, read: Result<bool, String>, done: &str) {
        self.game.sounds.ui(if read.is_ok() { Cue::On } else { Cue::Error });
        self.say(match read {
            Ok(false) => done.into(),
            Ok(true) => format!("{done}. Trees, plants, and how many sheep and trout there are only count after a restart"),
            Err(error) => error,
        });
    }

    /// Reads all numbers again, and forgets what was changed here. Says whether some of them only count after a restart.
    fn reload(&mut self) -> std::io::Result<bool> {
        self.fresh = Fresh::new(&self.game.assets);
        let (client, defs) = self.game.read()?;
        Ok(self.take((defs.clone(), client.clone()), (defs, client)))
    }

    /// Goes on with other numbers. `data` is what the files say, and `new` is what counts, with changes that stay.
    fn take(&mut self, data: Numbers, new: Numbers) -> bool {
        let restart = self.game.take(new.0, new.1);
        self.overlay.tune.renew(data);
        self.keys = Arc::new(Keys::new(&self.game.defs));
        self.held.tune(self.keys.clone());
        self.refresh();
        restart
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
        let (client, defs) = (ClientDefinitions::read(&data)?, Definitions::read(&data)?);
        if !knobs::fits(&defs, &client) {
            return Err(std::io::Error::other("they have other entries than this build knows, so build the game again"));
        }
        Ok((client, defs))
    }

    /// Goes on with other numbers. Says whether some of them only count after a restart.
    fn take(&mut self, defs: Definitions, client: ClientDefinitions) -> bool {
        let old = &self.numbers;
        let restart = old.scenery != defs.scenery || old.plants != defs.plants || old.flocks != defs.flocks || old.shoals != defs.shoals;
        self.defs = client;
        self.tune(defs);
        restart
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
