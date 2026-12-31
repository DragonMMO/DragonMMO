//! Surface sounds start with the same contact as the rings. Underwater the nearest tail strokes carry too.

use std::collections::HashMap;

use dragon_core::{EntityId, lerp, smoothstep};
use glam::DVec3;
use protocol::trout::{Doing, Trout};
use rig::trout::Motion;

use super::{Cue, Sounds, Source};

/// Metres from which nobody hears them.
pub(super) const FAR: f32 = 48.0;

#[derive(Default)]
pub(super) struct Shoal {
    touching: Vec<EntityId>,
    next_swish: f64,
}

impl Sounds {
    pub fn trout(&mut self, near: &[&Trout], eye: DVec3, under: bool, time: f64, motions: &HashMap<EntityId, Motion>) {
        let breaks = near.iter().filter(|trout| trout.position.distance(eye) < f64::from(FAR) && trout.breaks().is_some());
        let before = std::mem::replace(&mut self.shoal.touching, breaks.clone().map(|trout| trout.id).collect());
        for trout in breaks.filter(|trout| !before.contains(&trout.id)) {
            let (cue, gain) = match trout.doing {
                Doing::Leap if trout.pitch < 0.0 => (Cue::TroutPlunge, 0.38),
                Doing::Leap => (Cue::TroutLaunch, 0.23),
                _ => (Cue::TroutRise, 0.10),
            };
            // A small one sounds higher.
            let small = 0.5 / trout.length;
            self.events.play(Source::Trout(trout.position), cue, gain / small, small.powf(0.4));
        }
        if !under || time < self.shoal.next_swish {
            return;
        }
        // Share a short pause so that even a startled shoal leaves room for the splash.
        let beats = near
            .iter()
            .filter(|f| f.deep > 0.5 * f.length && f.pace > 0.5 * f.length && motions.get(&f.id).is_some_and(|motion| motion.beat));
        let distance = |f: &Trout| f.position.distance(eye) as f32;
        if let Some(f) = beats.min_by(|a, b| distance(a).total_cmp(&distance(b)))
            && distance(f) < 4.0
        {
            let push = smoothstep(0.5, 4.0, f.pace / f.length);
            let gain = lerp(0.065, 0.18, push) * smoothstep(4.0, 1.0, distance(f));
            let rate = (0.5 / f.length).powf(0.4) * lerp(0.95, 1.29, push);
            self.events.play(Source::Trout(f.position), Cue::TroutSwish, gain, rate);
            self.shoal.next_swish = time + 0.26;
        }
    }
}
