//! The camera: behind the dragon, or free.

use std::f32::consts::{PI, TAU};

use defs::Aiming;
use dragon_core::smoothstep;
use flight::Limb;
use flight::anatomy::size_of;
use glam::{DVec3, Vec3};
use protocol::{Dragon, Mode};
use render::Camera;
use world::island::Island;

use crate::tuning::CameraFeel;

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
    // fixed: from the root of the tail to the chest of the model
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
    pub feel: CameraFeel,
    pub aiming: Aiming,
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
    /// Seconds since the player last turned it.
    rests: f32,
    /// How fast it turns by itself, in radians per second to the right and up.
    drift: [f32; 2],
    /// How far it goes to the side to show what the dragon holds, in radians, and how fast that changes.
    glance: [f32; 2],
    /// What holds it and for how long, and whether the player looks somewhere else.
    held_by: Option<(Limb, f32, bool)>,
    side: f32,
}

impl Eye {
    pub fn new(feel: CameraFeel, aiming: Aiming, yaw: f32) -> Self {
        Self {
            feel,
            aiming,
            yaw,
            pitch: -0.12, // fixed: about level, with the horizon above the middle
            free: None,
            pace: feel.free_speed,
            zoom: 1.0,
            distance: feel.distance_at_first.into(),
            room: 1.0,
            place: DVec3::ZERO,
            speed: DVec3::ZERO,
            roll: 0.0,
            wide: 0.0,
            held: None,
            rests: 0.0,
            drift: [0.0; 2],
            glance: [0.0; 2],
            held_by: None,
            side: 1.0,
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
        Camera {
            eye: DVec3::ZERO,
            yaw: yaw + turn,
            pitch: (pitch + self.aiming.looks_below_flight).min(self.feel.steepest_look),
            roll: 0.0,
            view: 0.0,
        }
        .ahead()
    }

    /// A wish of right and ahead on the ground.
    pub fn walk(&self, wish: Vec3) -> Vec3 {
        let yaw = self.held.map_or(self.yaw, |held| held.0);
        let (right, ahead) = (Vec3::new(yaw.cos(), 0.0, yaw.sin()), Vec3::new(yaw.sin(), 0.0, -yaw.cos()));
        (right * wish.x + ahead * wish.z).clamp_length_max(1.0)
    }

    /// Turns by pixels of the mouse.
    pub fn turn(&mut self, x: f64, y: f64) {
        self.rests = 0.0;
        self.yaw = (self.yaw + x as f32 * self.feel.mouse_turns).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch - y as f32 * self.feel.mouse_turns).clamp(-self.feel.steepest_look, self.feel.steepest_look);
    }

    // fixed: a tenth of the usual speed is slow enough for anything
    pub fn wheel(&mut self, steps: f64) {
        if self.free.is_some() {
            self.pace = (self.pace * self.feel.free_step.powf(steps)).clamp(1.0, 600.0);
        } else {
            self.zoom = (self.zoom * self.feel.zoom_step.powf(steps)).clamp(self.feel.zoom_least, self.feel.zoom_most);
        }
    }

    // fixed: a little lower while it shows what the dragon holds
    fn camera(&self, eye: DVec3) -> Camera {
        // A little lower too, or the back of the dragon would hide it.
        let (yaw, pitch) = (self.yaw + self.glance[0], self.pitch + 0.10 * self.shows());
        Camera { eye, yaw, pitch: pitch.min(self.feel.steepest_look), roll: self.roll, view: Camera::VIEW + self.wide }
    }

    pub fn ahead(&self) -> Vec3 {
        self.camera(DVec3::ZERO).ahead()
    }

    /// Turns a wish of right, up and ahead into one of the world. Its length is 1 at most.
    pub fn towards(&self, wish: Vec3) -> Vec3 {
        let right = Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin());
        (right * wish.x + Vec3::Y * wish.y + self.ahead() * wish.z).clamp_length_max(1.0)
    }

    /// While the dragon goes for something on foot, it turns there by itself. Whoever moves the mouse always wins.
    // fixed: how much of the picture the prey may fill, and that a hand on the mouse always wins
    pub fn follow(&mut self, prey: Option<DVec3>, dragon: &Followed, seconds: f32) {
        self.rests += seconds;
        let slow = dragon.size.sqrt();
        let mut wish = None;
        if let Some(prey) = prey {
            let to = (prey - self.place).as_vec3() - Vec3::Y * (0.9 * dragon.size);
            let flat = to.with_y(0.0).length();
            // A little above the dragon in the picture, or that would hide it. What is close moves too fast.
            let pitch = (to.y.atan2(flat) - 0.13).clamp(-0.75, 0.25);
            wish = Some((to.x.atan2(-to.z), pitch, smoothstep(4.0, 12.0, flat / dragon.size)));
        }
        let much = smoothstep(0.35, 0.9, self.rests);
        let mut aims = [0.0; 2];
        if let Some((yaw, pitch, share)) = wish.filter(|_| self.free.is_none() && self.held.is_none()) {
            let turn = (yaw - self.yaw + PI).rem_euclid(TAU) - PI;
            aims = [turn, pitch - self.pitch].map(|off| {
                (self.feel.help_turns / slow * off).clamp(-self.feel.help_turns_most / slow, self.feel.help_turns_most / slow)
                    * share
                    * much
            });
        }
        // Its speed changes softly too, but the hand on the mouse stops it at once.
        let ease = 1.0 - (-if self.rests < 0.1 { 25.0 } else { 5.0 } * seconds).exp();
        for (drift, aim) in self.drift.iter_mut().zip(aims) {
            *drift += (aim - *drift) * ease;
        }
        self.yaw = (self.yaw + self.drift[0] * seconds).rem_euclid(TAU);
        self.pitch = (self.pitch + self.drift[1] * seconds).clamp(-self.feel.steepest_look, self.feel.steepest_look);
    }

    /// How much of the way to the side it has gone, from 0 to 1.
    fn shows(&self) -> f32 {
        if self.feel.glance_paw > 0.0 { (self.glance[0].abs() / self.feel.glance_paw).min(1.0) } else { 0.0 }
    }

    /// While the dragon catches and eats something, the camera drifts to that side of it. The dragon still goes
    /// where the player aims, and whoever moves the mouse gets the usual view back. `held` is the limb that has
    /// it, and whether it is being swallowed.
    // fixed: how it drifts there and back without a jolt
    pub fn glance(&mut self, held: Option<(Limb, bool)>, dragon: &Followed, seconds: f32) {
        let slow = dragon.size.sqrt();
        self.held_by = held.map(|(limb, _)| {
            let (before, time, moved) = self.held_by.unwrap_or((limb, 0.0, false));
            (limb, if before == limb { time + seconds } else { 0.0 }, moved || self.rests < 0.05)
        });
        match held {
            // From the right it sees the right paw.
            Some((Limb::Right, _)) => self.side = -1.0,
            Some((Limb::Left, _)) => self.side = 1.0,
            _ => {}
        }
        let swallows = held.is_some_and(|(_, swallows)| swallows);
        let shows = self.held_by.is_some_and(|(_, time, moved)| !moved && (time < self.feel.catch_seconds * slow || swallows));
        let shows = shows && self.free.is_none() && self.held.is_none();
        let far = if held.is_some_and(|(limb, _)| limb == Limb::Jaws) { self.feel.glance_jaws } else { self.feel.glance_paw };
        let aim = if shows { far * self.side } else { 0.0 };
        let quick = if self.rests < 0.3 { 4.0 } else { 2.0 } / slow;
        let [at, speed] = &mut self.glance;
        *speed += (quick * quick * (aim - *at) - 2.0 * quick * *speed) * seconds.min(0.05);
        *at += *speed * seconds.min(0.05);
    }

    /// Moves the free camera.
    // fixed: the end of the world
    pub fn fly(&mut self, wish: Vec3, fast: bool, seconds: f64) {
        let way = self.towards(wish).as_dvec3() * self.pace * if fast { self.feel.free_fast } else { 1.0 } * seconds;
        if let Some(at) = &mut self.free {
            *at = (*at + way).clamp(DVec3::new(-20e3, -30.0, -20e3), DVec3::new(20e3, 9e3, 20e3));
        }
    }

    /// The camera for a dragon.
    // fixed: how it eases, and what keeps it out of the ground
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
            self.place = guess + miss * ease(f64::from(self.feel.place_follows) / size.sqrt());
            self.speed += (dragon.velocity.as_dvec3() - self.speed) * ease(f64::from(self.feel.speed_follows) / size.sqrt());
        }
        let slow = ease(1.6) as f32;
        // Speeds of small dragons count more.
        let fast = dragon.velocity.length() / (9.81 * dragon.size).sqrt();
        let rush = if dragon.flies { ((fast - 7.0) / 9.0).clamp(0.0, 1.6) } else { 0.0 };
        self.wide += (self.feel.rush_widens * rush - self.wide) * slow;
        self.roll += (if dragon.flies { self.feel.leans_along * dragon.lean } else { 0.0 } - self.roll) * ease(3.0) as f32;
        // A wider view and a closer dragon make a dive feel as fast as it is.
        let aim = if dragon.flies {
            f64::from(self.feel.distance_flying) - f64::from(self.feel.rush_closes) * f64::from(rush)
        } else {
            self.feel.distance_walking.into()
        };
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
        let far = self.distance * size * self.zoom * f64::from(1.0 - 0.25 * self.shows());
        let free = (1..=40).map(|i| f64::from(i) / 40.0).take_while(|&share| !blocked(far * share)).last().unwrap_or(0.06);
        // Closer at once, and back slowly.
        self.room = if free < self.room { free } else { self.room + (free - self.room) * ease(3.0) };
        self.camera(target + back * (far * self.room))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eye(yaw: f32) -> Eye {
        let data = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"));
        let feel = crate::tuning::ClientDefinitions::read(data).unwrap().camera_feel;
        Eye::new(feel, defs::Definitions::read(data).unwrap().aiming, yaw)
    }

    #[test]
    fn keys_go_where_the_camera_looks() {
        let mut eye = eye(std::f32::consts::FRAC_PI_2);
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
    fn it_follows_the_prey_until_someone_moves_the_mouse() {
        let mut eye = eye(0.0);
        let dragon = Followed { at: DVec3::ZERO, velocity: Vec3::X * 20.0, size: 1.7, flies: true, lean: 0.0 };
        let prey = DVec3::new(80.0, -20.0, 0.0);
        let mut fastest = 0.0f32;
        for _ in 0..360 {
            let before = eye.yaw;
            eye.follow(Some(prey), &dragon, 1.0 / 60.0);
            fastest = fastest.max((eye.yaw - before) * 60.0);
        }
        assert!((eye.yaw - std::f32::consts::FRAC_PI_2).abs() < 0.05 && eye.pitch < -0.3, "{} {}", eye.yaw, eye.pitch);
        assert!((0.5..1.8).contains(&fastest), "{fastest}");
        // The mouse wins.
        eye.turn(-400.0, 0.0);
        let yaw = eye.yaw;
        for _ in 0..15 {
            eye.turn(-1.0, 0.0);
            eye.follow(Some(prey), &dragon, 1.0 / 60.0);
        }
        assert!(eye.yaw < yaw, "{} {yaw}", eye.yaw);
    }

    #[test]
    fn it_shows_a_meal_without_steering() {
        let mut eye = eye(0.0);
        let dragon = Followed { at: DVec3::ZERO, velocity: Vec3::NEG_Z * 20.0, size: 1.7, flies: true, lean: 0.0 };
        let aim = eye.aim(0.0);
        let pass = |eye: &mut Eye, held, seconds: f32| {
            let mut fastest = 0.0f32;
            for _ in 0..(seconds * 60.0) as usize {
                let before = eye.camera(DVec3::ZERO).yaw;
                eye.rests += 1.0 / 60.0;
                eye.glance(held, &dragon, 1.0 / 60.0);
                fastest = fastest.max((eye.camera(DVec3::ZERO).yaw - before).abs() * 60.0);
            }
            assert!(fastest < 1.0, "{fastest}");
            eye.camera(DVec3::ZERO).yaw
        };
        pass(&mut eye, None, 1.0);
        assert!(pass(&mut eye, Some((Limb::Right, false)), 2.0) < -0.3);
        assert!(pass(&mut eye, Some((Limb::Jaws, true)), 6.0) < -0.5);
        assert_eq!(eye.aim(0.0), aim);
        assert!(pass(&mut eye, None, 5.0).abs() < 0.02);
        // Whoever carries it along sees where they go again, and the mouse always wins.
        assert!(pass(&mut eye, Some((Limb::Left, false)), 9.0).abs() < 0.05);
        pass(&mut eye, None, 1.0);
        pass(&mut eye, Some((Limb::Left, false)), 1.5);
        eye.turn(0.0, 0.0);
        assert!(pass(&mut eye, Some((Limb::Left, false)), 2.0).abs() < 0.1);
    }

    #[test]
    fn looking_around_does_not_steer() {
        let mut eye = eye(0.3);
        let aim = eye.aim(0.0);
        eye.look_around(true);
        eye.turn(500.0, 90.0);
        assert_eq!(eye.aim(0.0), aim);
        eye.look_around(false);
        assert_eq!((eye.aim(0.0), eye.yaw), (aim, 0.3));
    }
}
