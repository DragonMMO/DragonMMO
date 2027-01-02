//! Dust, clods, chips of stone, leaves and spray that fly up where something hits the land, and air that wings push away.
//!
//! Only the place and the time of each burst are kept. Where all its parts are follows from that, see `dust.wgsl`.

use glam::{DVec3, Vec3};

/// The most bursts at once. The latest ones count.
const MOST: usize = 160;
/// The parts of each one. The same number is in the shader.
pub(crate) const EACH: u32 = 64;
/// Seconds after which nothing is left of one.
const GONE: f64 = 5.0;
/// Metres from which nobody sees them.
const FAR: f64 = 900.0;

/// What flies up. The numbers are those in the shader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuff {
    Earth = 0,
    Sand = 1,
    Stone = 2,
    Leaves = 3,
    Water = 4,
    /// Scales that claws tear off, with only a little dust.
    Scales = 5,
    /// Air that something pushes away, with a little mist in it.
    Air = 6,
}

#[derive(Clone, Copy, Debug)]
pub struct Burst {
    pub at: DVec3,
    /// Out of what was hit, and the metres per second along that.
    pub out: Vec3,
    pub along: Vec3,
    /// Metres, about as wide as what hit it.
    pub wide: f32,
    /// From 0 to 1.
    pub strong: f32,
    pub stuff: Stuff,
    /// Whether only wind moves it. That spreads over the ground, and takes along what is light.
    pub blown: bool,
}

/// Everything that flies through the air right now. See [`crate::Renderer::dust`].
#[derive(Clone, Debug, Default)]
pub struct Dust {
    all: Vec<(f64, u32, Burst)>,
    count: u32,
}

/// As `dust.wgsl` reads it.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Packed {
    at: Vec3,
    age: f32,
    out: Vec3,
    wide: f32,
    along: Vec3,
    strong: f32,
    seed: u32,
    stuff: u32,
    blown: u32,
    free: f32,
}

pub(crate) const BYTES: u64 = (size_of::<Packed>() * MOST) as u64;

impl Dust {
    pub fn burst(&mut self, burst: Burst, time: f64) {
        self.count = self.count.wrapping_add(1);
        self.all.push((time, self.count, burst));
        if self.all.len() > MOST {
            self.all.remove(0);
        }
    }

    /// Forgets what is over. Time can also go back, when someone loads a save.
    pub fn pass(&mut self, time: f64) {
        self.all.retain(|(from, ..)| (-0.1..GONE).contains(&(time - from)));
    }

    pub(crate) fn packed(&self, eye: DVec3, time: f64) -> Vec<Packed> {
        let near = self.all.iter().filter(|(from, _, burst)| time >= *from && burst.at.distance(eye) < FAR);
        let pack = |(from, seed, burst): &(f64, u32, Burst)| Packed {
            at: (burst.at - eye).as_vec3(),
            age: (time - from) as f32,
            out: burst.out.normalize_or(Vec3::Y),
            wide: burst.wide,
            along: burst.along,
            strong: burst.strong.clamp(0.0, 1.0),
            seed: *seed,
            stuff: burst.stuff as u32,
            blown: burst.blown.into(),
            free: 0.0,
        };
        // The nearest ones last, over the others.
        let mut all: Vec<_> = near.map(pack).collect();
        all.sort_by(|a, b| b.at.length_squared().total_cmp(&a.at.length_squared()));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bursts_pass_and_the_latest_count() {
        let burst =
            |x: f64| Burst { at: DVec3::X * x, out: Vec3::Y, along: Vec3::X, wide: 2.0, strong: 0.5, stuff: Stuff::Earth, blown: false };
        let mut dust = Dust::default();
        for i in 0..200 {
            dust.burst(burst(f64::from(i)), 1.0);
        }
        let all = dust.packed(DVec3::ZERO, 1.5);
        assert_eq!((all.len(), all[0].at.x, all[159].at.x), (MOST, 199.0, 40.0), "the nearest is the last one");
        assert!(all.iter().all(|one| one.age == 0.5));
        assert!(dust.packed(DVec3::Y * 5000.0, 1.5).is_empty());
        dust.pass(7.0);
        assert!(dust.all.is_empty());
        dust.burst(burst(0.0), 9.0);
        dust.pass(3.0);
        assert!(dust.all.is_empty(), "nothing is left after an older save");
    }
}
