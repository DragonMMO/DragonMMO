//! What one can do with an animal that the dragon carries, below it in the picture, and what the dragon needs, in the
//! lower corner. All of it fades in, stays for a moment and fades out again. How to get an animal is in the world,
//! see [`crate::marks`].

use defs::Definitions;
use dragon_core::smoothstep;
use protocol::{Dragon, Snapshot};
use render::Line;

use crate::tuning::{ClientDefinitions, HintTimes};

/// `#F7F4EB` and `#FFB52E`, as light and not as numbers in a file, because the screen turns them into those.
pub const WHITE: [f32; 3] = [0.930, 0.905, 0.831]; // fixed: a colour of the interface
pub const AMBER: [f32; 3] = [1.0, 0.462, 0.027]; // fixed: a colour of the interface

/// One hint, and how visible it is.
#[derive(Default)]
struct Hint {
    /// Seconds since there was a reason for it, and since there was none.
    on: f32,
    off: f32,
    share: f32,
}

impl Hint {
    fn follow(&mut self, times: &HintTimes, wanted: bool, seconds: f32) {
        if wanted {
            if self.off > times.hint_again {
                self.on = 0.0;
            }
            (self.on, self.off) = (self.on + seconds, 0.0);
        } else {
            self.off += seconds;
        }
        let shows = wanted && self.on < times.hint_stays;
        let step = seconds / if shows { times.hint_comes } else { -times.hint_goes };
        self.share = (self.share + step).clamp(0.0, 1.0);
    }

    fn color(&self, color: [f32; 3]) -> [f32; 4] {
        let [r, g, b] = color;
        [r, g, b, 0.95 * smoothstep(0.0, 1.0, self.share)] // fixed: words let a little of the world through
    }
}

pub struct Hints {
    times: HintTimes,
    /// When hunger begins to count, and how long after a catch the dragon eats by itself.
    hungry_below: f32,
    eats_after: f32,
    carry: Hint,
    hungry: Hint,
    /// Whether it already eats what it holds, whether the key was up since the catch, and for how long it is down.
    eats: bool,
    released: bool,
    kept: f32,
    /// How full it was when it last said that it is hungry.
    told: f32,
}

impl Hints {
    pub fn new(client: &ClientDefinitions, defs: &Definitions) -> Self {
        Self::fresh(client.hint_times, defs.diet.hungry_below, defs.hunting.eats_after_seconds)
    }

    /// Goes on with other numbers.
    #[cfg_attr(not(feature = "developer"), allow(dead_code))]
    pub fn tune(&mut self, client: &ClientDefinitions, defs: &Definitions) {
        (self.times, self.hungry_below, self.eats_after) = (client.hint_times, defs.diet.hungry_below, defs.hunting.eats_after_seconds);
    }

    fn fresh(times: HintTimes, hungry_below: f32, eats_after: f32) -> Self {
        // The first time counts as long ago.
        let new = || Hint { off: f32::MAX, ..Hint::default() };
        Self { times, hungry_below, eats_after, carry: new(), hungry: new(), eats: false, released: false, kept: 0.0, told: 1.0 }
    }
}

impl Hints {
    /// Lets time pass. `key` says whether the key for hunting is down.
    pub fn follow(&mut self, me: Option<&Dragon>, shown: &Snapshot, key: bool, seconds: f32) {
        let Some(me) = me else {
            *self = Self::fresh(self.times, self.hungry_below, self.eats_after);
            return;
        };
        let holds = shown.animals.iter().any(|animal| animal.loose.is_some_and(|loose| loose.held.is_some_and(|(by, _)| by == me.id)));
        let carries = self.carries(holds, key, seconds);
        self.carry.follow(&self.times, carries, seconds);
        // When it begins to count, when it is bad, and when nothing is left.
        // fixed: nothing left, but for what is lost by rounding
        let step = [self.hungry_below, self.times.very_hungry_below, 0.001].into_iter().filter(|&step| me.fed < step).fold(1.0, f32::min);
        if step < self.told {
            self.hungry = Hint { off: f32::MAX, ..Hint::default() };
        }
        self.told = step;
        self.hungry.follow(&self.times, step < 1.0, seconds);
    }

    /// Whether it carries something along instead of eating it. Whoever keeps the key down after the catch eats
    /// at once, and so does the next press.
    fn carries(&mut self, holds: bool, key: bool, seconds: f32) -> bool {
        if holds {
            self.kept = if key { self.kept + seconds } else { 0.0 };
            self.released |= !key;
            self.eats |= key && (self.released || self.kept > self.eats_after);
        } else {
            (self.eats, self.released, self.kept) = (false, false, 0.0);
        }
        holds && !self.eats && self.released
    }

    /// For a picture of so many pixels.
    // fixed: where they are in the picture, and how large
    pub fn lines(&self, [width, height]: [f32; 2], hotbar_top: f32) -> Vec<Line> {
        let scale = height / 1080.0;
        let least = 13.0;
        let mut lines = Vec::new();
        let mut add = |hint: &Hint, x: f32, key: &str, word: &str| {
            if hint.share <= 0.0 {
                return;
            }
            let [small, large] = [20.0, 24.0].map(|size: f32| (size * scale).max(least).round());
            let y = (height * 0.76).min(hotbar_top - 1.25 * small - 1.65 * large);
            let line = |y: f32, size: f32, color: [f32; 3], text: &str| Line {
                at: [width * 0.5 + x * scale.max(0.6), y],
                size,
                color: hint.color(color),
                middle: true,
                moves: false,
                text: text.into(),
            };
            lines.push(line(y, small, AMBER, key));
            lines.push(line(y + 1.25 * small, large, WHITE, word));
        };
        add(&self.carry, -70.0, "HOLD E", "EAT");
        add(&self.carry, 70.0, "TAP E", "DROP");
        if self.hungry.share > 0.0 {
            let size = (24.0 * scale).max(least).round();
            let bottom = if width < 620.0 { hotbar_top - 3.5 * size } else { height - 40.0 * scale };
            let at = [40.0 * scale, bottom - 1.3 * size];
            lines.push(Line { at, size, color: self.hungry.color(AMBER), middle: false, moves: false, text: "HUNGRY".into() });
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hints() -> Hints {
        let data = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"));
        Hints::new(&ClientDefinitions::read(data).unwrap(), &Definitions::read(data).unwrap())
    }

    #[test]
    fn carry_prompts_leave_room_for_the_meters() {
        let mut hints = hints();
        hints.carry.share = 1.0;
        for (screen, top) in [([320.0, 240.0], 155.0), ([1600.0, 900.0], 719.0)] {
            let lines = hints.lines(screen, top);
            assert_eq!(lines.len(), 4);
            assert!(lines.iter().all(|line| line.at[1] + line.size * 1.3 < top));
        }
    }

    #[test]
    fn a_hint_comes_goes_and_does_not_nag() {
        let times = hints().times;
        let mut hint = Hint { off: f32::MAX, ..Hint::default() };
        let mut pass = |wanted: bool, seconds: f32| {
            for _ in 0..(seconds * 60.0) as usize {
                hint.follow(&times, wanted, 1.0 / 60.0);
            }
            hint.share
        };
        assert_eq!(pass(true, 1.0), 1.0);
        assert_eq!(pass(true, 7.0), 0.0, "it stays for a moment only");
        pass(false, 2.0);
        assert_eq!(pass(true, 1.0), 0.0, "it was there a moment ago");
        pass(false, 7.0);
        assert_eq!(pass(true, 1.0), 1.0);
    }

    #[test]
    fn it_says_how_to_eat_when_the_key_is_up_after_a_catch() {
        let mut hints = hints();
        let mut pass =
            |holds: bool, key: bool, seconds: f32| (0..(seconds * 60.0) as usize).fold(false, |_, _| hints.carries(holds, key, 1.0 / 60.0));
        assert!(!pass(false, true, 2.0));
        assert!(!pass(true, true, 0.2), "it may still go on to eat");
        assert!(pass(true, false, 1.0));
        assert!(!pass(true, true, 0.1), "it eats");
        assert!(!pass(true, false, 1.0));
        // The key stays down the whole time.
        assert!(!pass(false, true, 1.0));
        assert!(!pass(true, true, 1.0));
        assert!(!pass(true, false, 1.0));
    }
}
