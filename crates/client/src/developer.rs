//! What only builds for development can do: orders that change the world at once, other ways to move, and looking under
//! the hood. Everything of this kind is in this file, and the feature `developer` brings it in. The ontology's build
//! refuses such an order anywhere else in the client, so a release can't have it by accident.

mod knobs;
pub mod tune;

use std::sync::Arc;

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
                let read = numbers.and_then(|note| self.renderer.reload().map(|()| note));
                self.game.sounds.ui(if read.is_ok() { Cue::On } else { Cue::Error });
                match read {
                    Ok(note) => self.say(note),
                    Err(error) => self.say(error),
                }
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
        self.marks.tune(client.flock_mark);
        self.pools.tune(client.flock_mark);
        self.duel.tune(client.hint_times);
        self.hotbar.tune(client);
    }

    /// Reads all numbers again, and says what happened.
    fn reload(&mut self) -> std::io::Result<&'static str> {
        let restart = self.game.reload()?;
        self.panel = self.panel.renewed(&self.game.numbers, &self.game.defs);
        self.keys = Arc::new(Keys::new(&self.game.defs));
        self.held.tune(self.keys.clone());
        self.refresh();
        Ok(if restart {
            "Reloaded. Trees, plants, and how many sheep and trout there are only count after a restart"
        } else {
            "Reloaded shaders, data and sound levels"
        })
    }
}

impl Game {
    /// Reads the numbers in the data files again. Says whether some of them only count after a restart.
    pub fn reload(&mut self) -> std::io::Result<bool> {
        let data = self.assets.join("data");
        let (client, defs) = (ClientDefinitions::read(&data)?, Definitions::read(&data)?);
        let old = &self.numbers;
        let restart = old.scenery != defs.scenery || old.plants != defs.plants || old.flocks != defs.flocks || old.shoals != defs.shoals;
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
    use flight::anatomy::{ADULT, HATCHLING};

    #[test]
    fn ages_go_from_a_hatchling_to_an_adult() {
        let data = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"));
        let ages: Vec<_> = crate::tuning::ClientDefinitions::read(data).unwrap().ages.iter().map(|age| age.age_mass).collect();
        assert_eq!((ages[0], ages[6]), (HATCHLING, ADULT));
        assert!(ages.is_sorted(), "{ages:?}");
    }
}
