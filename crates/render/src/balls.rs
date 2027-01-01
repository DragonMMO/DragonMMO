//! Balls of fire that dragons throw: how they grow between the jaws, fly with a tail of flames and a trail of smoke, and
//! burst.
//!
//! Whoever draws a picture says in each one which balls there are, and where one bursts. The rest follows from the time
//! since then. All of it are boxes that the card looks through, as with all other fire, see `blasts.wgsl`. The more there
//! are, the sooner their smoke is gone, so the work only grows for a while.

use glam::{DVec3, Vec2, Vec3, Vec4};

use crate::burn::{BALL, BLAST, Flames, TRAIL};
use crate::jets::{End, smoothstep};

/// Metres from the middle of a ball of an adult to its edge: when it leaves the jaws, and a moment later.
const WIDE: [f32; 2] = [0.40, 1.0];
const SWELLS: f32 = 0.16;
/// Metres of flames behind it.
const TAIL: f32 = 8.0;
/// How far flames reach out of it, and smoke out of its trail and billows out of a burst, next to how wide they are. The
/// same numbers are in the shader.
const LICKS: f32 = 1.75;
const DRIFTS: f32 = 1.25;
const REACH: f32 = 1.42;

/// Seconds that smoke hangs where a ball flew, metres between two places that a trail goes through, and metres per second
/// that it rises.
const HANGS: f64 = 2.6;
const APART: f64 = 5.0;
const RISES: f32 = 1.1;
/// The most pieces of trails in a picture.
const MOST_PIECES: usize = 1200;

/// Seconds that the smoke of a burst takes to be gone, and the most of them in a picture.
const LASTS: f64 = 4.6;
const MOST_BLASTS: usize = 72;
/// So many can be there at once until each one is gone sooner.
const FEW: f32 = 10.0;
/// Metres from which nobody sees a ball, and its trail.
const FAR: f32 = 2500.0;
const FAR_TRAILS: f32 = 700.0;

/// A ball of fire.
#[derive(Clone, Copy, Debug)]
pub struct Ball {
    /// Stays the same from picture to picture.
    pub id: u64,
    pub at: DVec3,
    /// Metres per second. While it is between the jaws, that is how fast the dragon flies.
    pub velocity: Vec3,
    /// The way in which it flies, or will fly.
    pub way: Vec3,
    /// Compared with one of an adult.
    pub size: f32,
    /// Seconds since it left the jaws.
    pub age: f32,
    /// How far it has grown between the jaws, from 0 to 1. None as soon as it flies.
    pub grown: Option<f32>,
}

/// Where a ball bursts.
#[derive(Clone, Copy, Debug)]
pub struct Blast {
    /// The ball that it was.
    pub ball: u64,
    pub at: DVec3,
    /// Out of what it hit.
    pub out: Vec3,
    /// How the ball flew, and for how many seconds.
    pub velocity: Vec3,
    pub age: f32,
    pub size: f32,
    /// It hit water, which turns to steam.
    pub wet: bool,
}

#[derive(Clone, Debug)]
struct Trail {
    ball: u64,
    size: f32,
    /// When the ball was where, and the number of that place.
    places: Vec<(f64, DVec3, u32)>,
    count: u32,
    /// Whether the ball is in the picture, and whether it has burst.
    flies: bool,
    over: bool,
}

/// All balls of fire, and what is left of them. See [`crate::Renderer::balls`].
#[derive(Clone, Debug, Default)]
pub struct Balls {
    now: Vec<Ball>,
    trails: Vec<Trail>,
    blasts: Vec<(f64, Blast)>,
    time: f64,
}

/// What the card gets of all that.
#[derive(Default)]
pub(crate) struct Shown {
    /// How far away each box is, and the ends that those of trails are between.
    pub boxes: Vec<(f32, Flames)>,
    pub ends: Vec<End>,
    /// Where lamps are, how many square metres of flames each of them stands for, and metres from the middle of those to
    /// their edge.
    pub lamps: Vec<(Vec3, f32, f32)>,
}

/// A number from 0 to 1 that belongs to a ball for good.
fn own(ball: u64) -> f32 {
    ((ball as f64 + 1.0) * 0.618_033_988_75).fract() as f32
}

/// How wide a burst of size 1 is after some seconds, and how fast that grows. Hot gas comes out of the oil at an even rate,
/// so the room that it takes grows evenly for half a second, to flames of 5.8 m. `sim::oil` has the law for that. The
/// smoke takes in air and grows on.
fn grows(t: f32) -> [f32; 2] {
    const FILLS: f32 = 0.505;
    let (full, smoke) = ((t / FILLS).tanh(), (-0.9 * t).exp());
    let wide = (1.0 + 194.0 * full).cbrt();
    let fast = 194.0 / FILLS * (1.0 - full * full) / (3.0 * wide * wide);
    [wide + 1.4 * (1.0 - smoke), fast.min(40.0) + 0.9 * 1.4 * smoke]
}

/// How slowly one goes, next to one of size 1. The same is in the shader.
fn slow(size: f32) -> f32 {
    size.powf(0.75)
}

impl Balls {
    /// All balls that there are in this moment.
    pub fn follow(&mut self, balls: Vec<Ball>, time: f64) {
        if !(self.time..self.time + 3.0).contains(&time) {
            // Someone loaded a save.
            self.trails.clear();
            self.blasts.retain(|(from, _)| (time - 0.1..time + 0.1).contains(from));
        }
        self.time = time;
        for trail in &mut self.trails {
            trail.flies = balls.iter().any(|ball| ball.id == trail.ball && ball.grown.is_none());
        }
        for ball in balls.iter().filter(|ball| ball.grown.is_none()) {
            let trail = match self.trails.iter_mut().find(|trail| trail.ball == ball.id) {
                Some(trail) => trail,
                None => {
                    let first = (time - f64::from(ball.age), ball.at - (ball.velocity * ball.age).as_dvec3(), 0);
                    self.trails.push(Trail { ball: ball.id, size: ball.size, places: vec![first], count: 0, flies: true, over: false });
                    self.trails.last_mut().expect("it was just made")
                }
            };
            if !trail.over {
                trail.passes(ball.at, time, APART);
            }
        }
        for trail in &mut self.trails {
            let lasts = HANGS * f64::from(trail.size.sqrt());
            // The one before still holds the end of the smoke.
            let gone = trail.places.partition_point(|(from, ..)| time - from > lasts);
            trail.places.drain(..gone.saturating_sub(1));
        }
        self.trails.retain(|trail| {
            trail.flies || trail.places.last().is_some_and(|(from, ..)| time - from < HANGS * f64::from(trail.size.sqrt()))
        });
        self.blasts.retain(|(from, blast)| time - from < LASTS * f64::from(slow(blast.size)));
        self.now = balls;
    }

    /// One bursts at some time, which can be a moment ahead.
    pub fn burst(&mut self, blast: Blast, time: f64) {
        if let Some(trail) = self.trails.iter_mut().find(|trail| trail.ball == blast.ball) {
            trail.passes(blast.at, time, 0.5);
            trail.over = true;
        }
        self.blasts.push((time, blast));
    }

    pub(crate) fn show(&self, eye: Vec3, wind: Vec2) -> Shown {
        let mut shown = Shown::default();
        for ball in &self.now {
            let far = ball.at.as_vec3().distance(eye);
            if far < FAR {
                shown.ball(ball, far);
            }
        }
        self.show_trails(&mut shown, eye, wind);
        // Those that are not over yet when the picture is drawn, the nearest first.
        let begun = self.blasts.iter().filter(|(from, _)| *from <= self.time);
        let mut blasts: Vec<_> = begun.map(|(from, blast)| (blast.at.as_vec3().distance(eye), (self.time - from) as f32, blast)).collect();
        blasts.retain(|(far, ..)| *far < FAR);
        blasts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let sooner = (blasts.len() as f32 / FEW).sqrt().clamp(1.0, 2.6);
        blasts.truncate(MOST_BLASTS);
        for (_, t, blast) in blasts {
            shown.blast(blast, t, eye, wind, LASTS as f32 * slow(blast.size) / sooner);
        }
        shown
    }

    fn show_trails(&self, shown: &mut Shown, eye: Vec3, wind: Vec2) {
        let mut near: Vec<_> = self.trails.iter().filter(|trail| trail.places.len() > 1).collect();
        let far = |trail: &Trail| trail.places.iter().map(|(_, at, _)| at.as_vec3().distance(eye)).fold(f32::MAX, f32::min);
        near.retain(|trail| far(trail) < FAR_TRAILS);
        near.sort_by(|a, b| far(a).total_cmp(&far(b)));
        for trail in near {
            // Far away it goes through fewer places.
            let step = 1 << (far(trail) / 150.0) as u32;
            let ends = trail.ends(self.time, step, wind, eye);
            if ends.len() < 2 || shown.ends.len() + ends.len() > MOST_PIECES {
                continue;
            }
            for (i, two) in ends.windows(2).enumerate() {
                let out = Vec3::splat(two[0].wide.max(two[1].wide) * DRIFTS);
                if two[0].much.max(two[1].much) < 0.01 {
                    continue;
                }
                let [a, b] = [two[0].at, two[1].at];
                // Its place among the ends is known later.
                let first = Vec4::new((shown.ends.len() + i) as f32, 0.0, 0.0, 0.0);
                let flames = Flames { low: a.min(b) - out, page: TRAIL, high: a.max(b) + out, a: first, ..bytemuck::Zeroable::zeroed() };
                shown.boxes.push((((a + b) / 2.0).distance(eye), flames));
            }
            shown.ends.extend(ends);
        }
    }
}

impl Trail {
    fn passes(&mut self, at: DVec3, time: f64, apart: f64) {
        // The last place is where the ball is now, until it is far enough from the one before.
        if let [.., before, last] = &mut self.places[..]
            && last.1.distance(before.1) < apart * f64::from(self.size)
        {
            (last.0, last.1) = (time, at);
            return;
        }
        if self.places.last().is_some_and(|last| last.1.distance(at) > 0.05) {
            self.count += 1;
            self.places.push((time, at, self.count));
        }
    }

    /// From the oldest smoke to the ball.
    fn ends(&self, time: f64, step: u32, wind: Vec2, eye: Vec3) -> Vec<End> {
        let slow = self.size.sqrt();
        let last = self.places.len() - 1;
        let places = self.places.iter().enumerate().filter(|(i, (.., number))| *i == last || number % step == 0);
        let mut ends: Vec<End> = places
            .map(|(i, (from, at, number))| {
                let t = (time - from) as f32;
                let age = (t / (HANGS as f32 * slow)).clamp(0.0, 1.0);
                let wide = self.size * (0.50 + 1.25 * age.powf(0.6));
                let drift = Vec3::new(wind.x * 0.6, RISES, wind.y * 0.6) * t;
                let at = at.as_vec3() + drift;
                // It begins softly in front of the jaws, and behind the flames of the ball. Nobody should fly blind in it.
                let begins = if *number == 0 { 0.0 } else { 1.0 };
                let young = if self.flies && i == last { 0.0 } else { smoothstep(0.0, 0.05, age) };
                let clear = smoothstep(1.5, 6.0, at.distance(eye) / wide);
                let much = 1.1 * begins * young * clear * (1.0 - age).powf(1.8);
                End {
                    at,
                    wide,
                    along: Vec3::NEG_Z,
                    age,
                    velocity: drift,
                    much,
                    side: Vec3::X,
                    size: self.size,
                    behind: Vec3::ZERO,
                    flown: 0.0,
                }
            })
            .collect();
        // Each plane between two pieces lies halfway between their ways.
        let at: Vec<Vec3> = ends.iter().map(|end| end.at).collect();
        let way = |a: usize, b: usize| (at[b] - at[a]).normalize_or(Vec3::NEG_Z);
        let all = ends.len();
        for (i, end) in ends.iter_mut().enumerate() {
            end.along = match i {
                0 => way(0, 1.min(all - 1)),
                _ if i + 1 == all => way(i - 1, i),
                _ => (way(i - 1, i) + way(i, i + 1)).normalize_or(Vec3::NEG_Z),
            };
        }
        if let Some(end) = ends.last_mut() {
            end.size = -end.size;
        }
        ends
    }
}

impl Shown {
    fn ball(&mut self, ball: &Ball, far: f32) {
        let Ball { velocity, size, age, .. } = *ball;
        let (at, slow) = (ball.at.as_vec3(), size.sqrt());
        let way = ball.way.normalize_or(Vec3::NEG_Z);
        let (wide, tail, way, bright) = match ball.grown {
            // Its flames lick up and back between the jaws.
            Some(grown) => {
                // The oil that comes in fills it evenly.
                let wide = WIDE[0] * size * grown.clamp(0.0, 1.0).cbrt();
                (wide, 2.6 * wide, (way * 0.7 - Vec3::Y).normalize_or(way), 0.80 + 0.20 * grown)
            }
            None => {
                let swells = smoothstep(0.0, SWELLS * slow, age);
                let wide = size * (WIDE[0] + (WIDE[1] - WIDE[0]) * swells);
                (wide, (1.6 * wide + 0.75 * velocity.length() * age).min(TAIL * size), way, 1.0)
            }
        };
        if wide < 0.02 * size {
            return;
        }
        let (tip, out) = (at - way * tail, Vec3::splat(wide * LICKS));
        let held = f32::from(ball.grown.is_some());
        let flames = Flames {
            low: at.min(tip) - out,
            page: BALL,
            high: at.max(tip) + out,
            grows: 0.0,
            a: at.extend(wide),
            b: way.extend(tail),
            c: velocity.extend(age),
            d: Vec4::new(own(ball.id), bright, size, held),
            e: Vec4::ZERO,
        };
        self.boxes.push((far, flames));
        self.lamps.push((at, 9.0 * wide * wide * bright * if ball.grown.is_some() { 1.6 } else { 2.6 }, wide));
    }

    fn blast(&mut self, blast: &Blast, t: f32, eye: Vec3, wind: Vec2, lasts: f32) {
        let (size, slow) = (blast.size, slow(blast.size));
        let own_time = t / slow;
        let part = t / lasts;
        if part >= 1.0 {
            return;
        }
        let [wide, fast] = grows(own_time);
        let start = blast.at.as_vec3();
        // Out of what it hit, and some of it still goes on, but not into that.
        let on = blast.velocity - blast.out * blast.velocity.dot(blast.out).min(0.0);
        let on = on.clamp_length_max(70.0) * 0.055 * (1.0 - (-6.0 * own_time).exp());
        let rises = 2.6 * slow * (t - (1.0 - (-1.1 * t).exp()) / 1.1);
        let drift = Vec3::new(wind.x * 0.6, 0.0, wind.y * 0.6) * t * (t * 0.6).min(1.0);
        let at = start + blast.out * (0.42 * wide * size) + on + Vec3::Y * rises + drift;
        let wide = wide * size;
        // Nobody should fly blind in the smoke.
        let far = at.distance(eye);
        let clear = 1.0 - (1.0 - smoothstep(0.7, 1.5, far / wide)) * smoothstep(0.5, 1.4, own_time);
        let much = 5.0 * (1.0 - 0.62 * smoothstep(0.9, 3.2, own_time)) * smoothstep(1.0, 0.45, part) * clear;
        let out = Vec3::splat(wide * REACH);
        let flames = Flames {
            low: at - out,
            page: BLAST,
            high: at + out,
            grows: fast / slow / (wide / size),
            a: at.extend(wide),
            b: start.extend(t),
            c: blast.velocity.extend(blast.age),
            d: Vec4::new(own(blast.ball), much, size, f32::from(blast.wet)),
            e: Vec4::ZERO,
        };
        self.boxes.push((far, flames));
        // A flash at first, and then the light of the fire.
        let cools = if blast.wet { 1.6 } else { 1.0 };
        let light = 240.0 * (-15.0 * own_time).exp() + 150.0 * (-2.3 * cools * own_time).exp();
        let light = light * size * size * smoothstep(2.4, 1.2, own_time);
        if light > 0.5 {
            self.lamps.push((at, light, 0.7 * wide));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: Vec3 = Vec3::new(30.0, 10.0, 0.0);

    fn ball(id: u64, z: f64, age: f32) -> Ball {
        let velocity = Vec3::NEG_Z * 60.0;
        Ball { id, at: DVec3::new(0.0, 10.0, z), velocity, way: Vec3::NEG_Z, size: 1.0, age, grown: None }
    }

    fn blast(ball: u64, at: DVec3) -> Blast {
        Blast { ball, at, out: Vec3::Y, velocity: Vec3::NEG_Z * 60.0, age: 1.0, size: 1.0, wet: false }
    }

    fn pages(shown: &Shown, page: u32) -> Vec<&Flames> {
        shown.boxes.iter().map(|(_, flames)| flames).filter(|flames| flames.page == page).collect()
    }

    #[test]
    fn smoke_hangs_where_a_ball_flew_until_it_is_gone() {
        let mut balls = Balls::default();
        for i in 0..=60 {
            let t = f64::from(i) / 60.0;
            balls.follow(vec![ball(1, -60.0 * t, t as f32)], t);
        }
        let shown = balls.show(EYE, Vec2::ZERO);
        assert_eq!((pages(&shown, BALL).len(), pages(&shown, BLAST).len(), shown.lamps.len()), (1, 0, 1));
        let (first, last) = (shown.ends[0], shown.ends[shown.ends.len() - 1]);
        assert!(first.at.z > -6.0 && (last.at.z + 60.0).abs() < 0.1, "{} {}", first.at, last.at);
        assert!(shown.ends.windows(2).all(|two| two[0].at.z > two[1].at.z && two[0].age > two[1].age && two[0].wide > two[1].wide));
        // Each box holds both of its ends.
        for flames in pages(&shown, TRAIL) {
            let i = flames.a.x as usize;
            for end in &shown.ends[i..=i + 1] {
                assert!(end.at.cmpge(flames.low).all() && end.at.cmple(flames.high).all());
            }
        }
        balls.burst(blast(1, DVec3::new(0.0, 10.0, -62.0)), 1.03);
        balls.follow(vec![], 1.0);
        assert!(pages(&balls.show(EYE, Vec2::ZERO), BLAST).is_empty(), "it burst before it got there");
        balls.follow(vec![], 1.1);
        let shown = balls.show(EYE, Vec2::ZERO);
        assert!(pages(&shown, BALL).is_empty() && pages(&shown, BLAST).len() == 1 && !pages(&shown, TRAIL).is_empty());
        for i in 0..400 {
            balls.follow(vec![], 1.1 + f64::from(i) / 60.0);
        }
        assert!(balls.show(EYE, Vec2::ZERO).boxes.is_empty() && balls.trails.is_empty() && balls.blasts.is_empty());
    }

    #[test]
    fn a_burst_swells_and_fades_without_a_jump() {
        let mut balls = Balls::default();
        balls.follow(vec![], 0.0);
        balls.burst(blast(1, DVec3::ZERO), 0.0);
        let mut last: Option<(f32, f32, Vec3)> = None;
        for i in 1..=300 {
            balls.follow(vec![], f64::from(i) / 60.0);
            let shown = balls.show(EYE, Vec2::new(3.0, 1.0));
            let Some(flames) = pages(&shown, BLAST).first().copied() else {
                assert!(last.is_some_and(|last| last.1 < 0.05), "it was still thick at the end: {last:?}");
                return;
            };
            let (wide, much, at) = (flames.a.w, flames.d.y, flames.a.truncate());
            if let Some((before, thick, from)) = last {
                assert!(wide >= before && wide - before < 0.85, "{i}: {before} {wide}");
                assert!((much - thick).abs() < 0.12 && at.distance(from) < 0.8, "{i}: {thick} {much} {from} {at}");
            }
            last = Some((wide, much, at));
        }
        panic!("it never ends");
    }

    #[test]
    fn a_burst_is_as_wide_as_the_law_says() {
        for (t, wide) in [(0.1, 3.4), (0.25, 4.6), (0.505, 5.8)] {
            assert!((grows(t)[0] - wide).abs() < 0.45, "{} m after {t} s", grows(t)[0]);
        }
        // Half as wide with an eighth of the oil, and it is sooner over.
        let mut balls = Balls::default();
        balls.follow(vec![], 0.0);
        balls.burst(Blast { size: 0.5, ..blast(1, DVec3::ZERO) }, 0.0);
        balls.follow(vec![], 0.505 * f64::from(slow(0.5)));
        let shown = balls.show(EYE, Vec2::ZERO);
        assert!((pages(&shown, BLAST)[0].a.w - 0.5 * grows(0.505)[0]).abs() < 0.01 && slow(0.5) < 0.6);
    }

    #[test]
    fn however_many_there_are_the_card_gets_only_so_much_work() {
        let mut balls = Balls::default();
        for i in 0..240 {
            let t = f64::from(i) / 60.0;
            let all = (0..128).map(|k| Ball { at: DVec3::new(k as f64 * 5.0, 10.0, -60.0 * t), ..ball(k, 0.0, t as f32) });
            balls.follow(all.collect(), t);
            balls.burst(blast(1000 + i as u64, DVec3::new(f64::from(i), 0.0, -80.0)), t);
        }
        let shown = balls.show(EYE, Vec2::ZERO);
        assert_eq!(pages(&shown, BALL).len(), 128);
        assert!(shown.ends.len() <= MOST_PIECES && pages(&shown, TRAIL).len() <= MOST_PIECES);
        assert!(pages(&shown, BLAST).len() <= MOST_BLASTS);
        // A save from another time leaves nothing of that.
        balls.follow(vec![], 4000.0);
        assert!(balls.show(EYE, Vec2::ZERO).boxes.is_empty());
    }

    #[test]
    fn the_shader_reaches_as_far_as_the_boxes() {
        let shader = include_str!("shaders/blasts.wgsl");
        for (name, number) in [("LICKS", LICKS), ("DRIFTS", DRIFTS), ("REACH", REACH)] {
            assert!(shader.contains(&format!("const {name}: f32 = {number};")), "{name}");
        }
    }
}
