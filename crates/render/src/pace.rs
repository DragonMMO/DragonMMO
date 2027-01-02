//! Keeps the frame rate steady: when the card needs too long, fewer pixels are drawn, and with them
//! fewer triangles, because detail follows the pixels.

/// Frames that are averaged for one decision.
const FRAMES: u32 = 16;
/// Frames right after a change that are not like the others.
const NEW: u32 = 1;
/// The same after the start, and the frames that it looks at before it chooses a scale for this card. Until then it draws only
/// so much of the wanted one.
const FIRST: u32 = 12;
const LOOKS: u32 = 8;
const CAREFUL: f32 = 0.7;
/// Frames in which it may rise as far as there is room. Cards wake up slowly, and are several times slower until then.
const WAKES: u32 = 300;
/// Frames within which a second fall means that something grows, and how much lower it aims for each fall in a row.
const SOON: u32 = 40;
const AHEAD: f32 = 0.09;
/// So many decisions in a row have to find time to spare before it rises, and more if rising was a mistake the last time. Each
/// time it rises by this much at most, and if there is still time to spare then, it does so again after fewer of them.
const PATIENCE: u32 = 4;
const RISES: f32 = 1.25;
const AGAIN: u32 = 2;
/// What a slow frame counts for, so that it may take a little longer than the budget.
const SLOW: f32 = 0.88;
/// The smallest share of the wanted scale, and the scale from which on it may always go down so far. A full server that
/// burns everything around a player needs that on a midrange card.
const LEAST: f32 = 0.5;
const ENOUGH: f32 = 0.36;
/// About so much of the time for a picture with all pixels stays the same with fewer of them. In a small picture, that is most
/// of its time.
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
    /// Whether it still has to find out how fast the card is.
    new: bool,
    /// How often it fell in a row, and the frames since then.
    falls: u32,
    fell: u32,
    /// Frames since the start.
    age: u32,
}

impl Pace {
    pub fn new(budget: f32, most: f32) -> Self {
        let mut pace = Self {
            budget,
            most,
            scale: most,
            sum: 0.0,
            long: [0.0; 2],
            count: 0,
            over: [0; 2],
            skip: FIRST,
            calm: 0,
            patience: PATIENCE,
            since: 1000,
            new: budget > 0.0,
            falls: 0,
            fell: 1000,
            age: 0,
        };
        if pace.new {
            pace.scale = pace.round(most * CAREFUL);
        }
        pace
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Draws at this scale from now on, as if a slow frame had asked for it.
    pub fn choose(&mut self, scale: f32) {
        self.scale = scale;
        self.new = false;
    }

    fn round(&self, scale: f32) -> f32 {
        ((scale * 50.0).floor() / 50.0).clamp((self.most * LEAST).min(ENOUGH), self.most)
    }

    /// The scale at which a frame would take this share of the budget, when it takes `time` with the one in use. Pixels and
    /// triangles grow with its square.
    fn fit(&self, time: f32, share: f32) -> f32 {
        let now = FIXED + (1.0 - FIXED) * self.scale * self.scale;
        ((now * self.budget * share / time - FIXED).max(0.0) / (1.0 - FIXED)).sqrt()
    }

    /// The mean time since the last decision, without the longest one. A single hitch says nothing about the card, however long
    /// it was.
    fn usual(&self) -> f32 {
        (self.sum - self.long[0]) / (self.count - 1) as f32
    }

    /// Takes the time of one more frame, and the scale that it was drawn with. Returns a new scale if it should change.
    pub fn feed(&mut self, time: f32, drawn: f32) -> Option<f32> {
        // Times arrive late, and say nothing about a scale that came after them.
        if self.budget <= 0.0 || drawn != self.scale {
            return None;
        }
        self.fell = self.fell.saturating_add(1);
        self.age = self.age.saturating_add(1);
        if self.skip > 0 {
            self.skip -= 1;
            return None;
        }
        self.sum += time;
        self.over[0] += u32::from(time > self.budget);
        self.over[1] += u32::from(time > self.budget * 1.3);
        if time > self.long[0] {
            self.long = [time, self.long[0]];
        } else {
            self.long[1] = self.long[1].max(time);
        }
        self.count += 1;
        if self.new {
            if self.count < LOOKS {
                return None;
            }
            let usual = self.usual();
            (self.sum, self.long, self.count, self.over) = (0.0, [0.0; 2], 0, [0; 2]);
            self.new = false;
            return self.turn_to(self.fit(usual, 0.90));
        }
        // Far too slow is seen at once, and too slow after half the time, or sooner while something grows.
        let grows = self.fell < SOON;
        let hurry = self.over[1] >= if grows { 3 } else { 4 };
        let soon = self.over[0] >= if grows { 4 } else { 7 };
        if self.count < FRAMES && !hurry && !soon {
            return None;
        }
        // Two slow frames among sixteen stutter, even when the others are fast. One alone is an accident.
        let mean = self.usual().max(self.long[1] * SLOW);
        (self.sum, self.long, self.count, self.over) = (0.0, [0.0; 2], 0, [0; 2]);
        self.since = self.since.saturating_add(1);
        // This aims a little below the budget.
        let fit = self.fit(mean, 0.90);
        let new = if mean > self.budget {
            // Rising was a mistake, so the next time it waits longer.
            self.patience = if self.since < 12 { (self.patience * 2).min(64) } else { PATIENCE };
            self.calm = 0;
            // When it has just fallen and that wasn't enough, more will come, such as the fire of a whole server.
            self.falls = if grows { self.falls + 1 } else { 0 };
            self.fell = 0;
            self.fit(mean, 0.90 - AHEAD * self.falls.min(2) as f32).max(self.scale * if hurry { 0.6 } else { 0.75 })
        } else if fit > (self.scale * 1.04).min(self.most * 0.99) && self.scale < self.most {
            self.calm += 1;
            let wakes = self.age < WAKES && self.patience <= 8;
            if self.calm < self.patience && !wakes {
                return None;
            }
            self.calm = if self.patience == PATIENCE { PATIENCE - AGAIN } else { 0 };
            self.since = 0;
            let new = if wakes { fit } else { fit.min(self.scale * RISES) };
            if new > self.most * 0.96 { self.most } else { new }
        } else {
            self.calm = 0;
            return None;
        };
        self.turn_to(new)
    }

    fn turn_to(&mut self, scale: f32) -> Option<f32> {
        let scale = self.round(scale);
        if scale == self.scale {
            return None;
        }
        self.scale = scale;
        self.skip = NEW;
        Some(scale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `frames` on a card that needs `fixed` milliseconds and `pixels` more at full scale.
    fn run(pace: &mut Pace, frames: u32, fixed: f32, pixels: f32) -> (f32, u32) {
        let (mut time, mut changes) = (0.0, 0);
        for _ in 0..frames {
            let scale = pace.scale();
            time = fixed + pixels * scale * scale;
            changes += u32::from(pace.feed(time, scale).is_some());
        }
        (time, changes)
    }

    /// The slow ones among as many frames, when what the card needs comes from their number, and times arrive three frames late.
    fn slow(pace: &mut Pace, frames: u32, needs: impl Fn(u32) -> [f32; 2]) -> usize {
        let mut waiting = std::collections::VecDeque::new();
        let late = (0..frames).filter(|&frame| {
            let scale = pace.scale();
            let [fixed, pixels] = needs(frame);
            let time = fixed + pixels * scale * scale;
            waiting.push_back((time, scale));
            if waiting.len() > 3
                && let Some((time, scale)) = waiting.pop_front()
            {
                pace.feed(time, scale);
            }
            time > 16.7
        });
        late.count()
    }

    #[test]
    fn a_fast_card_draws_everything() {
        let mut pace = Pace::new(14.0, 1.0);
        assert_eq!(run(&mut pace, FIRST + LOOKS, 2.0, 8.0).1, 1);
        assert_eq!(run(&mut pace, 1000, 2.0, 8.0), (10.0, 0));
    }

    #[test]
    fn a_slow_card_has_no_slow_start() {
        let mut pace = Pace::new(14.5, 1.0);
        assert_eq!(slow(&mut pace, 600, |_| [5.0, 14.0]), 0);
        assert!(pace.scale() > 0.72, "{}", pace.scale());
    }

    #[test]
    fn a_card_that_wakes_up_is_not_taken_for_a_slow_one() {
        let mut pace = Pace::new(14.5, 1.0);
        slow(&mut pace, 90, |frame| if frame < 35 { [20.0, 30.0] } else { [2.0, 4.0] });
        assert_eq!(pace.scale(), 1.0);
    }

    #[test]
    fn a_fire_that_grows_is_hardly_felt() {
        let mut pace = Pace::new(14.5, 1.0);
        run(&mut pace, 600, 5.0, 8.0);
        assert_eq!(pace.scale(), 1.0);
        let slow = slow(&mut pace, 600, |frame| {
            let grown = (frame as f32 / 60.0).min(1.0);
            [5.0 + 6.0 * grown, 8.0 + 14.0 * grown]
        });
        assert!(slow < 14, "{slow} slow frames");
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
        let slow = slow(&mut pace, 600, |_| [11.0, 22.0]);
        assert!(slow < 25, "{slow} slow frames");
        // And it doesn't go to and fro after that.
        assert!(run(&mut pace, 3000, 11.0, 22.0).1 < 4);
    }

    #[test]
    fn a_single_hitch_changes_nothing() {
        let mut pace = Pace::new(14.5, 1.0);
        for _ in 0..40 {
            run(&mut pace, 37, 5.0, 7.0);
            pace.feed(150.0, pace.scale());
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
    fn a_picture_is_sharp_again_soon_after_a_fire() {
        let mut pace = Pace::new(14.5, 1.0);
        run(&mut pace, 600, 5.0, 8.0);
        run(&mut pace, 600, 11.0, 22.0);
        assert!(pace.scale() < 0.4, "{}", pace.scale());
        let mut frames = 0;
        while pace.scale() < 1.0 && frames < 3000 {
            frames += 16;
            assert!(run(&mut pace, 16, 5.0, 8.0).0 < 14.5);
        }
        assert!(frames < 300, "{frames} frames");
    }

    #[test]
    fn there_is_a_limit() {
        for (most, least) in [(1.0, 0.36), (0.8, 0.36), (0.6, 0.3)] {
            let mut pace = Pace::new(14.0, most);
            run(&mut pace, 3000, 30.0, 30.0);
            assert_eq!(pace.scale(), least);
        }
    }
}
