//! The player's scales and the opponent's line share the same fade and recent damage.

use dragon_core::smoothstep;
use render::Tile;

use crate::hints::{AMBER, WHITE};

/// Below this the scales brighten and the opponent's line turns amber.
const LOW: f32 = 0.3; // fixed: about two more bites
const SCALES: usize = 10;

#[derive(Debug, Default)]
pub struct Health {
    /// How visible it is.
    share: f32,
    life: f32,
    /// Where the line ended before the last hit.
    before: f32,
    /// Seconds since that.
    since: f32,
}

impl Health {
    /// Lets time pass. `life` goes from 0 to 1, and without one the line fades out.
    // fixed: how softly the line comes, goes and shrinks
    pub fn follow(&mut self, life: Option<f32>, seconds: f32) {
        let hidden = self.share == 0.0;
        self.share = (self.share + if life.is_some() { seconds / 0.2 } else { -seconds / 0.6 }).clamp(0.0, 1.0);
        let Some(life) = life else { return };
        // Whoever comes into view has lost nothing yet.
        if hidden {
            self.before = life;
        }
        self.since = if life < self.life - 0.01 { 0.0 } else { self.since + seconds };
        self.life = life;
        if self.since > 0.45 {
            self.before -= 0.7 * seconds;
        }
        self.before = self.before.max(life);
    }

    pub fn opacity(&self) -> f32 {
        smoothstep(0.0, 1.0, self.share)
    }

    pub fn low(&self) -> bool {
        self.life < LOW
    }

    /// Fraction of each scale filled now and before the hit, from left to right.
    pub fn scales(&self) -> [[f32; 2]; SCALES] {
        std::array::from_fn(|i| [self.life, self.before].map(|life| (life * SCALES as f32 - i as f32).clamp(0.0, 1.0)))
    }

    /// Where the opponent's line begins and ends, and its colours.
    // fixed: how clear its colours are
    fn parts(&self) -> Vec<([f32; 2], [f32; 4])> {
        let share = self.opacity();
        let color = |[r, g, b]: [f32; 3], clear: f32| [r, g, b, clear * share];
        let fill = if self.low() { AMBER } else { WHITE };
        let parts = [([0.0, self.life], color(fill, 0.92)), ([self.life, self.before], color(AMBER, 0.75))];
        parts.into_iter().filter(|([from, to], color)| to - from > 0.002 && color[3] > 0.0).collect()
    }

    /// Pixels: where the middle of its upper edge is, and its width and height.
    // fixed: how wide its edge is
    pub fn draw(&self, [x, y]: [f32; 2], [width, height]: [f32; 2]) -> Vec<Tile> {
        let share = self.opacity();
        if share <= 0.0 {
            return Vec::new();
        }
        let [left, y] = [x - 0.5 * width, y].map(f32::round);
        let edge = (0.25 * height).max(1.0).round();
        let back = Tile::plate([left - edge, y - edge, width + 2.0 * edge, height + 2.0 * edge], edge, [0.0, 0.0, 0.0, 0.62 * share]);
        let part = |([from, to], color): ([f32; 2], [f32; 4])| {
            let [from, to] = [from, to].map(|at| (at * width).round());
            Tile::plate([left + from, y, to - from, height], 0.0, color)
        };
        std::iter::once(back).chain(self.parts().into_iter().map(part)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bite_can_take_one_and_a_half_scales() {
        let mut health = Health::default();
        health.follow(Some(0.8), 0.2);
        health.follow(Some(0.65), 0.1);
        let scales = health.scales();
        assert_eq!(scales[..6], [[1.0, 1.0]; 6]);
        assert_eq!(scales[6..], [[0.5, 1.0], [0.0, 1.0], [0.0, 0.0], [0.0, 0.0]]);
        for _ in 0..12 {
            health.follow(Some(0.65), 0.1);
        }
        assert_eq!(health.scales()[6], [0.5, 0.5]);
        health.follow(Some(1.0), 0.1);
        assert_eq!(health.scales(), [[1.0, 1.0]; 10]);
    }

    #[test]
    fn a_hit_leaves_a_mark_that_goes_away() {
        let mut health = Health::default();
        let mut pass = |life: Option<f32>, seconds: f32| {
            for _ in 0..(60.0 * seconds) as u32 {
                health.follow(life, 1.0 / 60.0);
            }
            health.parts().iter().map(|([from, to], _)| (100.0 * (to - from)).round()).collect::<Vec<_>>()
        };
        assert!(pass(None, 0.5).is_empty());
        assert_eq!(pass(Some(0.9), 1.0), [90.0]);
        assert_eq!(pass(Some(0.6), 0.2), [60.0, 30.0], "what is left, and what it lost");
        assert_eq!(pass(Some(0.6), 2.0), [60.0]);
        assert!(pass(None, 1.0).is_empty());
    }
}
