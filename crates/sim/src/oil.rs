//! What some kilograms of burning oil do, by the laws that engineers use for tanks of fuel that burst.
//!
//! - **Size and time:** a cloud of flames grows with the cube root of time, because hot gas comes out of it at an even
//!   rate. After a third of its time it is as large as it gets, and then it cools down. This is the model of Martinsen and
//!   Marx, as in Guelzim and others, "Use of Statistical Tools for Comparison between Different Analytical and
//!   Semi-Empirical Models of the Bleve Fireball", 2023.
//! - **Heat:** a part of the energy leaves as light, and thins out with the square of the distance.
//! - **Flight:** the air brakes a ball with the square of its speed. A large one has more weight behind each square metre,
//!   so it keeps its speed for longer.

use std::f32::consts::PI;

use dragon_core::glam::Vec3;

/// Kilograms in a ball of size 1. All that is drawn and heard of one is made for that, and grows with its size.
pub const WHOLE: f32 = 8.0; // fixed: all pictures and sounds are made for that
/// Kilojoules in a kilogram of oil or fat, and the share of them that leaves the flames as light and heat rays.
const ENERGY: f32 = 40_000.0; // fixed: a law of nature
const SHINES: f32 = 0.3; // fixed: measured in burning tanks
/// Kilograms of a cubic metre of oil and of air, and how much air a ball pushes aside, compared with a flat plate.
const OIL: f32 = 900.0; // fixed: a law of nature
const AIR: f32 = 1.2; // fixed: a law of nature
const BLUNT: f32 = 0.47; // fixed: measured for balls
/// Metres per second that everything falls faster in each second.
pub const FALLS: f32 = 9.81; // fixed: a law of nature

/// How large a ball of so many kilograms is, compared with one of [`WHOLE`].
pub fn size(kilograms: f32) -> f32 {
    (kilograms / WHOLE).cbrt()
}

// fixed: from the model of Martinsen and Marx
/// Metres from the middle of its flames to their edge when it bursts, once they are as large as they get.
pub fn flames(kilograms: f32) -> f32 {
    2.9 * kilograms.cbrt()
}

// fixed: from the model of Martinsen and Marx
/// Seconds that these flames last.
pub fn lasts(kilograms: f32) -> f32 {
    0.9 * kilograms.powf(0.25)
}

// fixed: the surface of a ball
/// Kilojoules that each square metre gets which faces them so many metres from their middle. Inside of them it doesn't get
/// hotter.
pub fn heat(kilograms: f32, far: f32) -> f32 {
    SHINES * ENERGY * kilograms / (4.0 * PI * far.max(flames(kilograms)).powi(2))
}

// fixed: the surface of a ball
/// Metres from their middle at which a square metre gets that many kilojoules.
pub fn reach(kilograms: f32, heat: f32) -> f32 {
    (SHINES * ENERGY * kilograms / (4.0 * PI * heat.max(1e-3))).sqrt()
}

// fixed: the volume and the drag of a ball
/// The share of its speed that a ball loses on each metre.
fn brakes(kilograms: f32) -> f32 {
    let radius = (3.0 * kilograms / (4.0 * PI * OIL)).cbrt();
    0.5 * AIR * BLUNT * PI * radius * radius / kilograms
}

/// The speed of a ball after some seconds.
pub fn flies(kilograms: f32, velocity: Vec3, dt: f32) -> Vec3 {
    velocity / (1.0 + brakes(kilograms) * velocity.length() * dt) - Vec3::Y * (FALLS * dt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ball_does_what_the_laws_say() {
        // Eight kilograms: flames of 11.6 m that last 1.5 s.
        assert!((flames(8.0) - 5.8).abs() < 0.01 && (lasts(8.0) - 1.51).abs() < 0.01 && size(8.0) == 1.0);
        assert!((size(1.0) - 0.5).abs() < 1e-6);
        // All the heat that leaves goes through each ball around them. Twice as far away it is a quarter.
        let edge = heat(8.0, 5.8);
        assert!((edge * 4.0 * PI * 5.8 * 5.8 - 0.3 * 8.0 * 40_000.0).abs() < 10.0 && heat(8.0, 0.0) == edge);
        assert!((heat(8.0, 11.6) - 0.25 * edge).abs() < 0.01);
        for kilojoules in [30.0, 90.0, 200.0] {
            assert!((heat(8.0, reach(8.0, kilojoules)) - kilojoules).abs() < 0.1);
        }
        println!("{edge:.0} kJ/m² at the edge, and it loses {:.5} of its speed on each metre", brakes(8.0));
    }

    #[test]
    fn large_ones_keep_their_speed_and_all_of_them_fall() {
        let after = |kilograms: f32| {
            (0..120).fold((Vec3::ZERO, Vec3::X * 60.0), |(at, speed), _| {
                let speed = flies(kilograms, speed, 1.0 / 60.0);
                (at + speed / 60.0, speed)
            })
        };
        let ([small, large], free) = ([after(0.5), after(8.0)], 0.5 * FALLS * 4.0);
        println!("after 2 s: {small:?} {large:?}");
        assert!(small.0.x < large.0.x - 5.0 && large.0.x < 119.0 && large.0.x > 100.0);
        assert!((-large.0.y - free).abs() < 1.5 && (-small.0.y - free).abs() < 3.0);
    }
}
