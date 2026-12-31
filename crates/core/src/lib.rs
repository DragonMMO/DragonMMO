//! Units, ids and the clock. Metres, kilograms, seconds and watts everywhere. +Y is up, -Z is north.

use serde::{Deserialize, Serialize};

pub use glam;

/// Simulation steps in a second.
pub const TICK_RATE: u32 = 60;
/// Seconds in one simulation step.
pub const TICK: f64 = 1.0 / TICK_RATE as f64;

/// Something in the simulation. The same in every snapshot and save, and never used twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EntityId(pub u64);

/// Whoever sends commands. One player controls at most one dragon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlayerId(pub u32);

/// Turns uneven frame times into whole simulation steps.
#[derive(Clone, Debug, Default)]
pub struct FixedClock {
    left: f64,
}

impl FixedClock {
    /// More steps than this in one frame are dropped, or a slow PC would never catch up.
    pub const MOST: u32 = 8;

    /// How many steps are due after `seconds` more.
    pub fn advance(&mut self, seconds: f64) -> u32 {
        self.left += seconds.max(0.0);
        let due = (self.left / TICK) as u32;
        self.left -= f64::from(due) * TICK;
        due.min(Self::MOST)
    }

    /// How far the picture is between the last two steps, from 0 to 1.
    pub fn blend(&self) -> f64 {
        (self.left / TICK).clamp(0.0, 1.0)
    }
}

/// 0 up to `a`, 1 from `b` on, and smooth in between. `a` may be the larger one. If both are the same, it is a step.
pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    if a == b {
        return f32::from(x >= b);
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uneven_frames_give_the_same_number_of_steps() {
        let mut clock = FixedClock::default();
        let frames = [0.004, 0.021, 0.0166, 0.009, 0.0333];
        let (mut steps, mut time) = (0, 0.0);
        for i in 0..1000 {
            let frame = frames[i % frames.len()];
            time += frame;
            steps += clock.advance(frame);
        }
        assert!((f64::from(steps) - time / TICK).abs() <= 1.0);
        assert!((0.0..=1.0).contains(&clock.blend()));
    }

    #[test]
    fn a_smooth_step_without_a_width_is_a_step() {
        assert_eq!([-1.0, 0.0, 1.0].map(|x| smoothstep(0.0, 0.0, x)), [0.0, 1.0, 1.0]);
        assert_eq!([1.0, 1.5, 2.0].map(|x| smoothstep(2.0, 1.0, x)), [1.0, 0.5, 0.0]);
    }

    #[test]
    fn a_long_pause_is_dropped() {
        let mut clock = FixedClock::default();
        assert_eq!(clock.advance(10.0), FixedClock::MOST);
        assert_eq!(clock.advance(0.0), 0);
    }
}
