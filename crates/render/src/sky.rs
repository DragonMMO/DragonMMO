//! Where sun and moon stand, and how much of their light gets through the air. The same air is in
//! `sky.wgsl`.

use glam::Vec3;
use world::wind::sun;

const PLANET: f32 = 6360.0;
const TOP: f32 = 6460.0;
const SUN: Vec3 = Vec3::new(20.0, 19.4, 18.6);
const MOON: Vec3 = Vec3::new(0.030, 0.036, 0.046);

/// The moon follows the sun half a day later, a little beside its way.
pub fn moon(hour: f32) -> Vec3 {
    let p = sun((hour + 12.6) % 24.0);
    Vec3::new(p.x, p.y + 0.12, p.z).normalize()
}

/// Share of the light that gets from above the air to a height in metres.
pub fn transmittance(way: Vec3, height: f32, haze: f32) -> Vec3 {
    let r = PLANET + height.max(1.0) / 1000.0;
    let up = way.y;
    let ground = r * r * (up * up - 1.0) + PLANET * PLANET;
    if up < 0.0 && ground >= 0.0 {
        return Vec3::ZERO;
    }
    let far = -r * up + (r * r * (up * up - 1.0) + TOP * TOP).sqrt();
    let steps = 60;
    let mut lost = Vec3::ZERO;
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32 * far;
        let h = (r * r + t * t + 2.0 * r * up * t).sqrt() - PLANET;
        lost += Vec3::new(5.802e-3, 13.558e-3, 33.1e-3) * (-h / 8.0).exp()
            + (3.996e-3 + 4.4e-4) * haze * (-h / 1.2).exp()
            + Vec3::new(0.650e-3, 1.881e-3, 0.085e-3) * (1.0 - (h - 25.0).abs() / 15.0).max(0.0);
    }
    (-lost * far / steps as f32).exp()
}

/// The way to the brighter one of sun and moon, and its light at a height.
pub fn light(hour: f32, height: f32, haze: f32) -> (Vec3, Vec3) {
    let (to_sun, to_moon) = (sun(hour), moon(hour));
    // The sun is as wide as half a degree, so it doesn't go out at once.
    let risen = |way: Vec3| dragon_core::smoothstep(-0.006, 0.012, way.y);
    let from_sun = SUN * transmittance(to_sun.with_y(to_sun.y.max(0.004)).normalize(), height, haze) * risen(to_sun);
    let from_moon = MOON * transmittance(to_moon.with_y(to_moon.y.max(0.004)).normalize(), height, haze) * risen(to_moon);
    if from_sun.max_element() >= from_moon.max_element() { (to_sun, from_sun) } else { (to_moon, from_moon) }
}

/// Mist over the ground, per kilometre. It forms in the cool of the night and is gone at noon.
pub fn mist(hour: f32) -> f32 {
    let morning = dragon_core::smoothstep(3.0, 6.5, hour) * dragon_core::smoothstep(11.0, 7.5, hour);
    let evening = dragon_core::smoothstep(19.0, 23.0, hour) + dragon_core::smoothstep(4.0, 2.0, hour);
    0.05 + 0.9 * morning + 0.5 * evening.min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_sun_is_dim_and_red() {
        let high = transmittance(Vec3::Y, 0.0, 1.0);
        let low = transmittance(Vec3::new(1.0, 0.05, 0.0).normalize(), 0.0, 1.0);
        assert!(high.min_element() > 0.6 && low.max_element() < high.min_element());
        assert!(low.x > 2.0 * low.z);
        assert_eq!(transmittance(Vec3::new(1.0, -0.2, 0.0).normalize(), 0.0, 1.0), Vec3::ZERO);
    }

    #[test]
    fn there_is_always_some_light() {
        for i in 0..240 {
            let (way, light) = light(i as f32 / 10.0, 10.0, 1.5);
            assert!(way.y > -0.02 || light.max_element() < 0.05);
        }
    }
}
