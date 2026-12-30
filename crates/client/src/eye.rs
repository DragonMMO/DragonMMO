//! The camera: behind the dragon, or free.

use flight::anatomy::size_of;
use glam::{DVec3, Vec3};
use protocol::{Dragon, Mode};
use render::Camera;
use world::island::Island;

const STEEP: f32 = 1.5;

/// The camera looks down a little on a dragon that flies level.
const ABOVE: f32 = 0.10;

/// What the camera follows.
pub struct Followed {
    /// The middle of its body.
    pub at: DVec3,
    pub velocity: Vec3,
    /// Compared with the model.
    pub size: f32,
    pub flies: bool,
    /// How far it leans to the right, in radians.
    pub lean: f32,
}

impl Followed {
    pub fn new(dragon: Option<&Dragon>) -> Self {
        let Some(Dragon { pose, velocity, mass, .. }) = dragon else {
            return Self { at: DVec3::Y * 100.0, velocity: Vec3::ZERO, size: 1.0, flies: false, lean: 0.0 };
        };
        let size = size_of(*mass);
        // Positions belong to the root of the tail, and the chest is ahead of it.
        let level = (pose.turn * Vec3::NEG_Z).with_y(0.0).normalize_or_zero();
        Self {
            at: pose.position + (level * 1.3 * size).as_dvec3(),
            velocity: *velocity,
            size,
            flies: pose.mode == Mode::Air,
            lean: -(pose.turn * Vec3::X).y.clamp(-1.0, 1.0).asin(),
        }
    }
}

pub struct Eye {
    pub yaw: f32,
    pub pitch: f32,
    /// Where the free camera is. It follows the dragon if there is none.
    pub free: Option<DVec3>,
    /// Metres per second of the free camera.
    pub pace: f64,
    /// How far away the player likes it.
    zoom: f64,
    /// Sizes of the dragon that are behind it, and the share of them that there is room for.
    distance: f64,
    room: f64,
    /// Where it thinks the dragon is, and how fast. Small jolts don't reach the camera.
    place: DVec3,
    speed: DVec3,
    roll: f32,
    wide: f32,
    /// Where the dragon still goes while the player looks around.
    held: Option<(f32, f32)>,
}

impl Eye {
    pub fn new(yaw: f32) -> Self {
        Self {
            yaw,
            pitch: -0.12,
            free: None,
            pace: 40.0,
            zoom: 1.0,
            distance: 9.0,
            room: 1.0,
            place: DVec3::ZERO,
            speed: DVec3::ZERO,
            roll: 0.0,
            wide: 0.0,
            held: None,
        }
    }

    /// Looks around without steering, or back to where the dragon goes.
    pub fn look_around(&mut self, on: bool) {
        match (on, self.held) {
            (true, None) => self.held = Some((self.yaw, self.pitch)),
            (false, Some(before)) => {
                (self.yaw, self.pitch) = before;
                self.held = None;
            }
            _ => {}
        }
    }

    /// Where the dragon should look and fly, after `turn` radians to the right.
    pub fn aim(&self, turn: f32) -> Vec3 {
        let (yaw, pitch) = self.held.unwrap_or((self.yaw, self.pitch));
        Camera { eye: DVec3::ZERO, yaw: yaw + turn, pitch: (pitch + ABOVE).min(STEEP), roll: 0.0, view: 0.0 }.ahead()
    }

    /// A wish of right and ahead on the ground.
    pub fn walk(&self, wish: Vec3) -> Vec3 {
        let yaw = self.held.map_or(self.yaw, |held| held.0);
        let (right, ahead) = (Vec3::new(yaw.cos(), 0.0, yaw.sin()), Vec3::new(yaw.sin(), 0.0, -yaw.cos()));
        (right * wish.x + ahead * wish.z).clamp_length_max(1.0)
    }

    /// Turns by pixels of the mouse.
    pub fn turn(&mut self, x: f64, y: f64) {
        self.yaw = (self.yaw + x as f32 * 0.0022).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch - y as f32 * 0.0022).clamp(-STEEP, STEEP);
    }

    pub fn wheel(&mut self, steps: f64) {
        if self.free.is_some() {
            self.pace = (self.pace * 1.25f64.powf(steps)).clamp(1.0, 600.0);
        } else {
            self.zoom = (self.zoom * 0.88f64.powf(steps)).clamp(0.35, 5.0);
        }
    }

    fn camera(&self, eye: DVec3) -> Camera {
        Camera { eye, yaw: self.yaw, pitch: self.pitch, roll: self.roll, view: Camera::VIEW + self.wide }
    }

    pub fn ahead(&self) -> Vec3 {
        self.camera(DVec3::ZERO).ahead()
    }

    /// Turns a wish of right, up and ahead into one of the world. Its length is 1 at most.
    pub fn towards(&self, wish: Vec3) -> Vec3 {
        let right = Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin());
        (right * wish.x + Vec3::Y * wish.y + self.ahead() * wish.z).clamp_length_max(1.0)
    }

    /// Moves the free camera.
    pub fn fly(&mut self, wish: Vec3, fast: bool, seconds: f64) {
        let way = self.towards(wish).as_dvec3() * self.pace * if fast { 5.0 } else { 1.0 } * seconds;
        if let Some(at) = &mut self.free {
            *at = (*at + way).clamp(DVec3::new(-20e3, -30.0, -20e3), DVec3::new(20e3, 9e3, 20e3));
        }
    }

    /// The camera for a dragon.
    pub fn look(&mut self, dragon: &Followed, island: &Island, seconds: f64) -> Camera {
        if let Some(at) = self.free {
            (self.roll, self.wide) = (0.0, 0.0);
            return self.camera(at);
        }
        let size = f64::from(dragon.size);
        let ease = |pace: f64| 1.0 - (-pace * seconds).exp();
        // It learns the speed of the dragon, so it stays with it and still smooths its way.
        let guess = self.place + self.speed * seconds;
        let miss = dragon.at - guess;
        if miss.length() > 6.0 * size + 3.0 {
            (self.place, self.speed) = (dragon.at, dragon.velocity.as_dvec3());
            self.room = 1.0;
        } else {
            self.place = guess + miss * ease(9.0 / size.sqrt());
            self.speed += (dragon.velocity.as_dvec3() - self.speed) * ease(7.0 / size.sqrt());
        }
        let slow = ease(1.6) as f32;
        // Speeds of small dragons count more.
        let fast = dragon.velocity.length() / (9.81 * dragon.size).sqrt();
        let rush = if dragon.flies { ((fast - 7.0) / 9.0).clamp(0.0, 1.6) } else { 0.0 };
        self.wide += (0.22 * rush - self.wide) * slow;
        self.roll += (if dragon.flies { 0.14 * dragon.lean } else { 0.0 } - self.roll) * ease(3.0) as f32;
        // A wider view and a closer dragon make a dive feel as fast as it is.
        let aim = if dragon.flies { 13.5 - 2.0 * f64::from(rush) } else { 9.5 };
        self.distance += (aim - self.distance) * f64::from(slow);

        let back = -self.ahead().as_dvec3();
        let target = self.place + DVec3::Y * (0.9 * size);
        // Something solid behind the dragon pushes the camera closer.
        let caved = island.in_cave(target);
        let clear = 0.12 + 0.2 * size;
        let blocked = |far: f64| {
            let p = target + back * far;
            let below_ground = p.y < f64::from(island.height(p.x, p.z)) + clear;
            if caved && below_ground { island.info.cave.air(p) > -clear as f32 } else { p.y < island.floor(p + DVec3::Y * clear) + clear }
        };
        let far = self.distance * size * self.zoom;
        let free = (1..=40).map(|i| f64::from(i) / 40.0).take_while(|&share| !blocked(far * share)).last().unwrap_or(0.06);
        // Closer at once, and back slowly.
        self.room = if free < self.room { free } else { self.room + (free - self.room) * ease(3.0) };
        self.camera(target + back * (far * self.room))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_where_the_camera_looks() {
        let mut eye = Eye::new(std::f32::consts::FRAC_PI_2);
        eye.pitch = 0.0;
        assert!((eye.towards(Vec3::Z) - Vec3::X).length() < 1e-5, "ahead is east");
        assert!((eye.towards(Vec3::X) - Vec3::Z).length() < 1e-5, "right is south");
        eye.pitch = 0.5;
        assert!(eye.towards(Vec3::Z).y > 0.4, "looking up climbs");
        assert!(eye.towards(Vec3::ONE).length() <= 1.0001);
        assert!((eye.walk(Vec3::Z) - Vec3::X).length() < 1e-5, "feet stay on the ground");
        assert!(eye.aim(0.0).y > 0.4 && eye.aim(1.0).z > 0.5, "more turns to the right");
    }

    #[test]
    fn looking_around_does_not_steer() {
        let mut eye = Eye::new(0.3);
        let aim = eye.aim(0.0);
        eye.look_around(true);
        eye.turn(500.0, 90.0);
        assert_eq!(eye.aim(0.0), aim);
        eye.look_around(false);
        assert_eq!((eye.aim(0.0), eye.yaw), (aim, 0.3));
    }
}
