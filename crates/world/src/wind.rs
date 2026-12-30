//! The weather and the sun. The wind moves clouds, waves, trees and grass, and nothing else: dragons fly
//! as in still air.

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// The numbers in `assets/data/weather.ron`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    /// Metres per second, 10 m above open ground.
    pub wind: f32,
    /// Where it comes from, in degrees: 0 is north, 90 east.
    pub from: f32,
    /// Where clouds begin, in metres.
    pub cloud_base: f32,
    /// Share of the sky that has clouds, from 0 to 1.
    pub cloud_cover: f32,
    /// How thick the haze is, where 1 is clear air.
    pub haze: f32,
    /// The hour at which the world begins.
    pub hour: f32,
    /// Real minutes in a day of the game.
    pub day_minutes: f32,
}

impl Weather {
    /// Metres per second towards the east and the south.
    pub fn blowing(&self) -> Vec2 {
        let (s, c) = self.from.to_radians().sin_cos();
        Vec2::new(-s, c) * self.wind
    }
}

/// Points to the sun at an hour from 0 to 24, in late spring at 45° north.
pub fn sun(hour: f32) -> Vec3 {
    let (latitude, tilt) = (45f32.to_radians(), 18f32.to_radians());
    let turn = (hour - 12.0) / 12.0 * std::f32::consts::PI;
    let (sin_lat, cos_lat) = latitude.sin_cos();
    let (sin_tilt, cos_tilt) = tilt.sin_cos();
    let up = sin_lat * sin_tilt + cos_lat * cos_tilt * turn.cos();
    let east = -cos_tilt * turn.sin();
    let north = cos_lat * sin_tilt - sin_lat * cos_tilt * turn.cos();
    Vec3::new(east, up, -north).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_rises_in_the_east_and_is_highest_at_noon() {
        assert!(sun(6.0).x > 0.5 && sun(18.0).x < -0.5);
        assert!(sun(12.0).z > 0.0, "it stands in the south");
        assert!((sun(12.0).y - 63f32.to_radians().sin()).abs() < 1e-3);
        assert!(sun(0.0).y < 0.0);
    }

    #[test]
    fn a_west_wind_blows_east() {
        let weather = Weather { wind: 8.0, from: 270.0, cloud_base: 1100.0, cloud_cover: 0.3, haze: 1.0, hour: 10.0, day_minutes: 30.0 };
        let blowing = weather.blowing();
        assert!((blowing - Vec2::new(8.0, 0.0)).length() < 1e-4, "{blowing}");
    }
}
