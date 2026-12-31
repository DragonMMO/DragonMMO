//! The flock shares pauses between calls and bites. Only the nearest runners need individual steps.
//! Deer eat and run like sheep, but they have no voice until there are recordings of their own.

use std::collections::HashMap;

use dragon_core::{EntityId, lerp, smoothstep};
use glam::DVec3;
use protocol::Snapshot;
use protocol::sheep::{Doing, Kind, Sheep};
use rig::sheep::Motion;

use super::{Cue, Events, Sounds, Source};

impl Sounds {
    pub fn sheep(&mut self, shown: &Snapshot, eye: DVec3, motions: &HashMap<EntityId, Motion>) {
        self.flock.listen(&mut self.events, shown, eye, motions);
    }
}

#[derive(Default)]
pub(super) struct Flock {
    next_call: f64,
    next_alarm: f64,
    next_bite: f64,
    fleeing: bool,
    steps: HashMap<EntityId, ([bool; 4], f64)>,
}

fn pitch(kind: Kind) -> f32 {
    match kind {
        Kind::Ram => 0.78,
        Kind::Ewe => 1.0,
        Kind::Lamb => 1.18,
        Kind::Deer => 0.88,
    }
}

impl Flock {
    fn listen(&mut self, events: &mut Events, shown: &Snapshot, eye: DVec3, motions: &HashMap<EntityId, Motion>) {
        let time = shown.time;
        let distance = |s: &Sheep| s.position.distance_squared(eye);
        // One that a dragon carries off still calls for a moment.
        let lives = |s: &&Sheep| s.loose.is_none_or(|loose| loose.alive);
        let nearby = shown.sheep.iter().filter(lives).filter(|s| distance(s) < 150.0 * 150.0);
        let voices = nearby.clone().filter(|s| s.kind != Kind::Deer);
        let running = voices.clone().filter(|s| s.doing == Doing::Flee).min_by(|a, b| distance(a).total_cmp(&distance(b)));
        let alarm = running.is_some() && !self.fleeing && time >= self.next_alarm;
        self.fleeing = running.is_some();
        if alarm || time >= self.next_call {
            // Pick among the closer voices so that a distant flock can't mask a neighbour.
            let caller = running.or_else(|| voices.min_by_key(|s| ((distance(s) + 100.0) * f64::from(0.25 + events.random())) as u64));
            if let Some(s) = caller {
                let (cue, rate) = if s.kind == Kind::Lamb { (Cue::Lamb, 1.0) } else { (Cue::Bleat, pitch(s.kind)) };
                let source = Source::Sheep { at: s.position + DVec3::Y * 0.8, call: true };
                let (gain, pause) = if self.fleeing { (0.4, 2.6) } else { (0.23, 8.0) };
                events.play(source, cue, gain, rate * if self.fleeing { 1.08 } else { 1.0 });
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
                events.play(Source::Sheep { at: s.position, call: false }, Cue::Graze, 0.12, pitch(s.kind));
                self.next_bite = time + 1.3 + 2.6 * f64::from(events.random());
            }
        }

        let mut nearest: [Option<&Sheep>; 3] = [None; 3];
        for sheep in close.filter(|s| matches!(s.doing, Doing::Walk | Doing::Flee) && s.pace > 0.22) {
            let mut candidate = Some(sheep);
            for slot in &mut nearest {
                if candidate.is_some_and(|s| slot.is_none_or(|old| distance(s) < distance(old))) {
                    std::mem::swap(slot, &mut candidate);
                }
            }
        }
        self.steps.retain(|id, _| nearest.iter().flatten().any(|s| s.id == *id));
        for sheep in nearest.into_iter().flatten() {
            let Some(motion) = motions.get(&sheep.id) else { continue };
            let (before, next) = self.steps.entry(sheep.id).or_insert((motion.planted, time));
            let landed = motion.planted.into_iter().zip(*before).any(|(down, was)| down && !was);
            *before = motion.planted;
            if landed && time >= *next {
                // Two hooves hitting together in a gallop make one sound.
                let run = smoothstep(0.8, 9.5, sheep.pace);
                let gain = lerp(0.095, 0.32, run);
                let rate = pitch(sheep.kind);
                events.play(Source::Sheep { at: sheep.position, call: false }, Cue::Hoof, gain, rate);
                *next = time + 0.065;
            }
        }
    }
}
