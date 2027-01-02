//! The herd shares pauses between calls and bites. Only the nearest runners need individual steps.
//! What each creature sounds like is in its data, and some have no voice.

use std::collections::HashMap;

use dragon_core::{EntityId, lerp, smoothstep};
use glam::DVec3;
use protocol::Animal;
use protocol::Snapshot;
use protocol::animal::Doing;
use rig::hoofed::Motion;

use super::bank::{Sound, Voice};
use super::{Cue, Events, Sounds, Source};

impl Sounds {
    pub fn animals(&mut self, shown: &Snapshot, eye: DVec3, motions: &HashMap<EntityId, Motion>) {
        self.herd.listen(&mut self.events, shown, eye, motions);
    }
}

#[derive(Default)]
pub(super) struct Herd {
    next_call: f64,
    next_alarm: f64,
    next_bite: f64,
    fleeing: bool,
    steps: HashMap<EntityId, ([bool; 4], f64)>,
}

impl Herd {
    fn listen(&mut self, events: &mut Events, shown: &Snapshot, eye: DVec3, motions: &HashMap<EntityId, Motion>) {
        let time = shown.time;
        let distance = |s: &Animal| s.position.distance_squared(eye);
        // One that a dragon carries off still calls for a moment.
        let lives = |s: &&Animal| s.loose.is_none_or(|loose| loose.alive);
        let nearby = shown.animals.iter().filter(lives).filter(|s| distance(s) < 150.0 * 150.0);
        let voices = events.voices.clone();
        let voice = |s: &Animal| -> Voice { voices.of(s.creature, s.form) };
        let callers = nearby.clone().filter(|s| voice(s).call.is_some());
        let running = callers.clone().filter(|s| s.doing == Doing::Flee).min_by(|a, b| distance(a).total_cmp(&distance(b)));
        let alarm = running.is_some() && !self.fleeing && time >= self.next_alarm;
        self.fleeing = running.is_some();
        if alarm || time >= self.next_call {
            // Pick among the closer ones so that a distant herd can't mask a neighbour.
            let caller = running.or_else(|| callers.min_by_key(|s| ((distance(s) + 100.0) * f64::from(0.25 + events.random())) as u64));
            if let Some((s, Voice { call: Some(call), pitch, .. })) = caller.map(|s| (s, voice(s))) {
                let source = Source::Animal { at: s.position + DVec3::Y * 0.8, call: true };
                let (gain, pause) = if self.fleeing { (0.4, 2.6) } else { (0.23, 8.0) };
                events.play(source, Sound::Call(call), gain, pitch * if self.fleeing { 1.08 } else { 1.0 });
                self.next_alarm = time + 1.4;
                self.next_call = time + pause * (1.0 + f64::from(events.random()));
            } else {
                self.next_call = time + 0.5;
            }
        }

        let close = nearby.filter(|s| s.loose.is_none() && distance(s) < 38.0 * 38.0);
        if time >= self.next_bite {
            let grazing = close.clone().filter(|s| s.doing == Doing::Graze && distance(s) < 14.0 * 14.0);
            if let Some(s) = grazing.min_by(|a, b| distance(a).total_cmp(&distance(b))) {
                events.play(Source::Animal { at: s.position, call: false }, Cue::Graze, 0.12, voice(s).steps);
                self.next_bite = time + 1.3 + 2.6 * f64::from(events.random());
            }
        }

        let mut nearest: [Option<&Animal>; 3] = [None; 3];
        for animal in close.filter(|s| matches!(s.doing, Doing::Walk | Doing::Flee) && s.pace > 0.22) {
            let mut candidate = Some(animal);
            for slot in &mut nearest {
                if candidate.is_some_and(|s| slot.is_none_or(|old| distance(s) < distance(old))) {
                    std::mem::swap(slot, &mut candidate);
                }
            }
        }
        self.steps.retain(|id, _| nearest.iter().flatten().any(|s| s.id == *id));
        for animal in nearest.into_iter().flatten() {
            let Some(motion) = motions.get(&animal.id) else { continue };
            let (before, next) = self.steps.entry(animal.id).or_insert((motion.planted, time));
            let landed = motion.planted.into_iter().zip(*before).any(|(down, was)| down && !was);
            *before = motion.planted;
            if landed && time >= *next {
                // Two hooves hitting together in a gallop make one sound.
                let run = smoothstep(0.8, 9.5, animal.pace);
                let gain = lerp(0.095, 0.32, run);
                events.play(Source::Animal { at: animal.position, call: false }, Cue::Hoof, gain, voice(animal).steps);
                *next = time + 0.065;
            }
        }
    }
}
