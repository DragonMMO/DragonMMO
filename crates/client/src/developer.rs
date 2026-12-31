//! What only builds for development can do: orders that change the world at once, other ways to move, and looking under
//! the hood. Everything of this kind is in this file, and the feature `developer` brings it in. The ontology's build
//! refuses such an order anywhere else in the client, so a release can't have it by accident.

use flight::Style;
use flight::anatomy::{ADULT, SCALE};
use glam::DVec3;
use protocol::Command;

use crate::Playing;
use crate::sound::Cue;
use crate::tuning::Action;

impl Playing {
    /// Does what a key for developers means, if it is one.
    pub fn develop(&mut self, action: Action, place: Option<&str>) {
        match action {
            Action::Go => {
                if let Some(place) = place {
                    self.go(place);
                    self.game.sounds.ui(Cue::On);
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
                let mut ages = self.game.defs.ages.iter().map(|age| age.share_of_adult * ADULT);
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
            _ => {}
        }
    }

    /// Reads all numbers again, and says what happened.
    fn reload(&mut self) -> std::io::Result<&'static str> {
        let restart = self.game.reload()?;
        self.audio.mix(self.game.defs.sound_mix);
        self.eye.feel = self.game.defs.camera_feel;
        Ok(if restart {
            "Reloaded. Trees, plants and the number of sheep only count after a restart"
        } else {
            "Reloaded shaders, data and sound levels"
        })
    }

    /// Goes to a place of the island at once.
    fn go(&mut self, name: &str) {
        let island = self.game.scene.island.clone();
        let Some(place) = island.place(name) else { return };
        self.renderer.cut();
        if name == "lookout" {
            // One exact view at one hour. The dragon waits behind the camera.
            let view = &island.info.lookout;
            (self.eye.yaw, self.eye.pitch, self.eye.free) = (view.yaw, view.pitch, Some(view.eye));
            self.eye.pace = 4.0;
            self.game.send(Command::SetHour(view.hour));
            let back = -self.eye.ahead().with_y(0.0).normalize().as_dvec3();
            self.game.send(Command::Move(view.eye + back * f64::from(4.0 * SCALE)));
            return;
        }
        self.eye.free = None;
        // The nest and the air in front of the cliffs look at each other.
        let other = match name {
            "nest" => island.place("cliffs"),
            "cliffs" => island.place("nest"),
            _ => None,
        };
        if let Some(way) = other.map(|other| other - place) {
            (self.eye.yaw, self.eye.pitch) = (way.x.atan2(-way.z) as f32, -0.12);
        }
        let floor = island.floor(place + DVec3::Y) + 1.0;
        self.game.send(Command::Move(place.with_y(place.y.max(floor))));
    }
}
