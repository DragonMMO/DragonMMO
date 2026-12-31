//! Rings that run over calm water from where something touches it, such as the lips of a dragon that drinks or the
//! nose of a trout.
//!
//! Whoever draws a picture says in each one what touches the water. The rest follows from the time since then:
//! the first ring runs away from there, more follow as long as it goes on, and after that the middle gets calm.

use dragon_core::smoothstep;
use glam::{DVec3, Vec4};

/// The most rings at once. The nearest ones count.
const MOST: usize = 16;
/// Seconds without a touch after which it is over, and after which nothing is left of it.
const OVER: f64 = 0.12;
const GONE: f64 = 3.5;
/// Metres from which nobody sees them.
const FAR: f64 = 180.0;

/// Metres per second. Longer waves are faster.
fn speed(wide: f32) -> f32 {
    1.25 * wide.sqrt()
}

/// The rings around one place.
#[derive(Clone, Copy, Debug)]
struct Ring {
    who: u64,
    at: DVec3,
    /// Metres from one wave to the next, and how steep they are.
    wide: f32,
    steep: f32,
    /// When it began, and when something last touched the water there. After a splash the water goes on by itself,
    /// so that is a little later.
    from: f64,
    last: f64,
}

/// Everything that moves the water. See [`crate::Renderer::rings`].
#[derive(Clone, Debug, Default)]
pub struct Rings(Vec<Ring>);

impl Rings {
    /// Something touches the water in this moment. `size` is about how many metres it is wide, and `strong` is 1
    /// for the lips of a dragon.
    pub fn touch(&mut self, who: u64, at: DVec3, size: f32, strong: f32, time: f64) {
        let (wide, steep) = (0.9 * size, 0.42 * strong);
        let same =
            |ring: &&mut Ring| ring.who == who && (0.0..OVER).contains(&(time - ring.last)) && ring.at.distance(at) < f64::from(2.0 * size);
        match self.0.iter_mut().find(same) {
            Some(ring) => (ring.last, ring.at) = (time, ring.at.lerp(at, 0.05)),
            None => self.0.push(Ring { who, at, wide, steep, from: time, last: time }),
        }
    }

    /// Something breaks the surface for a moment. That is enough for a few waves, however short it is.
    pub fn splash(&mut self, who: u64, at: DVec3, size: f32, strong: f32, time: f64) {
        let (wide, steep) = (0.9 * size, 0.42 * strong);
        let last = time + f64::from(2.4 * wide / speed(wide));
        let same = |ring: &&mut Ring| ring.who == who && time < ring.last && ring.at.distance(at) < f64::from(2.0 * size);
        match self.0.iter_mut().find(same) {
            Some(ring) => (ring.last, ring.steep) = (last, ring.steep.max(steep)),
            None => self.0.push(Ring { who, at, wide, steep, from: time, last }),
        }
    }

    /// Forgets what is long over. Time can also go back, when someone loads a save.
    pub fn pass(&mut self, time: f64) {
        self.0.retain(|ring| time >= ring.from && time - ring.last < GONE);
    }

    /// As `rings.wgsl` reads them.
    pub(crate) fn packed(&self, eye: DVec3, time: f64) -> Vec<Vec4> {
        let mut near: Vec<_> = self.0.iter().filter(|ring| ring.at.distance(eye) < FAR).collect();
        near.sort_by(|a, b| a.at.distance_squared(eye).total_cmp(&b.at.distance_squared(eye)));
        near.truncate(MOST);
        let mut all = vec![Vec4::new(near.len() as f32, 0.0, 0.0, 0.0)];
        for ring in near {
            let [since, over] = [time - ring.from, (time - ring.last - OVER).max(0.0)].map(|t| t as f32);
            let left = smoothstep((GONE - OVER) as f32, 0.6, over) * smoothstep(FAR as f32, 0.6 * FAR as f32, ring.at.distance(eye) as f32);
            all.push(Vec4::new(ring.at.x as f32, ring.at.z as f32, ring.wide, ring.steep * left));
            all.push(Vec4::new(since, over, speed(ring.wide), 0.0));
        }
        all
    }
}

/// The bytes that they take at most.
pub(crate) const BYTES: u64 = 16 * (1 + 2 * MOST as u64);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_splash_makes_a_few_waves() {
        let mut rings = Rings::default();
        rings.splash(7, DVec3::ZERO, 0.2, 1.0, 1.0);
        rings.splash(7, DVec3::X * 0.1, 0.2, 1.0, 1.05);
        assert_eq!(rings.0.len(), 1, "it is still the same one");
        // It falls back into the water somewhere else.
        rings.splash(7, DVec3::X, 0.2, 1.0, 1.5);
        assert_eq!(rings.0.len(), 2);
        rings.pass(2.0);
        let now = rings.packed(DVec3::ZERO, 2.0);
        let (wide, since, over, speed) = (now[1].z, now[2].x, now[2].y, now[2].z);
        assert!((since - over) * speed > 2.0 * wide, "its waves are too short to see");
        rings.pass(0.9);
        assert!(rings.0.is_empty(), "nothing is left after an older save");
    }

    #[test]
    fn a_touch_goes_on_and_ends_and_the_nearest_count() {
        let mut rings = Rings::default();
        let at = |i: f64| DVec3::new(10.0 * i, 0.0, 0.0);
        for tick in 0..60 {
            rings.pass(f64::from(tick) / 60.0);
            rings.touch(1, at(0.0), 0.3, 1.0, f64::from(tick) / 60.0);
        }
        let now = rings.packed(DVec3::ZERO, 1.0);
        assert_eq!((now.len(), now[0].x, now[2].y), (3, 1.0, 0.0));
        assert!((now[2].x - 1.0).abs() < 1e-3);
        // It comes back later at another place.
        rings.touch(1, at(0.1), 0.3, 1.0, 2.0);
        assert_eq!(rings.packed(DVec3::ZERO, 2.0)[0].x, 2.0);
        rings.pass(5.0);
        assert_eq!(rings.packed(DVec3::ZERO, 5.0)[0].x, 1.0);
        rings.pass(0.5);
        assert!(rings.0.is_empty());
        for i in 0..40 {
            rings.touch(i, at(i as f64), 0.3, 1.0, 1.0);
        }
        let many = rings.packed(DVec3::ZERO, 1.0);
        assert_eq!((many.len() as u64 * 16, many[1].x), (BYTES - 16 * 2 * (MOST as u64 - many[0].x as u64), 0.0));
        assert!(many.iter().all(|v| v.is_finite()));
    }
}
