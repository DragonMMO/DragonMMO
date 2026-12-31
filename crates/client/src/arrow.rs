//! A small arrow that says where the opponent is: at the edge of the picture while that one is outside of it, and
//! above it while it is far away. Close to it nobody needs one. A line above it shows its health.

use dragon_core::glam::{DVec3, Vec2};
use dragon_core::smoothstep;
use flight::anatomy::size_of;
use protocol::Dragon;
use render::{Camera, Sign, Tile};

use crate::health::Health;
use crate::hints::AMBER;
use crate::symbols;

/// Where the arrows at the edge are, seen from the middle of the picture, in halves of its width and height. The bar
/// at the bottom stays free.
const EDGE: Vec2 = Vec2::new(0.88, 0.62); // fixed: where it looks right and leaves room for the bar
/// The line of the health, in pixels on a screen that is 1080 high, and how far away it is still shown, in sizes.
const HEALTH: [f32; 2] = [120.0, 5.0]; // fixed: how large the line looks right
const READS: f32 = 60.0; // fixed: farther away the line is wider than the dragon

/// Who to point at.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub at: DVec3,
    /// Metres from there to a place above its back and wings.
    pub high: f32,
    /// How far it is from the own dragon, in sizes of that one.
    pub far: f32,
    /// The share of its health that is left.
    pub life: f32,
}

impl Target {
    /// Whoever gave up is no danger any more, so nobody needs to know where that one is.
    // fixed: above the wings of the model
    pub fn new(me: Option<&Dragon>, foe: Option<&Dragon>) -> Option<Self> {
        let (me, foe) = me.zip(foe.filter(|foe| !foe.fight.beaten))?;
        let far = foe.pose.position.distance(me.pose.position) as f32 / size_of(me.mass);
        Some(Self { at: foe.pose.position, high: 2.2 * size_of(foe.mass), far, life: foe.fight.life })
    }
}

/// Where something is in the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// From the middle to the right and down. The edges of the picture are at 1.
    pub at: Vec2,
    pub inside: bool,
}

/// `aspect` is the width of the picture for a height of 1.
// fixed: a little inside of the edges, and a way that never jumps
pub fn spot(camera: &Camera, aspect: f32, at: DVec3) -> Spot {
    let to = camera.turn().inverse() * (at - camera.eye).as_vec3();
    let half = (0.5 * camera.view).tan();
    let ahead = -to.z;
    let flat = Vec2::new(to.x / (half * aspect), -to.y / half);
    if ahead > 0.01 * to.length() && flat.abs().max_element() < 0.97 * ahead {
        return Spot { at: flat / ahead, inside: true };
    }
    // What is behind is to the left or to the right, whichever is the shorter way to turn.
    let level = smoothstep(-0.3, 0.5, ahead / to.length().max(0.01));
    let way = Vec2::new(to.x, -to.y * level).try_normalize().unwrap_or(Vec2::X);
    Spot { at: way, inside: false }
}

#[derive(Debug, Default)]
pub struct Arrow {
    /// Where the arrow at the edge points, and how visible both arrows are.
    way: Vec2,
    edge: f32,
    above: f32,
    /// Where the opponent was in the picture.
    spot: Vec2,
    health: Health,
}

impl Arrow {
    // fixed: how softly both arrows come and go, and from where on the opponent is too small to see
    pub fn follow(&mut self, camera: &Camera, aspect: f32, target: Option<Target>, seconds: f32) {
        let ease = |quick: f32| 1.0 - (-quick * seconds).exp();
        let (mut edge, mut above, mut life) = (0.0, 0.0, None);
        if let Some(target) = target {
            let spot = spot(camera, aspect, target.at + DVec3::Y * f64::from(target.high));
            if spot.inside {
                self.spot = spot.at;
                above = smoothstep(14.0, 24.0, target.far);
                life = (target.far < READS).then_some(target.life);
            } else {
                edge = 1.0;
                // It moves around the edge, and never jumps. The first time it is there at once.
                let way = if self.edge < 0.02 { spot.at } else { self.way.lerp(spot.at, ease(12.0)) };
                self.way = way.try_normalize().unwrap_or(spot.at);
                self.above = 0.0;
            }
        }
        self.health.follow(life, seconds);
        self.edge += (edge - self.edge) * ease(9.0);
        self.above += (above - self.above) * ease(5.0);
    }

    /// Whether the opponent is outside of the picture.
    pub fn lost(&self) -> bool {
        self.edge > 0.5
    }

    /// For a picture of so many pixels: the arrow, and the health of the opponent.
    // fixed: how large the arrows look right
    pub fn draw(&self, [width, height]: [f32; 2]) -> (Vec<Sign>, Vec<Tile>) {
        let sign = |middle: Vec2, size: f32, [r, g, b, a]: [f32; 4], turn: f32| {
            let size = (size * height / 1080.0).max(0.6 * size).round();
            let at = [(middle.x + 1.0) * 0.5 * width - 0.5 * size, (middle.y + 1.0) * 0.5 * height - 0.5 * size];
            // Steps of 3 degrees look smooth, and each of them is drawn only once.
            let turn = (turn.to_degrees() / 3.0).round() * 3.0;
            Sign { at, size, color: [r, g, b, a], share: 1.0, shadow: true, moves: true, turn: turn.to_radians(), path: symbols::ARROW }
        };
        let amber = |share: f32| [AMBER[0], AMBER[1], AMBER[2], 0.95 * share];
        let mut signs = Vec::new();
        if self.edge > 0.02 {
            // Amber alone is hard to see in front of rocks and sand.
            let turn = self.way.x.atan2(-self.way.y);
            signs.push(sign(self.way * EDGE, 84.0, [0.0, 0.0, 0.0, 0.55 * self.edge], turn));
            signs.push(sign(self.way * EDGE, 56.0, amber(self.edge), turn));
        }
        let scale = (height / 1080.0).max(0.6);
        let spot = [(self.spot.x + 1.0) * 0.5 * width, (self.spot.y.max(-0.93) + 1.0) * 0.5 * height];
        let tiles = self.health.draw(spot, HEALTH.map(|length| (length * scale).round()));
        if self.above > 0.02 {
            let up = 44.0 / 1080.0;
            let at = Vec2::new(self.spot.x, (self.spot.y - up).max(-0.95));
            signs.push(sign(at, 26.0, amber(self.above), std::f32::consts::PI));
        }
        (signs, tiles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera(yaw: f32) -> Camera {
        Camera { eye: DVec3::ZERO, yaw, pitch: 0.0, roll: 0.0, view: Camera::VIEW }
    }

    #[test]
    fn it_knows_what_is_in_the_picture() {
        let north = DVec3::new(0.0, 0.0, -50.0);
        let see = |yaw: f32, at: DVec3| spot(&camera(yaw), 16.0 / 9.0, at);
        assert_eq!(see(0.0, north), Spot { at: Vec2::ZERO, inside: true });
        assert!(see(0.0, north + DVec3::new(10.0, 5.0, 0.0)).at.cmpgt(Vec2::new(0.0, -1.0)).all(), "to the right");
        assert!(see(0.0, north + DVec3::new(0.0, 5.0, 0.0)).at.y < 0.0, "above");
        // Whoever looks east has the north on the left, and whoever looks west on the right.
        assert!(!see(1.6, north).inside && see(1.6, north).at.x < -0.9);
        assert!(!see(-1.6, north).inside && see(-1.6, north).at.x > 0.9);
        for degrees in [110.0f32, 150.0, 179.0] {
            let there = see(-degrees.to_radians(), north + DVec3::Y * 20.0);
            assert!(!there.inside && there.at.x > 0.9, "{degrees} behind: {there:?}");
        }
    }

    #[test]
    fn an_arrow_points_to_whoever_is_outside() {
        let size = [1920.0, 1080.0];
        let target = |x: f64, far: f32| Some(Target { at: DVec3::new(x, 0.0, -30.0), high: 0.0, far, life: 1.0 });
        let mut arrow = Arrow::default();
        let mut pass = |target: Option<Target>| {
            for _ in 0..90 {
                arrow.follow(&camera(0.0), 16.0 / 9.0, target, 1.0 / 60.0);
            }
            arrow.draw(size)
        };
        assert!(pass(None).0.is_empty());
        let (right, _) = pass(target(200.0, 60.0));
        assert_eq!(right.len(), 2, "the arrow, and a dark one behind it");
        assert!(right[0].at[0] > 1700.0 && right[0].at[0] + right[0].size < 1920.0, "{right:?}");
        assert!((right[0].turn - 1.57).abs() < 0.06, "it points to the right");
        let (far, _) = pass(target(0.0, 60.0));
        assert_eq!(far.len(), 1, "{far:?}");
        assert!((far[0].at[0] + 0.5 * far[0].size - 960.0).abs() < 1.0 && far[0].at[1] < 540.0, "above it: {far:?}");
        let (near, health) = pass(target(0.0, 8.0));
        assert!(near.is_empty() && health.len() == 2, "only its health: {near:?} {health:?}");
    }
}
