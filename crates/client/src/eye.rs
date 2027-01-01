//! The camera: behind the dragon, or free.

use std::f32::consts::{PI, TAU};

use defs::Aiming;
use dragon_core::smoothstep;
use flight::Limb;
use flight::anatomy::size_of;
use glam::{DVec3, Vec3};
use protocol::combat::Side;
use protocol::{Dragon, Mode, Snapshot};
use render::Camera;
use world::island::Island;
use world::wind::sun;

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
    /// The opponent, how far it backs off for that one, and how hard a blow shakes it.
    foe: Option<DVec3>,
    backs: f64,
    shake: f32,
    shaken: f32,
    /// What is left of hits against the land: how that shakes it, how far it is off to the right, up and over, and how
    /// far from its place, and how fast that changes.
    jolted: f32,
    turned: [Vec3; 2],
    pushed: [Vec3; 2],
    /// Seconds since the dragon dodged, and how much of that goes to the right.
    dodge: Option<(f32, f32)>,
    /// How far it goes to the side to show what the dragon holds, in radians, and how fast that changes.
    glance: [f32; 2],
    /// What holds it and for how long, and whether the player looks somewhere else.
    held_by: Option<(Limb, f32, bool)>,
    side: f32,
    /// Whom the dragon holds or is held by: the way to that one, how far the camera goes to the side for that, how many sizes
    /// it backs off and how many times as far for a bigger one, and how much of all that shows, from 0 to 1.
    other: Option<(DVec3, f32, [f64; 2])>,
    between: DVec3,
    wrestles: f32,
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
            foe: None,
            backs: 0.0,
            shake: 0.0,
            shaken: 0.0,
            jolted: 0.0,
            turned: [Vec3::ZERO; 2],
            pushed: [Vec3::ZERO; 2],
            dodge: None,
            glance: [0.0; 2],
            held_by: None,
            side: 1.0,
            other: None,
            between: DVec3::ZERO,
            wrestles: 0.0,
        }
    }

    /// Someone it should keep in view, and how hard it shakes, from 0 to 1.
    pub fn watch(&mut self, foe: Option<DVec3>, shake: f32) {
        (self.foe, self.shake) = (foe, shake);
    }

    /// While dragons hold each other, it shows both of them from the side. The dragon still goes where the player aims.
    // fixed: from where on it goes to the side anew, and the shoulders of a dragon
    pub fn wrestle(&mut self, me: Option<&Dragon>, shown: &Snapshot, seconds: f32) {
        let feel = self.feel;
        let clinch = me.and_then(|me| Some((me, me.fight.clinch?)));
        self.other = clinch.and_then(|(me, clinch)| {
            let other = shown.dragons.iter().find(|dragon| dragon.id == clinch.with)?;
            let flies = me.pose.mode == Mode::Air;
            let (side, backs) = match (clinch.side, clinch.holds, flies) {
                (Side::Back, true, true) => (feel.beside_rider, feel.rider_backs_off),
                (Side::Back, true, false) => (feel.beside_rider, feel.ground_hold_backs_off),
                (Side::Front, _, false) => (feel.beside_wrestlers, feel.ground_hold_backs_off),
                (_, _, true) => (0.0, feel.hold_backs_off),
                _ => (0.0, feel.ground_hold_backs_off),
            };
            if self.wrestles < 0.05 {
                // To the side where it already is, or else to the one on which the sun shines.
                let sun = sun(shown.hour);
                let lights = sun.x * self.yaw.cos() + sun.z * self.yaw.sin();
                self.side = if self.glance[0].abs() > 0.1 { self.glance[0].signum() } else { -lights.signum() };
            }
            let bigger = f64::from(size_of(other.mass) / size_of(me.mass)).max(1.0).powf(feel.bigger_backs_off.into());
            let ahead = |dragon: &Dragon| dragon.pose.position + (dragon.pose.ahead() * 1.5 * size_of(dragon.mass)).as_dvec3();
            Some((ahead(other) - ahead(me), side, [backs.into(), bigger]))
        });
        let ease = 1.0 - (-feel.hold_comes * seconds).exp();
        self.wrestles += (f32::from(self.other.is_some()) - self.wrestles) * ease;
        let between = self.other.map_or(DVec3::ZERO, |other| other.0 * f64::from(feel.between_holders));
        self.between += (between - self.between) * f64::from(ease);
    }

    /// The dragon hits something, which pushes it that way, or slides over it if there is no way. `hard` goes from 0
    /// to 1.
    // fixed: how much of that a weak hit does, and how much of it comes from the front
    pub fn hit(&mut self, way: Vec3, hard: f32) {
        if way == Vec3::ZERO {
            self.jolted = self.jolted.max(hard);
            return;
        }
        self.jolted = self.jolted.max(0.35 + (self.feel.hit_shakes - 0.35) * hard);
        // Everything that isn't the dragon still flies on for a moment.
        let (right, ahead) = (Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin()), Vec3::new(self.yaw.sin(), 0.0, -self.yaw.cos()));
        let (side, front) = (way.dot(right), way.dot(ahead));
        let start = self.feel.hit_swings * 1.6 * (0.15 + 0.85 * hard);
        self.turned[1] +=
            Vec3::new(-side * self.feel.hit_turns, (0.6 * front - way.y) * self.feel.hit_turns, side * self.feel.hit_tilts) * start;
        self.pushed[1] -= way * (self.feel.hit_pushes * start);
        self.wide += 0.07 * hard;
    }

    /// The dragon throws itself that way. For a moment the camera stays behind, so one sees how it goes there. That never
    /// steers.
    pub fn dodge(&mut self, way: Vec3) {
        self.dodge = Some((0.0, way.dot(Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin()))));
    }

    /// How much of a dodge there is to see, from 0 to 1, and how far that goes to the right.
    // fixed: how softly that comes and goes
    fn dodges(&mut self, size: f32, seconds: f32) -> [f32; 2] {
        let Some((since, right)) = &mut self.dodge else { return [0.0; 2] };
        *since += seconds;
        let at = *since / (self.feel.dodge_lasts * (size / 9.81).sqrt());
        let much = smoothstep(0.0, 0.08, at) * smoothstep(1.0, 0.35, at);
        let right = *right;
        if at >= 1.0 {
            self.dodge = None;
        }
        [much, much * right]
    }

    pub fn looks_around(&self) -> bool {
        self.held.is_some()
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

    /// How far above the middle of the picture a ball of fire goes, in radians. It is what the player looks at.
    pub fn over(&self) -> f32 {
        if self.foe.is_some() && self.held.is_some() { self.feel.over_foe } else { self.feel.over_throws }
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

    // fixed: a little lower while it shows what the dragon holds, and never as wide as half a turn, which no picture can show
    fn camera(&self, eye: DVec3) -> Camera {
        // A little lower too, or the back of the dragon would hide it.
        let (yaw, pitch) = (self.yaw + self.glance[0], self.pitch + 0.10 * self.shows());
        let view = (Camera::VIEW + self.wide).min(2.4);
        Camera { eye, yaw, pitch: pitch.min(self.feel.steepest_look), roll: self.roll, view }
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
        // Whoever looks around in a fight looks at the opponent, and still flies on as before. That one is
        // above the own dragon in the picture, or it would be hidden.
        let looks = self.foe.filter(|_| self.held.is_some() && self.free.is_none());
        if let Some(foe) = looks {
            let to = (foe - self.place).as_vec3() - Vec3::Y * (0.9 * dragon.size);
            // On the ground the own belly would be in the way.
            let highest = if dragon.flies { 1.2 } else { 0.35 };
            wish = Some((to.x.atan2(-to.z), (to.y.atan2(to.with_y(0.0).length()) - self.feel.over_foe).clamp(-1.3, highest), 1.0));
        }
        let most = if looks.is_some() { self.feel.foe_turns_most } else { self.feel.help_turns_most };
        let mut aims = [0.0; 2];
        if let Some((yaw, pitch, share)) = wish.filter(|_| self.free.is_none() && (self.held.is_none() || looks.is_some())) {
            let turn = (yaw - self.yaw + PI).rem_euclid(TAU) - PI;
            let quick = self.feel.help_turns;
            aims = [turn, pitch - self.pitch].map(|off| (most * quick / slow * off).clamp(-most / slow, most / slow) * share * much);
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
        let aim = match self.other.filter(|_| self.free.is_none() && self.held.is_none()) {
            Some((_, side, _)) => side * self.side,
            None if shows => far * self.side,
            None => 0.0,
        };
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
            (self.roll, self.wide, self.jolted, self.dodge) = (0.0, 0.0, 0.0, None);
            (self.turned, self.pushed) = Default::default();
            return self.camera(at);
        }
        let size = f64::from(dragon.size);
        let ease = |pace: f64| 1.0 - (-pace * seconds).exp();
        let [dodges, aside] = self.dodges(dragon.size, seconds as f32);
        let holds = f64::from(1.0 - self.feel.dodge_loosens * dodges);
        // It learns the speed of the dragon, so it stays with it and still smooths its way.
        let guess = self.place + self.speed * seconds;
        let miss = dragon.at - guess;
        if miss.length() > 6.0 * size + 3.0 {
            (self.place, self.speed) = (dragon.at, dragon.velocity.as_dvec3());
            self.room = 1.0;
        } else {
            self.place = guess + miss * ease(f64::from(self.feel.place_follows) / size.sqrt() * holds);
            self.speed += (dragon.velocity.as_dvec3() - self.speed) * ease(f64::from(self.feel.speed_follows) / size.sqrt() * holds);
        }
        let slow = ease(1.6) as f32;
        // Speeds of small dragons count more.
        let fast = dragon.velocity.length() / (9.81 * dragon.size).sqrt();
        let rush = if dragon.flies { ((fast - 7.0) / 9.0).clamp(0.0, 1.6) } else { 0.0 };
        let wide = self.feel.rush_widens * rush + self.feel.dodge_widens * dodges;
        self.wide += (wide - self.wide) * ease(1.6 + 6.0 * f64::from(dodges)) as f32;
        // Whoever turns over once leans to all sides, and the camera doesn't.
        let lean = self.feel.leans_along * dragon.lean * (1.0 - dodges) + self.feel.dodge_tips * aside;
        self.roll += (if dragon.flies { lean } else { 0.0 } - self.roll) * ease(3.0 + 3.0 * f64::from(dodges)) as f32;
        // A wider view and a closer dragon make a dive feel as fast as it is.
        // It backs off so both fit into the picture, but never turns by itself.
        let near = self.foe.map_or(f32::MAX, |foe| (foe - dragon.at).length() as f32 / dragon.size);
        self.backs += (f64::from(self.feel.foe_backs_off) * f64::from(smoothstep(40.0, 14.0, near)) - self.backs) * ease(0.9);
        let far = if dragon.flies {
            f64::from(self.feel.distance_flying) - f64::from(self.feel.rush_closes) * f64::from(rush)
        } else {
            self.feel.distance_walking.into()
        };
        let [backs, bigger] = self.other.map_or([self.backs, 1.0], |(_, _, backs)| backs);
        // Whatever the numbers say, it stays behind the dragon.
        let aim = (far.max(1.0) + backs).max(1.0) * bigger;
        self.distance += (aim - self.distance) * f64::from(slow);

        let back = -self.ahead().as_dvec3();
        let (quick, calm) = (self.feel.hit_swings, self.feel.hit_calms);
        // In small steps, or a slow picture would let it swing higher and higher.
        let steps = (seconds * 120.0).ceil().clamp(1.0, 30.0);
        let step = (seconds.min(0.25) / steps) as f32;
        for _ in 0..steps as usize {
            for [at, speed] in [&mut self.turned, &mut self.pushed] {
                *speed -= (*at * quick * quick + *speed * (2.0 * calm * quick)) * step;
                *at += *speed * step;
            }
        }
        self.jolted = (self.jolted - (2.0 * self.jolted + 0.12) * seconds as f32).max(0.0);
        let target = self.place + DVec3::Y * (0.9 * size) + self.pushed[0].as_dvec3() * size + self.between;
        // Something solid behind the dragon pushes the camera closer.
        let caved = island.in_cave(target);
        let clear = 0.12 + 0.2 * size;
        let blocked = |far: f64| {
            let p = target + back * far;
            let below_ground = p.y < f64::from(island.height(p.x, p.z)) + clear;
            if caved && below_ground { island.info.cave.air(p) > -clear as f32 } else { p.y < island.floor(p + DVec3::Y * clear) + clear }
        };
        let far = self.distance * size * self.zoom * f64::from(1.0 - 0.25 * self.shows() * (1.0 - self.wrestles));
        let free = (1..=40).map(|i| f64::from(i) / 40.0).take_while(|&share| !blocked(far * share)).last().unwrap_or(0.06);
        // Closer at once, and back slowly.
        self.room = if free < self.room { free } else { self.room + (free - self.room) * ease(3.0) };
        let mut camera = self.camera(target + back * (far * self.room));
        // A few quick swings that die away.
        self.shaken += seconds as f32;
        let shake = self.shake.max(self.jolted);
        let swings = |quick: f32| 0.022 * shake * shake * (self.shaken * quick).sin();
        let Vec3 { x, y, z } = self.turned[0];
        camera.yaw += swings(47.0) + x;
        camera.pitch = (camera.pitch + swings(61.0) + y).clamp(-self.feel.steepest_look, self.feel.steepest_look);
        camera.roll += swings(39.0) + z;
        camera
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
    fn a_crash_throws_the_camera_and_it_calms_down() {
        let island = Island::load(std::path::Path::new("../../assets/island")).unwrap();
        for (frames, hard) in [(144.0, 1.0f32), (60.0, 1.0), (60.0, 0.1), (12.0, 1.0)] {
            let mut eye = eye(0.0);
            let dragon = Followed { at: DVec3::new(0.0, 900.0, 0.0), velocity: Vec3::ZERO, size: 1.7, flies: true, lean: 0.0 };
            let calm = eye.look(&dragon, &island, 1.0 / frames);
            let aim = eye.aim(0.0);
            eye.hit(Vec3::new(0.6, 0.8, 0.0), hard);
            let (mut most, mut last) = (0.0f32, 0.0f32);
            for i in 0..(3.0 * frames) as usize {
                let camera = eye.look(&dragon, &island, 1.0 / frames);
                let off = (camera.pitch - calm.pitch).abs().max((camera.yaw - calm.yaw).abs()).max(camera.roll.abs());
                assert!(off < 0.25, "{off}");
                most = most.max(off);
                if i as f64 > 2.0 * frames {
                    last = last.max(off);
                }
            }
            println!("{hard} at {frames} frames: {most:.3}, and {last:.4} after 2 s");
            assert!(last < 0.004 && (hard < 0.5 || most > 0.05) && (hard > 0.5 || most < 0.05), "{most} {last}");
            assert_eq!(eye.aim(0.0), aim, "it never steers");
        }
    }

    /// The dragon goes aside in the picture, and is back in its middle soon. The camera doesn't turn over with it.
    #[test]
    fn a_dodge_leaves_the_camera_behind_for_a_moment() {
        let island = Island::load(std::path::Path::new("../../assets/island")).unwrap();
        for (size, frames) in [(1.7f32, 60.0), (1.7, 144.0), (0.86, 60.0)] {
            let mut eye = eye(0.0);
            let aim = eye.aim(0.0);
            let pace = (size / 9.81).sqrt();
            let mut dragon = Followed { at: DVec3::new(0.0, 900.0, 0.0), velocity: Vec3::NEG_Z * 30.0, size, flies: true, lean: 0.0 };
            let (mut most, mut roll, mut quickest, mut last) = (0.0f64, 0.0f32, 0.0f32, 0.0f32);
            let mut before = 0.0;
            for i in 0..(4.0 * frames) as i32 {
                let since = (f64::from(i) / frames) as f32 - 1.0;
                let at = (since / (1.5 * pace)).clamp(0.0, 1.0);
                let aside = 5.5 * size / (1.5 * pace) * 20.0 * at * (1.0 - at).powi(3);
                dragon.velocity.x = aside;
                dragon.lean = if (0.0..1.75 * pace).contains(&since) { (since / pace * 3.6).sin() * 1.4 } else { 0.0 };
                dragon.at += dragon.velocity.as_dvec3() / frames;
                if since >= 0.0 && since < 1.0 / frames as f32 {
                    eye.dodge(Vec3::X);
                }
                let camera = eye.look(&dragon, &island, 1.0 / frames);
                let off = (dragon.at.x - camera.eye.x) / f64::from(size);
                most = most.max(off);
                roll = roll.max(camera.roll.abs());
                quickest = quickest.max((camera.roll - before).abs() * frames as f32);
                before = camera.roll;
                last = off as f32;
            }
            println!("{size} at {frames}: {most:.2} sizes aside, tips over by {roll:.3}, {quickest:.2} rad/s, {last:.3} in the end");
            assert!((2.0..4.5).contains(&most) && last.abs() < 0.1 && before.abs() < 0.01, "{most} {last} {before}");
            assert!((0.03..0.10).contains(&roll) && quickest < 0.6, "{roll} {quickest}");
            assert_eq!(eye.aim(0.0), aim, "it never steers");
        }
    }

    #[test]
    fn a_picture_is_never_as_wide_as_half_a_turn() {
        let island = Island::load(std::path::Path::new("../../assets/island")).unwrap();
        let mut eye = eye(0.0);
        (eye.feel.rush_widens, eye.feel.rush_closes) = (1.0, 13.0);
        let dragon = Followed { at: DVec3::new(0.0, 900.0, 0.0), velocity: Vec3::NEG_Y * 200.0, size: 1.7, flies: true, lean: 0.0 };
        for _ in 0..600 {
            eye.hit(Vec3::Y, 1.0);
            let camera = eye.look(&dragon, &island, 1.0 / 60.0);
            assert!((0.1..2.5).contains(&camera.view), "{}", camera.view);
            assert!(eye.distance > 0.0, "it is behind the dragon");
        }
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
