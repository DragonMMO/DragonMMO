//! Black smoke that a breath of fire leaves in the air. While gas burns out, some of it becomes a puff that slows
//! down, rises, gets wider and thins out. A puff is one box for the card, see `in_soot` in `flames.wgsl`, and a
//! breath never has more than about thirty of them.

use std::collections::BTreeMap;

use glam::{Vec2, Vec3, Vec4};

use crate::blaze::Smokes;
use crate::burn::{Flames, SOOT};
use crate::jets::{End, smoothstep};

/// Seconds between two puffs of an adult, and how long each one lasts.
const EVERY: f64 = 0.14;
const LASTS: f64 = 4.2;
/// From this age on gas turns into smoke. It is 1 when all has burned up.
const FROM: f32 = 0.28;
/// How fast puffs lose the speed of the jet, per second, and metres per second that they rise.
const BRAKES: f32 = 2.0;
const RISES: f32 = 1.9;
/// So many dragons can breathe at once until each one makes fewer puffs, which are larger.
const FEW: f32 = 6.0;
/// More of them have no room.
const MOST: usize = 512;
/// How far a puff reaches, next to its radius.
const REACH: f32 = 1.2;

struct Puff {
    at: Vec3,
    velocity: Vec3,
    /// Metres from its middle to its edge at first.
    wide: f32,
    born: f64,
    /// How large the dragon is next to an adult.
    size: f32,
    much: f32,
    /// How much it glows at first.
    glows: f32,
    /// How large its curls are next to those of a breath.
    curls: f32,
}

#[derive(Default)]
pub(crate) struct Fumes {
    puffs: Vec<Puff>,
    /// When each breath makes its next puff, and how many it has made.
    next: BTreeMap<u64, (f64, u32)>,
    time: f64,
}

impl Fumes {
    /// Lets old puffs go. After a leap in time there are none.
    pub fn pass(&mut self, time: f64) {
        if !(self.time..self.time + 3.0).contains(&time) {
            self.puffs.clear();
            self.next.clear();
        }
        self.time = time;
        self.puffs.retain(|puff| time - puff.born < LASTS * f64::from(puff.size.sqrt()));
        self.next.retain(|_, (at, _)| time - *at < 1.0);
    }

    /// Makes smoke of one of `count` jets, less often if it is far away or if there are many.
    pub fn rise(&mut self, id: u64, ends: &[End], far: f32, count: usize) {
        let (Some(first), Some(last)) = (ends.first(), ends.last()) else { return };
        let rare = (far / 100.0).max((count as f32 / FEW).sqrt()).clamp(1.0, 4.5);
        let every = EVERY * f64::from(first.size.sqrt() * rare);
        let (next, made) = self.next.entry(id).or_insert((self.time, 0));
        while *next <= self.time {
            *next += every;
            *made += 1;
            // Steps of the golden ratio fill the jet evenly.
            let age = FROM + (1.0 - FROM) * (*made as f32 * 0.618_034).fract();
            if !(first.age..=last.age).contains(&age) || self.puffs.len() >= MOST {
                continue;
            }
            let i = ends.partition_point(|end| end.age < age).clamp(1, ends.len() - 1);
            let [a, b] = [ends[i - 1], ends[i]];
            let t = ((age - a.age) / (b.age - a.age).max(1e-3)).clamp(0.0, 1.0);
            let much = a.much + (b.much - a.much) * t;
            if much < 0.05 {
                continue;
            }
            self.puffs.push(Puff {
                at: a.at.lerp(b.at, t),
                velocity: a.velocity.lerp(b.velocity, t),
                wide: (a.wide + (b.wide - a.wide) * t) * rare.powf(0.2),
                born: self.time,
                size: first.size,
                much: much * rare.sqrt(),
                glows: 1.0,
                curls: 1.0,
            });
        }
    }

    /// Makes smoke behind one of `count` dragons that burn.
    pub fn leave(&mut self, from: &Smokes, eye: Vec3, count: usize) {
        let rare = (from.at.distance(eye) / 100.0).max((count as f32 / FEW).sqrt()).clamp(1.0, 4.5);
        let every = EVERY * f64::from(from.size.sqrt() * rare);
        // Its breath has another number.
        let (next, _) = self.next.entry(from.id | 1 << 62).or_insert((self.time, 0));
        while *next <= self.time {
            *next += every;
            if self.puffs.len() < MOST {
                let Smokes { at, velocity, wide, size, much, .. } = *from;
                self.puffs.push(Puff { at, velocity, wide, born: self.time, size, much: much * rare.sqrt(), glows: 0.2, curls: 0.35 });
            }
        }
    }

    /// The boxes of all puffs, and how far away each one is.
    pub fn show(&self, eye: Vec3, wind: Vec2) -> impl Iterator<Item = (f32, Flames)> {
        self.puffs.iter().filter_map(move |puff| {
            let t = (self.time - puff.born) as f32;
            let slow = puff.size.sqrt();
            // From 0 to 1 while it lasts.
            let part = t / (LASTS as f32 * slow);
            let brakes = BRAKES / slow;
            let left = (-brakes * t).exp();
            let drift = Vec3::new(wind.x * 0.6, RISES * slow, wind.y * 0.6);
            let at = puff.at + puff.velocity * ((1.0 - left) / brakes) + drift * t;
            let wide = puff.wide * (0.80 + 0.70 * part.powf(0.7)) + 0.9 * puff.size;
            let far = at.distance(eye);
            // Nobody should fly blind in the smoke of their own fire.
            let clear = smoothstep(0.5, 2.0, far / wide);
            let much = puff.much * clear * smoothstep(0.0, 0.13, part) * (1.0 - part).powf(1.2);
            (much > 0.004).then(|| {
                let out = Vec3::splat(wide * REACH);
                let flames = Flames {
                    low: at - out,
                    page: SOOT,
                    high: at + out,
                    grows: 0.0,
                    a: at.extend(wide),
                    // It still glows from within at first.
                    b: Vec4::new(much, puff.glows * (-3.2 * t / slow).exp(), part, puff.size * puff.curls),
                    c: (puff.velocity * left + drift).extend(0.0),
                    d: Vec4::ZERO,
                    e: Vec4::ZERO,
                };
                (far, flames)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use bytemuck::Zeroable;

    use super::*;

    fn jet() -> [End; 2] {
        let end = |age: f32| End {
            at: Vec3::new(0.0, 20.0, -50.0 * age),
            wide: 0.3 + 5.0 * age,
            along: Vec3::NEG_Z,
            age,
            velocity: Vec3::new(0.0, 0.0, -20.0),
            much: 1.0,
            size: 1.0,
            ..End::zeroed()
        };
        [end(0.0), end(1.0)]
    }

    /// Breathes for two seconds and waits for some more.
    fn after(seconds: f64) -> Fumes {
        let mut fumes = Fumes::default();
        for tick in 0..((2.0 + seconds) * 60.0) as u32 {
            let time = 100.0 + f64::from(tick) / 60.0;
            fumes.pass(time);
            if tick < 120 {
                fumes.rise(7, &jet(), 30.0, 1);
            }
        }
        fumes
    }

    #[test]
    fn smoke_stays_for_a_while_and_then_it_is_gone() {
        let eye = Vec3::new(0.0, 20.0, 60.0);
        let now: Vec<_> = after(0.5).show(eye, Vec2::ZERO).collect();
        assert!((8..=30).contains(&now.len()), "{}", now.len());
        // It hangs where the fire burned out, and a little higher.
        assert!(now.iter().all(|(_, one)| one.a.z < -10.0 && one.a.z > -70.0 && one.a.y > 20.0));
        assert_eq!(after(LASTS + 0.1).show(eye, Vec2::ZERO).count(), 0);
    }

    #[test]
    fn a_crowd_makes_little_more_smoke_than_a_few() {
        let mut fumes = Fumes::default();
        for tick in 0..360 {
            fumes.pass(100.0 + f64::from(tick) / 60.0);
            (0..128).for_each(|id| fumes.rise(id, &jet(), 30.0, 128));
        }
        let ids = fumes.next.len();
        assert_eq!(ids, 128);
        assert!((256..=MOST).contains(&fumes.puffs.len()), "{}", fumes.puffs.len());
    }

    #[test]
    fn nobody_flies_blind() {
        let fumes = after(0.5);
        let (_, one) = fumes.show(Vec3::ZERO, Vec2::ZERO).next().unwrap();
        let inside = fumes.show(one.a.truncate(), Vec2::ZERO);
        assert!(inside.filter(|(far, _)| *far < 0.4 * one.a.w).all(|(_, near)| near.b.x < 0.004));
    }

    #[test]
    fn a_leap_in_time_leaves_no_smoke() {
        let mut fumes = after(0.5);
        fumes.pass(5.0);
        assert_eq!(fumes.show(Vec3::ZERO, Vec2::ZERO).count(), 0);
    }
}
