//! What air does to wings and bodies.

use dragon_core::glam::Vec3A;
use dragon_core::smoothstep;

use crate::anatomy::{AIR, Tube};

/// How much lift an unbent, flat skin already has, as an angle: the wind blows skins into a curve.
const CURVE: f32 = 0.075;
/// Share of the suction at the front edge that a round edge, as thick as an arm, keeps.
const SUCTION: f32 = 0.94;
/// Drag of a wing that slides through the air edge on.
const SKIN: f32 = 0.011;
const TAU: f32 = std::f32::consts::TAU;

/// How much of the flow would follow the wing if it had time: 1 is all, and 0 is a stall.
/// `slope` is the sine of the angle between the wing and the flow.
fn following(slope: f32, ahead: f32) -> f32 {
    if ahead <= 0.0 { 0.0 } else { 1.0 - smoothstep(0.24, 0.52, slope.abs()) }
}

/// A piece of wing in moving air.
#[derive(Clone, Copy, Debug)]
pub struct Blown {
    pub force: Vec3A,
    /// Where along its depth it pushes, from 0 at the front edge.
    pub at: f32,
    /// How fast the push grows with the speed across the wing, in newtons for each metre per second.
    pub grip: f32,
}

/// The push of a piece of wing. `attached` is how much of the flow follows it, and lags behind.
pub fn blow(flow: Vec3A, chord: Vec3A, up: Vec3A, area: f32, depth: f32, attached: &mut f32, dt: f32) -> Blown {
    let (along, across) = (flow.dot(chord), flow.dot(up));
    let fast = (along * along + across * across).sqrt().max(0.01);
    let (cos, sin) = (along / fast, across / fast);
    let slope = sin + cos.max(0.0) * CURVE;
    let aim = following(slope, cos);
    // The flow needs a few depths of the wing to break away, and longer to come back. That is why
    // a quick stroke gives more lift than a slow one.
    let rate = fast / depth / if aim < *attached { 3.0 } else { 5.0 };
    *attached += (aim - *attached) * (1.0 - (-rate * dt).exp());
    let much = (1.0 + attached.max(0.0).sqrt()) * 0.5;
    let much = much * much;
    let normal = TAU * much * slope * (1.0 - 0.18 * (1.0 - *attached) * slope.abs());
    // The front edge sucks forward as hard as the push leans back, less what its edge loses.
    // Without any loss, a wing that is not stalled would have no drag but that of its skin.
    let lean = slope * sin;
    let suction = if cos > 0.0 { TAU * *attached * lean * if lean > 0.0 { SUCTION } else { 1.0 } } else { 0.0 };
    let pressure = 0.5 * AIR * fast * fast * area;
    let skin = SKIN + 0.03 * (1.0 - *attached);
    let force = (up * normal - chord * suction) * pressure + (chord * along + up * across) * (skin * 0.5 * AIR * fast * area);
    Blown { force, at: 0.25 + 0.20 * (1.0 - *attached), grip: 0.5 * AIR * fast * area * TAU * much }
}

/// The push on a round part of the body.
pub fn drag(flow: Vec3A, tube: &Tube, along: Vec3A) -> Vec3A {
    let straight = flow.dot(along);
    let side = flow - along * straight;
    let (wide, skin) = (2.0 * tube.radius * tube.length * 1.1, TAU * tube.radius * tube.length * 0.006);
    (side * (side.length() * wide) + along * (straight * straight.abs() * skin)) * (0.5 * AIR)
}

/// A blunt thing that is the same from every side. `area` already holds how blunt it is.
pub fn blunt(flow: Vec3A, area: f32) -> Vec3A {
    flow * (flow.length() * 0.5 * AIR * area)
}

/// The air that wings push away, which they then fly through. It gives long wings their advantage,
/// and makes hovering costly. `lift` is the push of the air on both wings, and `free` the flow far
/// from them. Close to the ground the air can't get away, and `above` spans from it helps.
pub fn wash(wash: Vec3A, lift: Vec3A, free: Vec3A, span: f32, above: f32, dt: f32) -> Vec3A {
    let half = span * 0.5;
    let through = (free + wash).length().max((lift.length() / (AIR * 2.0 * half * half * 3.1)).sqrt()).max(0.5);
    let near = (16.0 * above.max(0.02)).powi(2);
    let aim = -lift / (2.0 * AIR * std::f32::consts::PI * half * half * 0.98 * through) * (near / (1.0 + near));
    // It takes the time of flying about a third of a span until the new flow is there.
    wash + (aim - wash) * (1.0 - (-dt * through / (0.6 * half)).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lift and drag for each pressure and area, after the flow has settled.
    fn wing(angle: f32) -> (f32, f32) {
        let (s, c) = angle.to_radians().sin_cos();
        let flow = Vec3A::new(0.0, s, c) * 20.0;
        let mut attached = 1.0;
        let mut force = Vec3A::ZERO;
        for _ in 0..4000 {
            force = blow(flow, Vec3A::Z, Vec3A::Y, 1.0, 1.0, &mut attached, 0.005).force;
        }
        let pressure = 0.5 * AIR * 400.0;
        let ahead = flow / 20.0;
        (force.dot(Vec3A::new(0.0, c, -s)) / pressure, force.dot(ahead) / pressure)
    }

    #[test]
    fn a_wing_lifts_until_it_stalls() {
        let (some, little) = wing(4.0);
        assert!((0.7..1.1).contains(&some) && little < 0.05, "{some} {little}");
        let best = (0..45).map(|angle| wing(angle as f32).0).fold(0.0, f32::max);
        assert!((1.4..2.0).contains(&best), "most lift {best}");
        // Past the stall there is less lift and a lot of drag, and flat against the wind only drag.
        let (deep, brakes) = wing(40.0);
        assert!(deep < best * 0.85 && brakes > 0.6, "{deep} {brakes}");
        let (none, flat) = wing(90.0);
        assert!(none.abs() < 0.1 && (1.0..2.0).contains(&flat), "{none} {flat}");
    }

    #[test]
    fn a_wing_never_pulls_itself_along() {
        for angle in -20..90 {
            let (_, drag) = wing(angle as f32);
            assert!(drag > 0.010, "{angle} {drag}");
        }
    }

    #[test]
    fn a_quick_stroke_keeps_its_lift_for_a_moment() {
        let (s, c) = 30f32.to_radians().sin_cos();
        let mut attached = 1.0;
        let lift = |attached: &mut f32| blow(Vec3A::new(0.0, s, c) * 20.0, Vec3A::Z, Vec3A::Y, 1.0, 1.0, attached, 0.005).force.y;
        let first = lift(&mut attached);
        for _ in 0..400 {
            lift(&mut attached);
        }
        assert!(first > lift(&mut attached) * 1.4);
    }

    #[test]
    fn hovering_moves_the_air_that_momentum_demands() {
        let mut flow = Vec3A::ZERO;
        let lift = Vec3A::Y * 9810.0;
        for _ in 0..4000 {
            flow = wash(flow, lift, Vec3A::ZERO, 15.0, 100.0, 0.005);
        }
        let ideal = (9810.0 / (2.0 * AIR * std::f32::consts::PI * 56.25)).sqrt();
        assert!((flow.length() / ideal - 1.0).abs() < 0.15 && flow.y < 0.0, "{flow} {ideal}");
    }
}
