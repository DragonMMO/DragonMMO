//! Threads of mist that hang in the air behind the tips of wings, where these tear at it.
//!
//! Whoever draws a picture says in each one where a tip is and how hard the air tears there. A thread is all of these places
//! one after the other, with a smooth line between them. What happens to it after that follows from its age, see
//! `trails.wgsl`.

use std::collections::HashMap;

use glam::{DVec3, Vec3};

/// The most places at once. The nearest threads count.
const MOST: usize = 8192;
/// Seconds after which nothing is left of a place. The same number is in the shader.
const GONE: f64 = 1.3;
/// Metres from which nobody sees them.
const FAR: f64 = 500.0;
/// Between two pictures, a line has a place at least after so many of its widths, but never more than so many.
const APART: f32 = 1.6;
const PARTS: usize = 6;

/// Where a tip was in one picture.
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: DVec3,
    time: f64,
    /// How much mist there is, from 0 to 1, and how many metres it is wide.
    much: f32,
    wide: f32,
}

#[derive(Clone, Debug)]
struct Thread {
    number: u32,
    spots: Vec<Spot>,
    /// Metres that it was long before the first one of them.
    long: f32,
}

/// All threads in the air. See [`crate::Renderer::trails`].
#[derive(Clone, Debug, Default)]
pub struct Trails {
    all: Vec<Thread>,
    /// Which thread each tip of an animal is spinning right now.
    spins: HashMap<(u64, u8), u32>,
    count: u32,
}

/// As `trails.wgsl` reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Packed {
    at: Vec3,
    age: f32,
    wide: f32,
    much: f32,
    /// Metres from the beginning of the thread.
    along: f32,
    thread: u32,
}

pub(crate) const BYTES: u64 = (size_of::<Packed>() * (MOST + 1)) as u64;

impl Trails {
    /// A tip of an animal is there in this picture. `much` says how hard the air tears at it, from 0 to 1, and `wide` how many
    /// metres the thread is wide.
    pub fn leave(&mut self, of: (u64, u8), at: DVec3, much: f32, wide: f32, time: f64) {
        let spot = Spot { at, time, much, wide };
        let spins = self.spins.get(&of).and_then(|number| self.all.iter_mut().find(|thread| thread.number == *number));
        match spins {
            Some(thread) => {
                if thread.spots.last().is_some_and(|last| time > last.time) {
                    thread.spots.push(spot);
                }
                if much <= 0.0 {
                    self.spins.remove(&of);
                }
            }
            None if much > 0.0 => {
                self.count = self.count.wrapping_add(1);
                self.spins.insert(of, self.count);
                self.all.push(Thread { number: self.count, spots: vec![spot], long: 0.0 });
            }
            None => {}
        }
    }

    /// Whether some tip of an animal still spins a thread. Someone has to say when that ends.
    pub fn spins(&self, id: u64) -> bool {
        self.spins.keys().any(|of| of.0 == id)
    }

    /// Forgets what is over. Time can also go back, when someone loads a save.
    pub fn pass(&mut self, time: f64) {
        for thread in &mut self.all {
            let over = |spot: &Spot| !(-0.1..GONE).contains(&(time - spot.time));
            let gone = thread.spots.iter().take_while(|spot| over(spot)).count();
            thread.long += thread.spots.windows(2).take(gone).map(|two| two[0].at.distance(two[1].at) as f32).sum::<f32>();
            thread.spots.drain(..gone);
        }
        self.all.retain(|thread| !thread.spots.is_empty());
        self.spins.retain(|_, number| self.all.iter().any(|thread| thread.number == *number));
    }

    pub(crate) fn packed(&self, eye: DVec3, time: f64) -> Vec<Packed> {
        let far = |thread: &Thread| thread.spots.iter().map(|spot| spot.at.distance(eye)).fold(f64::MAX, f64::min);
        let mut near: Vec<_> = self.all.iter().map(|thread| (far(thread), thread)).filter(|(far, _)| *far < FAR).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut threads = Vec::new();
        let mut room = MOST;
        for (_, thread) in near {
            let packed = thread.packed(eye, time);
            if packed.len() > room {
                break;
            }
            room -= packed.len();
            threads.push(packed);
        }
        // The nearest ones last, over the others. After them comes a place of no thread, or the shader would go on with what is
        // left of the last picture.
        let end = Packed { at: Vec3::ZERO, age: 0.0, wide: 0.0, much: 0.0, along: 0.0, thread: 0 };
        let some = !threads.is_empty();
        threads.into_iter().rev().flatten().chain(some.then_some(end)).collect()
    }
}

impl Thread {
    /// Places on a smooth line through all spots.
    fn packed(&self, eye: DVec3, time: f64) -> Vec<Packed> {
        let mut all = Vec::with_capacity(3 * self.spots.len());
        let mut along = self.long;
        let local = |i: usize| (self.spots[i].at - eye).as_vec3();
        let last = self.spots.len() - 1;
        for i in 0..last {
            let (a, b) = (self.spots[i], self.spots[i + 1]);
            let (p, q) = (local(i), local(i + 1));
            let (before, after) = (local(i.saturating_sub(1)), local((i + 2).min(last)));
            let far = p.distance(q);
            let parts = ((far / (APART * a.wide.max(0.01))).ceil() as usize).clamp(1, PARTS);
            for part in 0..parts {
                let t = part as f32 / parts as f32;
                let (t2, t3) = (t * t, t * t * t);
                let at = 0.5
                    * (2.0 * p
                        + (q - before) * t
                        + (2.0 * before - 5.0 * p + 4.0 * q - after) * t2
                        + (3.0 * p - before - 3.0 * q + after) * t3);
                let mix = |a: f32, b: f32| a + (b - a) * t;
                let when = a.time + (b.time - a.time) * f64::from(t);
                all.push(Packed {
                    at,
                    age: (time - when) as f32,
                    wide: mix(a.wide, b.wide),
                    much: mix(a.much, b.much),
                    along: along + far * t,
                    thread: self.number,
                });
            }
            along += far;
        }
        let Spot { time: when, much, wide, .. } = self.spots[last];
        all.push(Packed { at: local(last), age: (time - when) as f32, wide, much, along, thread: self.number });
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIP: (u64, u8) = (7, 0);

    #[test]
    fn a_thread_is_smooth_and_as_long_as_the_way_of_the_tip() {
        let mut trails = Trails::default();
        // A tip that goes around in a circle of 5 m, at 40 m/s and 60 pictures per second.
        let at = |i: i32| {
            let turn = f64::from(i) / 60.0 * 8.0;
            DVec3::new(1e5 + 5.0 * turn.cos(), 5.0 * turn.sin(), 0.0)
        };
        for i in 0..31 {
            trails.leave(TIP, at(i), if i == 30 { 0.0 } else { 1.0 }, 0.15, f64::from(i) / 60.0);
        }
        assert!(!trails.spins(TIP.0) && trails.spins.is_empty(), "it is over");
        let mut all = trails.packed(DVec3::X * 1e5, 0.5);
        assert_eq!(all.pop().map(|end| end.thread), Some(0));
        // Three places for each of its 30 steps of 67 cm, and the end.
        assert!(all.len() == 91 && all[0].age > 0.49 && all[all.len() - 1].age < 1e-5, "{}", all.len());
        assert!(all.iter().all(|place| (place.at.length() - 5.0).abs() < 0.03), "it stays on the circle");
        assert!((all[all.len() - 1].along - 20.0).abs() < 0.2, "{}", all[all.len() - 1].along);

        // It gets shorter from its beginning, and nothing of it jumps.
        let place = |all: &[Packed]| all.iter().find(|place| place.along > 15.0).map(|place| place.at).unwrap();
        let before = place(&trails.packed(DVec3::X * 1e5, 1.4));
        trails.pass(1.5);
        let mut all = trails.packed(DVec3::X * 1e5, 1.5);
        all.pop();
        assert!(all[0].along > 7.0 && all.len() < 130, "{} {}", all[0].along, all.len());
        assert!(place(&all).distance(before) < 1e-3);
        trails.pass(9.0);
        assert!(trails.all.is_empty() && trails.packed(DVec3::ZERO, 9.0).is_empty());
    }

    #[test]
    fn there_is_only_room_for_the_nearest() {
        let mut trails = Trails::default();
        for i in 0..70 {
            for id in 0..200u64 {
                let at = DVec3::new(id as f64 * 2.0, f64::from(i), 0.0);
                trails.leave((id, 0), at, 1.0, 0.2, f64::from(i) / 60.0);
            }
        }
        let mut all = trails.packed(DVec3::ZERO, 1.17);
        all.pop();
        assert!(all.len() <= MOST && all.len() > MOST / 2, "{}", all.len());
        assert!(all[all.len() - 1].at.x == 0.0, "the nearest is the last one");
        // Someone loads an older save.
        trails.pass(0.2);
        trails.pass(-5.0);
        assert!(trails.all.is_empty() && !trails.spins(3));
        trails.leave(TIP, DVec3::ZERO, 0.0, 0.2, 0.0);
        assert!(trails.all.is_empty(), "calm air leaves nothing");
    }
}
