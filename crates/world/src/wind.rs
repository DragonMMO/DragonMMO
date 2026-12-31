//! The weather and the sun. The wind moves clouds, waves, trees and grass, and nothing else: dragons fly
//! as in still air.

use defs::Weather;
use glam::{Vec2, Vec3};

/// Metres per second towards the east and the south.
pub fn blowing(weather: &Weather) -> Vec2 {
    let (s, c) = weather.wind_from.to_radians().sin_cos();
    Vec2::new(-s, c) * weather.wind_speed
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
        let weather = Weather {
            wind_speed: 8.0,
            wind_from: 270.0,
            cloud_base: 1100.0,
            cloud_cover: 0.3,
            haze: 1.0,
            begins_at_hour: 10.0,
            day_minutes: 30.0,
        };
        let blowing = blowing(&weather);
        assert!((blowing - Vec2::new(8.0, 0.0)).length() < 1e-4, "{blowing}");
    }
}
