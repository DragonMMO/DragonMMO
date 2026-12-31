//! Dragons catch sheep, carry them, toss them and eat them, raw or toasted.
//!
//! How a dragon moves for that is the business of [`flight::grasp`]. This decides which sheep it goes for,
//! and what happens to that one: it hangs in a paw or in the jaws, falls, lies somewhere, or is gone.
//!
//! One key does nearly all of it. Held down in the air, it opens the claws, and the player flies low over a sheep
//! to catch it. On foot the dragon goes for what the player looks at. Then it eats it. Whoever lets go of the key
//! after the catch carries it along, and the next press eats it.

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec3, Quat, Vec3};
use dragon_core::{EntityId, TICK, lerp};
use flight::anatomy::GRAVITY;
use flight::grasp::AIR;
use flight::{Anatomy, Around, Dragon, Limb, Prey};
use protocol::sheep::{Doing, Kind, MIDDLE, THICK};
use serde::{Deserialize, Serialize};

use crate::Land;
use crate::place::Place;
use crate::sheep::Sheep;

/// Metres from the nose to the tail of an adult sheep.
const LONG: f32 = 1.3;
/// How fast something swings that hangs in a paw or in the jaws, in radians per second, and how soon it stops.
const SWINGS: [(f32, f32); 2] = [(6.0, 0.30), (16.0, 0.75)];
/// How hot burning grass is, compared with one drop of fire.
pub(crate) const GLOWS: f32 = 0.35;
/// Seconds that a short press of the key counts.
const TAP: f32 = 0.35;

/// The numbers in `assets/data/hunt.ron`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Resource)]
#[serde(deny_unknown_fields)]
pub struct Hunting {
    pub sees: f32,
    pub leaves: f32,
    pub below: f32,
    pub far: (f32, f32),
    pub eats: f32,
    pub ram: f32,
    pub ewe: f32,
    pub lamb: f32,
    pub struggles: f32,
    pub deadly: f32,
    pub roasts: f32,
    pub lies: f32,
    pub returns: f32,
}

impl Hunting {
    pub(crate) fn weighs(&self, kind: Kind) -> f32 {
        match kind {
            Kind::Ram => self.ram,
            Kind::Ewe => self.ewe,
            Kind::Lamb => self.lamb,
        }
    }
}

/// What a dragon has in mind.
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Hunt {
    /// Whether the key is down, and whether that is new.
    pub wish: bool,
    pub pressed: bool,
    /// Seconds that a short press still counts.
    pub left: f32,
    /// It should let go of what it has.
    pub drops: bool,
    /// What it goes for, or could go for, and whether it does. In the air that means open claws, with or without
    /// something below them.
    pub prey: Option<EntityId>,
    pub hunts: bool,
    /// Where the player looked when that was last in view.
    pub look: Vec3,
    /// Seconds since a catch in which the key stayed down.
    pub kept: Option<f32>,
    pub eats: bool,
    /// The same press doesn't go for another one.
    pub spent: bool,
    /// What the flight code needs to know about its prey. Each tick makes it anew.
    #[serde(skip)]
    pub aim: Option<Prey>,
    /// Where the sheep that the player looks at is, and how fast it moves, as long as it is not done. Its fire
    /// needs that.
    #[serde(skip)]
    pub sees: Option<(DVec3, Vec3)>,
}

impl Hunt {
    pub fn press(&mut self, on: bool) {
        if on && !self.wish {
            (self.pressed, self.spent, self.left) = (true, false, TAP);
        }
        self.wish = on;
    }

    pub fn let_go(&mut self) {
        self.drops = true;
    }
}

/// What happens to a sheep that doesn't stand on its own feet. See [`protocol::sheep::Loose`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Loose {
    pub turn: Quat,
    pub velocity: Vec3,
    /// Radians per second around the axes of the world.
    pub spin: Vec3,
    pub held: Option<(EntityId, Limb)>,
    /// From the paw or the jaws to its middle, as those are turned.
    pub off: Vec3,
    pub alive: bool,
    pub gone: f32,
    /// Seconds since someone caught it or let go of it, and who that was.
    pub since: f32,
    pub by: Option<EntityId>,
    /// Seconds on the ground.
    pub lies: f32,
}

impl Loose {
    /// How a sheep begins to hang or to fall.
    pub(crate) fn new(sheep: &Sheep) -> Self {
        let turn = Quat::from_rotation_y(-sheep.yaw);
        Self {
            turn,
            velocity: turn * Vec3::NEG_Z * sheep.pace,
            spin: Vec3::ZERO,
            held: None,
            off: Vec3::ZERO,
            alive: true,
            gone: 0.0,
            since: 0.0,
            by: None,
            lies: 0.0,
        }
    }

    pub fn shown(&self) -> protocol::sheep::Loose {
        let Self { turn, velocity, held, alive, gone, .. } = *self;
        protocol::sheep::Loose { turn, velocity, held, alive, gone }
    }

    /// Turns on for a tick, and swings towards another way to hang.
    fn swing(&mut self, aim: Quat, quick: f32, calm: f32) {
        let dt = TICK as f32;
        let off = aim * self.turn.inverse();
        let off = if off.w < 0.0 { -off } else { off }.to_scaled_axis();
        self.spin = (self.spin + off * (quick * quick * dt)) / (1.0 + 2.0 * calm * quick * dt);
        self.roll();
    }

    fn roll(&mut self) {
        self.spin = self.spin.clamp_length_max(14.0);
        self.turn = (Quat::from_scaled_axis(self.spin * TICK as f32) * self.turn).normalize();
    }

    pub(crate) fn let_go(&mut self, velocity: Vec3) {
        if let Some((by, _)) = self.held.take() {
            (self.by, self.since, self.lies, self.velocity) = (Some(by), 0.0, 0.0, velocity);
        }
    }
}

/// A turn that has these ways up and roughly ahead.
fn upright(up: Vec3, ahead: Vec3) -> Quat {
    let right = ahead.cross(up).normalize_or(Vec3::X);
    Quat::from_mat3(&dragon_core::glam::Mat3::from_cols(right, up, right.cross(up)))
}

impl Sheep {
    pub(crate) fn size(&self) -> f32 {
        self.kind.size()
    }

    /// From between its feet to the middle of its trunk.
    pub(crate) fn above(&self) -> DVec3 {
        let turn = self.loose.as_ref().map_or(Quat::IDENTITY, |loose| loose.turn);
        (turn * Vec3::Y * (MIDDLE * self.size())).as_dvec3()
    }

    pub(crate) fn middle(&self) -> DVec3 {
        self.position + self.above()
    }

    /// Whether nothing holds it up.
    pub(crate) fn falls(&self) -> bool {
        self.loose.as_ref().is_some_and(|loose| loose.held.is_none() && loose.lies == 0.0)
    }

    pub(crate) fn held(&self) -> Option<(EntityId, Limb)> {
        self.loose.as_ref().and_then(|loose| loose.held)
    }

    /// How fast it moves, and where to.
    pub(crate) fn moves(&self) -> Vec3 {
        self.loose.as_ref().map_or_else(|| Quat::from_rotation_y(-self.yaw) * Vec3::NEG_Z * self.pace, |loose| loose.velocity)
    }

    /// As a dragon sees it that wants to catch it.
    pub(crate) fn prey(&self, land: &Land, hunting: &Hunting) -> Prey {
        let at = self.middle();
        let wet = land.island.water(at.x, at.z).is_some_and(|level| f64::from(level) > self.position.y + 0.3);
        Prey {
            at,
            velocity: self.moves(),
            falls: self.falls(),
            thick: THICK * self.size(),
            mass: hunting.weighs(self.kind),
            ground: if wet { Vec3::Y } else { land.island.normal(at.x, at.z) },
        }
    }

    /// Hangs in a paw or in the jaws, that are `at` a place and turned in some way.
    pub(crate) fn hang(&mut self, hunting: &Hunting, dragon: &Dragon, anatomy: &Anatomy) {
        let (size, dt) = (self.size(), TICK as f32);
        let before = self.middle();
        let above = MIDDLE * size;
        let Some(loose) = &mut self.loose else { return };
        let Some((_, limb)) = loose.held else { return };
        let (at, turn) = dragon.hold(anatomy, limb);
        let [turned, gone] = if limb == Limb::Jaws { dragon.grasp.swallowed(anatomy) } else { [0.0; 2] };
        loose.gone = gone;
        loose.since += dt;
        loose.alive &= loose.since < hunting.struggles * if limb == Limb::Jaws { 0.5 } else { 1.0 };

        // It slides to where it hangs well, and on into the throat.
        let rest = match limb {
            Limb::Jaws => Vec3::Z * LONG * size * (1.0 * gone - 0.25 * turned),
            _ => Vec3::NEG_Y * (0.8 * THICK * size),
        };
        loose.off += (rest - loose.off) * (1.0 - (-7.0 * dt / anatomy.pace).exp());
        let middle = dragon.position + (at + turn * loose.off).as_dvec3();
        let velocity = ((middle - before) / TICK).as_vec3();
        let pull = (velocity - loose.velocity) / dt;
        loose.velocity = velocity;

        let (quick, calm) = SWINGS[usize::from(limb == Limb::Jaws)];
        let aim = if limb == Limb::Jaws {
            // Crosswise first, and then with its nose to the throat.
            let side = if (loose.turn * Vec3::NEG_Z).dot(turn * Vec3::X) > 0.0 { 1.0 } else { -1.0 };
            let part = lerp(0.5, 1.0, turned);
            turn * Quat::from_rotation_y(-side * part * std::f32::consts::PI)
        } else {
            // It hangs down, and trails behind when the dragon speeds up, turns or flies fast.
            let wind = velocity * (velocity.length() * 0.0035);
            let up = (Vec3::Y * GRAVITY + pull.clamp_length_max(2.0 * GRAVITY) + wind).normalize_or(Vec3::Y);
            upright(up, turn * Vec3::NEG_Z)
        };
        loose.swing(aim, quick / size.sqrt(), calm);
        self.position = middle - (loose.turn * Vec3::Y * above).as_dvec3();
    }

    /// Falls, hits something, slides and lies there. One that still lives gets up and runs.
    pub(crate) fn fall(&mut self, land: &Land, hunting: &Hunting) {
        let (size, dt) = (self.size(), TICK as f32);
        let mut p = self.middle();
        let Some(loose) = &mut self.loose else { return };
        loose.since += dt;
        if loose.lies > 4.0 && loose.velocity.length() < 0.05 {
            loose.lies += dt;
            return;
        }
        let place = Place { island: &land.island, trunks: &land.trunks, at: p, caved: land.island.in_cave(p) };
        loose.velocity.y -= GRAVITY * dt;
        loose.velocity *= 1.0 - AIR * loose.velocity.length() * dt;
        p += (loose.velocity * dt).as_dvec3();
        let thick = THICK * size;
        if let Some((far, out)) = place.wall(p)
            && far < thick
        {
            p += (out * (thick - far)).as_dvec3();
            loose.velocity -= out * (1.2 * loose.velocity.dot(out).min(0.0));
        }

        let floor = place.floor(p);
        let water = place.water(p).filter(|&level| level > floor.height + 0.3);
        let (level, up) = water.map_or((floor.height, floor.up), |level| (level, Vec3::Y));
        // On its side it lies lower than on its feet.
        let stands = (loose.turn * Vec3::Y).dot(up);
        let high = match water {
            Some(_) => 0.2 * thick,
            None => lerp(thick, MIDDLE * size, stands.max(0.0).powi(2)),
        };
        if p.y < level + f64::from(high) {
            p.y = level + f64::from(high);
            let into = -loose.velocity.dot(up);
            // Sheep that fall into the sea don't come back.
            loose.alive &= into < hunting.deadly && water.is_none();
            loose.velocity += up * (1.15 * into.max(0.0));
            let along = loose.velocity - up * loose.velocity.dot(up);
            let brakes = if water.is_some() { 1.5 * along.length() } else { 0.6 * GRAVITY } * dt;
            loose.velocity -= along.normalize_or_zero() * brakes.min(along.length());
            loose.lies += dt;
            // It comes to lie on its side, or on its feet.
            let side = loose.turn * Vec3::X;
            let now = if loose.alive { loose.turn * Vec3::Y } else { side * if side.dot(up) < 0.0 { -1.0 } else { 1.0 } };
            let aim = Quat::from_rotation_arc(now, up) * loose.turn;
            loose.spin += up.cross(along) * (1.5 * dt / thick);
            loose.swing(aim, 6.0 / size.sqrt(), 0.6);
            if loose.alive && stands > 0.96 && along.length() < 1.5 && loose.lies > 0.4 {
                let ahead = loose.turn * Vec3::NEG_Z;
                (self.yaw, self.way) = (ahead.x.atan2(-ahead.z), ahead.x.atan2(-ahead.z));
                (self.doing, self.left, self.pace) = (Doing::Flee, 3.0, 0.0);
                self.position = p.with_y(level);
                self.loose = None;
                return;
            }
        } else {
            loose.lies = 0.0;
            loose.spin *= 1.0 - 0.3 * dt;
            loose.roll();
        }
        self.position = p - (loose.turn * Vec3::Y * (MIDDLE * size)).as_dvec3();
    }
}
