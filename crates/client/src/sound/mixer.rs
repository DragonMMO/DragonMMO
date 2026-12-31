//! Sample playback shared by the output device and headless tests. All memory is reserved at start.
//! Nothing here touches files, locks, game state or a clock other than the sample counter.

use std::sync::Arc;

use glam::Vec2;

use super::bank::{Bank, RATE};
use super::{Bed, Layer, Mix, Play, Source};

const VOICES: usize = 32;

#[derive(Clone, Copy, Default)]
struct Loop {
    at: f64,
    now: Layer,
    goal: Layer,
}

struct Voice {
    play: Play,
    at: f64,
    volume: Vec2,
    goal: Vec2,
    detached: bool,
}

/// Four damped, mutually coupled reflections. Only the sounds in the world feed this,
/// so a menu click doesn't reverberate around the nest.
struct Echo {
    lines: [Vec<f32>; 4],
    heads: [usize; 4],
    low: [f32; 4],
    damping: f32,
}

impl Echo {
    fn new(rate: u32) -> Self {
        let lines = [0.0311, 0.0437, 0.0593, 0.0719].map(|delay| vec![0.0; (rate as f32 * delay).round() as usize]);
        Self { lines, heads: [0; 4], low: [0.0; 4], damping: pole(3600.0, rate) }
    }

    fn reflect(&mut self, input: Vec2, room: f32) -> Vec2 {
        let [a, b, c, d] = self.low;
        let sum = (a + b + c + d) * 0.5;
        let feedback = 0.48 + 0.29 * room;
        let send = input * room;
        let from = [send.x, send.y, -send.y, send.x];
        for (i, level) in from.into_iter().enumerate() {
            let head = &mut self.heads[i];
            let line = &mut self.lines[i];
            let old = line[*head];
            line[*head] = level + (self.low[i] - sum) * feedback;
            *head += 1;
            if *head == line.len() {
                *head = 0;
            }
            self.low[i] += (old - self.low[i]) * self.damping;
            if self.low[i].abs() < 1e-15 {
                self.low[i] = 0.0;
            }
        }
        Vec2::new(a + c, b - d) * 0.22
    }
}

fn pole(hz: f32, rate: u32) -> f32 {
    1.0 - (-std::f32::consts::TAU * hz / rate as f32).exp()
}

pub(super) struct Mixer {
    bank: Arc<Bank>,
    mix: Mix,
    step: f64,
    loops: [Loop; Bed::ALL.len()],
    voices: Vec<Voice>,
    // Smoothing coefficients per sample. Fast for sources, slow for changes of scenery.
    source: f32,
    ambient: f32,
    movement: f32,
    echo: Echo,
    room: f32,
    under: f32,
    blocked: f32,
    muffled: Vec2,
    low: Vec2,
    water_filter: f32,
    volume: f32,
}

impl Mixer {
    pub fn new(bank: Arc<Bank>, rate: u32) -> Self {
        let smooth = |seconds: f32| 1.0 - (-1.0 / (rate as f32 * seconds)).exp();
        let loops = std::array::from_fn(|i| {
            let at = (i as f64 * 0.618).fract() * bank.beds[i].len() as f64;
            Loop { at, now: Layer::new(0.0, 1.0, 1.0), ..Default::default() }
        });
        Self {
            bank,
            mix: Mix::default(),
            step: f64::from(RATE) / f64::from(rate),
            loops,
            voices: Vec::with_capacity(VOICES),
            source: smooth(0.016),
            ambient: smooth(0.48),
            movement: smooth(0.115),
            echo: Echo::new(rate),
            room: 0.0,
            under: 0.0,
            blocked: 0.0,
            muffled: Vec2::ZERO,
            low: Vec2::ZERO,
            water_filter: pole(780.0, rate),
            volume: 0.0,
        }
    }

    pub fn set(&mut self, mix: Mix) {
        for &bed in Bed::ALL {
            let mut target = mix.beds[bed as usize];
            target.volume *= match bed {
                Bed::Glide | Bed::Dive | Bed::Edge => mix.levels.flight,
                Bed::Wake => mix.levels.movement,
                Bed::Jet | Bed::Embers => mix.levels.voice,
                _ => mix.levels.island,
            };
            let track = &mut self.loops[bed as usize];
            if target.rate == 0.0 {
                target.rate = track.now.rate;
            } else if track.now.volume == Vec2::ZERO {
                track.now.rate = target.rate;
            }
            track.goal = target;
        }
        for voice in &mut self.voices {
            if self.mix.cut != mix.cut && !matches!(voice.play.source, Source::Interface) {
                voice.detached = true;
            }
            voice.goal = if voice.detached { Vec2::ZERO } else { mix.volume(voice.play) };
        }
        self.mix = mix;
    }

    pub fn play(&mut self, play: Play) {
        let volume = self.mix.volume(play);
        if volume.max_element() < 0.0001 || self.mix.levels.master == 0.0 {
            return;
        }
        let voice = Voice { play, at: 0.0, volume, goal: volume, detached: false };
        if self.voices.len() < VOICES {
            self.voices.push(voice);
        } else {
            // A crowd at the edge of earshot mustn't drown out a nearby dragon.
            let quietest = self.voices.iter_mut().min_by(|a, b| a.volume.length_squared().total_cmp(&b.volume.length_squared()));
            if let Some(old) = quietest
                && old.volume.length_squared() < volume.length_squared()
            {
                *old = voice;
            }
        }
    }

    pub fn next(&mut self) -> Vec2 {
        let mut world = Vec2::ZERO;
        let mut interface = Vec2::ZERO;
        let mut foreground = Vec2::ZERO;
        let mut player = Vec2::ZERO;
        for &bed in Bed::ALL {
            let clip = &self.bank.beds[bed as usize];
            if clip.len() == 0 {
                continue;
            }
            let track = &mut self.loops[bed as usize];
            let ease = match bed {
                Bed::Glide | Bed::Dive | Bed::Edge | Bed::Wake | Bed::Submerged | Bed::Jet | Bed::Embers => self.movement,
                _ => self.ambient,
            };
            let level = &mut track.now;
            level.volume += (track.goal.volume - level.volume) * ease;
            level.rate += (track.goal.rate.max(0.2) - level.rate) * ease;
            if level.volume.max_element() > 0.00001 {
                let sample = clip.at(track.at) * level.volume;
                match bed {
                    Bed::Jet | Bed::Embers => foreground += sample,
                    _ => world += sample,
                }
            } else if track.goal.volume == Vec2::ZERO {
                level.volume = Vec2::ZERO;
            }
            track.at += self.step * f64::from(level.rate);
            if track.at >= clip.len() as f64 {
                track.at %= clip.len() as f64;
            }
        }

        self.voices.retain_mut(|voice| {
            let play = voice.play;
            let clip = &self.bank.cues[play.cue as usize][play.take];
            if voice.at >= clip.len() as f64 {
                return false;
            }
            voice.volume += (voice.goal - voice.volume) * self.source;
            let sample = clip.at(voice.at) * voice.volume;
            voice.at += self.step * f64::from(play.rate);
            match play.source {
                Source::Interface => interface += sample,
                Source::Dragon { id, .. } if self.mix.listener.player.is_some_and(|(own, _)| id == own) => player += sample,
                _ => foreground += sample,
            }
            !voice.detached || voice.volume.max_element() > 0.00001
        });

        // Let fades settle completely, avoiding subnormal samples after leaving water or shelter.
        let ease = |from: f32, to: f32| {
            let delta = to - from;
            if delta.abs() < 1e-6 { to } else { from + delta * self.movement }
        };
        self.room = ease(self.room, self.mix.room);
        self.under = ease(self.under, self.mix.under);
        self.blocked = ease(self.blocked, self.mix.blocked);
        // When the camera slips behind rock, only some low frequencies get through.
        self.muffled += (player - self.muffled) * self.water_filter;
        foreground += player.lerp(self.muffled * 0.21, self.blocked);
        if self.muffled.abs().max_element() < 1e-15 {
            self.muffled = Vec2::ZERO;
        }
        world += foreground + self.echo.reflect(foreground, self.room);
        self.low += (world - self.low) * self.water_filter;
        if self.low.abs().max_element() < 1e-15 {
            self.low = Vec2::ZERO;
        }
        world = world.lerp(self.low * 0.72, self.under);
        self.volume += (self.mix.levels.master - self.volume) * self.source;
        if self.volume < 1e-6 && self.mix.levels.master == 0.0 {
            self.volume = 0.0;
        }
        let out = (world + interface) * self.volume;
        // Preserve stereo balance when several close impacts coincide. Smooth knee, ceiling 0.98.
        let peak = out.abs().max_element();
        if peak > 0.78 { out * ((0.78 + 0.20 * ((peak - 0.78) / 0.20).tanh()) / peak) } else { out }
    }
}
