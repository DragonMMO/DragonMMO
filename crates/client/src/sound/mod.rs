//! What the listener hears. Events come from every received tick, even between two pictures.
//! Only levels, positions and requests to play a recording go to the audio thread.

mod animals;
mod bank;
mod fire;
mod fish;
mod island;
mod mixer;
mod motion;
mod output;

use std::collections::HashMap;
use std::sync::Arc;

use defs::Roaring;
use dragon_core::{EntityId, PlayerId, lerp};
use glam::{DVec3, Vec2, Vec3};
use protocol::{Blast, Dragon, Snapshot};
use world::island::Island;
use world::trunks::Trunks;

use crate::tuning::{EffectLook, Shown, SoundMix};

use bank::Bed;
use bank::Sound;
pub use bank::{Cue, Voices};
use motion::Track;
pub use output::Audio;

impl Audio {
    pub fn listen(&mut self, game: &mut crate::game::Game, shown: &Snapshot, camera: render::Camera, free: bool, fires: &[render::Fire]) {
        let me = game.me(shown);
        let mut mix = game.sounds.mix(&game.scene.island, &game.weather, shown, me, camera, free);
        mix.fire(shown, fires, &game.defs.effect_looks);
        self.update(mix, &mut game.sounds);
    }
}

/// All that would go to the sound card for a picture, as text. The example `look` compares two versions of the game with it.
#[allow(unused)]
pub fn written(game: &mut crate::game::Game, shown: &Snapshot, camera: render::Camera, free: bool, fires: &[render::Fire]) -> String {
    let me = game.me(shown);
    let mut mix = game.sounds.mix(&game.scene.island, &game.weather, shown, me, camera, free);
    mix.fire(shown, fires, &game.defs.effect_looks);
    format!("{mix:?} {:?}", std::mem::take(&mut game.sounds.events.list))
}

/// Whether something that is on a dragon looks and sounds like this.
pub fn shows(looks: &[EffectLook], dragon: &Dragon, what: Shown) -> bool {
    dragon.effects.iter().any(|on| looks.iter().any(|look| look.looks_of == on.which && look.shown_as == Some(what)))
}

/// How loud something is in the mix, before the user's own volume.
fn gain(levels: &SoundMix, sound: Sound) -> f32 {
    let Sound::Cue(cue) = sound else { return levels.island };
    match cue {
        Cue::Roar | Cue::Young | Cue::Pant | Cue::Effort | Cue::Inhale | Cue::Breathe | Cue::Ignite => levels.voice,
        Cue::Chomp | Cue::Swallow => levels.voice,
        Cue::Gull | Cue::Kite | Cue::Owl | Cue::Graze | Cue::Hoof => levels.island,
        Cue::FishSwish | Cue::FishRise | Cue::FishLaunch | Cue::FishPlunge => levels.island,
        Cue::Pass => levels.flight,
        Cue::On | Cue::Off | Cue::Saved | Cue::Loaded | Cue::Error => levels.interface,
        _ => levels.movement,
    }
}

/// As loud as it was recorded. Only until the mix of the ontology arrives a moment later.
pub const PLAIN: SoundMix =
    SoundMix { master: 1.0, island: 1.0, flight: 1.0, movement: 1.0, voice: 1.0, interface: 1.0, mute_unfocused: true };

#[derive(Clone, Copy, Debug)]
enum Source {
    Dragon {
        id: EntityId,
        at: DVec3,
        offset: Vec3,
        size: f32,
    },
    Place(DVec3),
    /// Where a ball of fire bursts, and how large that one was. The whole valley hears it.
    Burst(DVec3, f32),
    Animal {
        at: DVec3,
        call: bool,
    },
    Fish(DVec3),
    Interface,
}

#[derive(Clone, Copy, Debug)]
struct Play {
    sound: Sound,
    take: usize,
    source: Source,
    gain: f32,
    rate: f32,
}

struct Events {
    list: Vec<Play>,
    /// The last two takes of each cue and of each call.
    recent: [[usize; 2]; Cue::ALL.len()],
    calls: Vec<[usize; 2]>,
    voices: Arc<Voices>,
    seed: u32,
}

impl Events {
    fn new(voices: Arc<Voices>) -> Self {
        let (recent, calls) = ([[usize::MAX; 2]; Cue::ALL.len()], vec![[usize::MAX; 2]; voices.calls.len()]);
        Self { list: Vec::with_capacity(32), recent, calls, voices, seed: 729_181 }
    }

    /// Separate from the simulation. Sound choices cannot change the game.
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / 16777216.0
    }

    fn play(&mut self, source: Source, sound: impl Into<Sound>, gain: f32, rate: f32) -> Play {
        let sound = sound.into();
        let choice = self.random();
        let (n, recent) = match sound {
            Sound::Cue(cue) => (cue.files().1, &mut self.recent[cue as usize]),
            Sound::Call(call) => (self.voices.calls[call].1.max(1), &mut self.calls[call]),
        };
        let [last, older] = *recent;
        let take = if n == 1 || (last == usize::MAX && matches!(sound, Sound::Cue(Cue::Roar | Cue::Young))) {
            0
        } else {
            // Keep the last two footfalls or wing sounds out of the next draw.
            let mut available = (0..n).filter(|&i| i != last && (n < 4 || i != older));
            let count = available.clone().count();
            available.nth((choice * count as f32) as usize).unwrap()
        };
        *recent = [take, last];
        let rate = rate * lerp(0.959, 1.041, self.random());
        let play = Play { sound, take, source, rate, gain: gain * lerp(0.92, 1.0, self.random()) };
        if self.list.len() < 64 {
            self.list.push(play);
        }
        play
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Layer {
    volume: Vec2,
    rate: f32,
}

impl Layer {
    fn new(gain: f32, pan: f32, rate: f32) -> Self {
        let pan = pan.clamp(-1.0, 1.0);
        Self { volume: Vec2::new((1.0 - pan).sqrt(), (1.0 + pan).sqrt()) * gain, rate }
    }
}

/// The camera hears the dragon from its actual direction and distance, including in free camera.
#[derive(Clone, Copy, Debug, Default)]
struct Listener {
    eye: DVec3,
    right: Vec3,
    player: Option<(EntityId, DVec3)>,
}

impl Listener {
    fn hear(&self, source: Source) -> (f32, f32) {
        let (at, near, far) = match source {
            Source::Interface => return (1.0, 0.0),
            Source::Place(at) => (at, 30.0, 210.0),
            Source::Burst(at, size) => (at, 42.0 * size, 520.0 * size),
            Source::Animal { at, call: true } => (at, 17.0, 150.0),
            Source::Animal { at, call: false } => (at, 4.0, 38.0),
            Source::Fish(at) => (at, 4.0, fish::FAR),
            Source::Dragon { id, at, offset, size } => {
                let body = self.player.filter(|(own, _)| *own == id).map_or(at, |(_, p)| p);
                (body + offset.as_dvec3(), size * 14.0, 185.0 * size)
            }
        };
        self.direction(at, near, far)
    }

    fn direction(&self, at: DVec3, near: f32, far: f32) -> (f32, f32) {
        let delta = (at - self.eye).as_vec3();
        let distance = delta.length();
        let gain = (near / distance.max(near)).powf(1.25) * dragon_core::smoothstep(far, far * 0.6, distance);
        let pan = delta.dot(self.right) / distance.max(near * 0.21);
        (gain, pan * 0.88)
    }
}

#[derive(Clone, Copy, Debug)]
struct Mix {
    beds: [Layer; Bed::ALL.len()],
    listener: Listener,
    room: f32,
    under: f32,
    blocked: f32,
    levels: SoundMix,
    cut: u32,
}

impl Default for Mix {
    fn default() -> Self {
        let beds = [Layer::default(); Bed::ALL.len()];
        Self { beds, listener: Listener::default(), room: 0.0, under: 0.0, blocked: 0.0, levels: PLAIN, cut: 0 }
    }
}

impl Mix {
    fn volume(&self, play: Play) -> Vec2 {
        let (heard, pan) = self.listener.hear(play.source);
        Layer::new(play.gain * gain(&self.levels, play.sound) * heard, pan, play.rate).volume
    }
}

/// Kept by the game even on a PC without a sound card. The same cues drive the jaw and can
/// be played through the mixer in headless tests.
pub struct Sounds {
    /// How hard a dragon has to breathe for fire to come out.
    opens_at: f32,
    /// Seconds until a dragon that roared can roar again.
    again: f64,
    trunks: Arc<Trunks>,
    tracks: HashMap<EntityId, Track>,
    events: Events,
    herd: animals::Herd,
    shoal: fish::Shoal,
    bird: f64,
    cut: u32,
    /// Where one listened from last, and bursts that nobody heard yet, with the time when that changes.
    ear: Option<DVec3>,
    bursts: Vec<(f64, Blast)>,
}

impl Sounds {
    pub fn new(trunks: Arc<Trunks>, voices: Arc<Voices>, opens_at: f32, roaring: &Roaring) -> Self {
        let (herd, shoal) = (animals::Herd::default(), fish::Shoal::default());
        let (tracks, events) = (HashMap::new(), Events::new(voices));
        let again = roaring.roar_again_seconds.into();
        Self { trunks, opens_at, again, tracks, events, herd, shoal, bird: 7.5, cut: 0, ear: None, bursts: Vec::new() }
    }

    pub fn voices(&self) -> &Arc<Voices> {
        &self.events.voices
    }

    /// Goes on with other numbers.
    #[cfg_attr(not(feature = "developer"), allow(dead_code))]
    pub fn tune(&mut self, opens_at: f32, roaring: &Roaring) {
        (self.opens_at, self.again) = (opens_at, roaring.roar_again_seconds.into());
    }

    pub fn ui(&mut self, cue: Cue) {
        let gain = match cue {
            Cue::Saved | Cue::Loaded | Cue::Error => 0.18,
            _ => 0.10,
        };
        self.events.play(Source::Interface, cue, gain, 1.0);
    }

    pub fn toggle(&mut self, on: bool) {
        self.ui(if on { Cue::On } else { Cue::Off });
    }

    /// A jump in time or space must not sound like a collision.
    pub fn cut(&mut self, time: f64) {
        self.cut = self.cut.wrapping_add(1);
        self.bird = time + 4.0 + 7.0 * f64::from(self.events.random());
        self.events.list.retain(|p| matches!(p.source, Source::Interface));
        self.tracks.clear();
        self.bursts.clear();
        self.herd = animals::Herd::default();
        self.shoal = fish::Shoal::default();
    }

    pub fn tick(&mut self, island: &Island, looks: &[EffectLook], before: &Snapshot, now: &Snapshot, me: PlayerId) {
        if before.tick.checked_add(1) != Some(now.tick) {
            self.cut(now.time);
            return;
        }
        if let (Some(old), Some(new)) = (before.of(me), now.of(me))
            && new.jumped_from(old)
        {
            self.cut(now.time);
        }
        self.tracks.retain(|id, _| now.dragons.iter().any(|d| d.id == *id));
        for dragon in &now.dragons {
            let Some(old) = before.dragons.iter().find(|d| d.id == dragon.id) else { continue };
            if dragon.jumped_from(old) {
                self.tracks.remove(&dragon.id);
                continue;
            }
            let track = self.tracks.entry(dragon.id).or_insert_with(|| Track::new(old));
            track.meal(&mut self.events, old, dragon, now);
            let flames = [old, dragon].map(|dragon| shows(looks, dragon, Shown::Flames));
            track.tick(&mut self.events, (self.opens_at, self.again), island, &self.trunks, old, dragon, flames, now.time);
        }
        self.balls(before, now, me);
    }

    pub fn call(&mut self, dragon: &Dragon, time: f64) {
        let track = self.tracks.entry(dragon.id).or_insert_with(|| Track::new(dragon));
        track.call(&mut self.events, dragon, time, self.again);
    }

    /// How ready a dragon is to call again, from 0 to 1.
    pub fn voice(&self, id: EntityId, time: f64) -> f32 {
        self.tracks.get(&id).map_or(1.0, |track| track.voice(time, self.again))
    }

    pub fn mouth(&self, id: EntityId, time: f64) -> f32 {
        self.tracks.get(&id).map_or(0.0, |track| track.mouth(time))
    }

    pub fn breathe(&mut self, dragon: &Dragon, time: f64, before: f32, (phase, effort): (f32, f32)) {
        if let Some(track) = self.tracks.get_mut(&dragon.id) {
            track.breathe(&mut self.events, dragon, time, before, phase, effort);
        }
    }
}

#[cfg(test)]
mod tests;
