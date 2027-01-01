//! Keeps the frame rate steady: when the card needs too long, fewer pixels are drawn, and with them
//! fewer triangles, because detail follows the pixels.

/// Frames that are averaged for one decision.
const FRAMES: u32 = 16;
/// Frames after a change whose times still belong to the old size.
const LATE: u32 = 6;
/// What a slow frame counts for, so that it may take a little longer than the budget.
const SLOW: f32 = 0.88;
/// The smallest share of the wanted scale, and the scale from which on it may always go down so far. A full server that
/// burns everything around a player needs that on a midrange card.
const LEAST: f32 = 0.5;
const ENOUGH: f32 = 0.4;
/// About so much of the time stays the same with fewer pixels.
const FIXED: f32 = 0.25;

pub struct Pace {
    /// Milliseconds that a frame may take.
    budget: f32,
    /// The scale that the settings ask for, and the one in use.
    most: f32,
    scale: f32,
    sum: f32,
    /// The two longest times since the last decision.
    long: [f32; 2],
    count: u32,
    /// Frames since the last decision that took longer than the budget, and those that took far longer.
    over: [u32; 2],
    /// Frames that don't count yet.
    skip: u32,
    /// Decisions in a row that found time to spare, and how many it takes before the scale rises.
    calm: u32,
    patience: u32,
    /// Decisions since it last rose.
    since: u32,
}

impl Pace {
    pub fn new(budget: f32, most: f32) -> Self {
        Self { budget, most, scale: most, sum: 0.0, long: [0.0; 2], count: 0, over: [0; 2], skip: 30, calm: 0, patience: 4, since: 1000 }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Draws at this scale from now on, as if a slow frame had asked for it.
    pub fn choose(&mut self, scale: f32) {
        self.scale = scale;
    }

    /// Takes the time of one more frame. Returns a new scale if it should change.
    pub fn feed(&mut self, time: f32) -> Option<f32> {
        if self.budget <= 0.0 {
            return None;
        }
        if self.skip > 0 {
            self.skip -= 1;
            return None;
        }
        // A single hitch says nothing about the card, however long it was.
        self.sum += time.min(self.budget * 3.0);
        self.over[0] += u32::from(time > self.budget);
        self.over[1] += u32::from(time > self.budget * 1.3);
        if time > self.long[0] {
            self.long = [time, self.long[0]];
        } else {
            self.long[1] = self.long[1].max(time);
        }
        self.count += 1;
        // Far too slow is seen at once, and too slow after half the time.
        let hurry = self.over[1] >= 4;
        let soon = self.over[0] >= 7;
        if self.count < FRAMES && !hurry && !soon {
            return None;
        }
        // Two slow frames among sixteen stutter, even when the others are fast. One alone is an accident.
        let mean = (self.sum / self.count as f32).max(self.long[1] * SLOW);
        (self.sum, self.long, self.count, self.over) = (0.0, [0.0; 2], 0, [0; 2]);
        self.since = self.since.saturating_add(1);
        // Pixels and triangles grow with the square of the scale. This aims a little below the budget.
        let fit = self.scale * ((self.budget * 0.90 / mean - FIXED).max(0.0) / (1.0 - FIXED)).sqrt();
        let new = if mean > self.budget {
            // Rising was a mistake, so the next time it waits longer.
            self.patience = if self.since < 12 { (self.patience * 2).min(64) } else { 4 };
            self.calm = 0;
            fit.max(self.scale * if hurry { 0.6 } else { 0.75 })
        } else if fit > self.scale * 1.04 && self.scale < self.most {
            self.calm += 1;
            if self.calm < self.patience {
                return None;
            }
            self.calm = 0;
            self.since = 0;
            fit.min(self.scale * 1.08)
        } else {
            self.calm = 0;
            return None;
        };
        let new = ((new * 50.0).floor() / 50.0).clamp((self.most * LEAST).min(ENOUGH), self.most);
        if new == self.scale {
            return None;
        }
        self.scale = new;
        self.skip = LATE;
        Some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `frames` on a card that needs `fixed` milliseconds and `pixels` more at full scale.
    fn run(pace: &mut Pace, frames: u32, fixed: f32, pixels: f32) -> (f32, u32) {
        let (mut time, mut changes) = (0.0, 0);
        for _ in 0..frames {
            time = fixed + pixels * pace.scale() * pace.scale();
            changes += u32::from(pace.feed(time).is_some());
        }
        (time, changes)
    }

    #[test]
    fn a_fast_card_draws_everything() {
        let mut pace = Pace::new(14.0, 1.0);
        assert_eq!(run(&mut pace, 1000, 2.0, 8.0), (10.0, 0));
    }

    #[test]
    fn a_slow_card_draws_less_until_it_fits() {
        let mut pace = Pace::new(14.0, 1.0);
        let (time, changes) = run(&mut pace, 300, 4.0, 18.0);
        assert!(time <= 14.0 && time > 11.0, "{time}");
        assert!(changes < 8, "{changes}");
        // Then it stays.
        assert!(run(&mut pace, 3000, 4.0, 18.0).1 < 4);
    }

    #[test]
    fn a_sudden_fire_is_over_soon() {
        // As many dragons as a server holds begin to breathe, on a midrange card.
        let mut pace = Pace::new(14.5, 1.0);
        run(&mut pace, 600, 5.0, 8.0);
        assert_eq!(pace.scale(), 1.0);
        let slow = (0..600).filter(|_| run(&mut pace, 1, 11.0, 22.0).0 > 16.7).count();
        assert!(slow < 25, "{slow} slow frames");
        // And it doesn't go to and fro after that.
        assert!(run(&mut pace, 3000, 11.0, 22.0).1 < 4);
    }

    #[test]
    fn a_single_hitch_changes_nothing() {
        let mut pace = Pace::new(14.5, 1.0);
        for _ in 0..40 {
            run(&mut pace, 37, 5.0, 7.0);
            pace.feed(150.0);
        }
        assert_eq!(pace.scale(), 1.0);
    }

    #[test]
    fn it_rises_again_after_a_dense_place() {
        let mut pace = Pace::new(14.0, 1.0);
        run(&mut pace, 600, 5.0, 20.0);
        assert!(pace.scale() < 0.75);
        run(&mut pace, 2000, 2.0, 8.0);
        assert_eq!(pace.scale(), 1.0);
    }

    #[test]
    fn there_is_a_limit() {
        for (most, least) in [(1.0, 0.4), (0.8, 0.4), (0.6, 0.3)] {
            let mut pace = Pace::new(14.0, most);
            run(&mut pace, 3000, 30.0, 30.0);
            assert_eq!(pace.scale(), least);
        }
    }
}
