//! What happens to a sheep that doesn't stand on its own feet: it hangs in a paw or in the jaws, falls, or lies somewhere.

use defs::Carcass;
use dragon_core::glam::{Mat3, Quat, Vec3};
use dragon_core::{EntityId, TICK, lerp};
use flight::anatomy::GRAVITY;
use flight::grasp::AIR;
use flight::{Anatomy, Around, Dragon, Limb};
use protocol::sheep::{Doing, Kind, MIDDLE, THICK, size as size_of};
use serde::{Deserialize, Serialize};

use crate::Land;
use crate::components::{Handling, Mood, Route, SheepIs, Stand};
use crate::place::Place;

/// Metres from the nose to the tail of an adult sheep.
const LONG: f32 = 1.3; // fixed: the length of the model

/// See [`protocol::sheep::Loose`].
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
    pub fn new(stand: &Stand) -> Self {
        let turn = Quat::from_rotation_y(-stand.yaw);
        Self {
            turn,
            velocity: turn * Vec3::NEG_Z * stand.pace,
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
        self.spin = self.spin.clamp_length_max(14.0); // fixed: faster than this it would flicker
        self.turn = (Quat::from_scaled_axis(self.spin * TICK as f32) * self.turn).normalize();
    }

    pub fn let_go(&mut self, velocity: Vec3) {
        if let Some((by, _)) = self.held.take() {
            (self.by, self.since, self.lies, self.velocity) = (Some(by), 0.0, 0.0, velocity);
        }
    }
}

/// A turn that has these ways up and roughly ahead.
fn upright(up: Vec3, ahead: Vec3) -> Quat {
    let right = ahead.cross(up).normalize_or(Vec3::X);
    Quat::from_mat3(&Mat3::from_cols(right, up, right.cross(up)))
}

/// Hangs in a paw or in the jaws, that are `at` a place and turned in some way.
pub(crate) fn hang(rules: &Carcass, kind: Kind, stand: &mut Stand, handling: &mut Handling, dragon: &Dragon, anatomy: &Anatomy) {
    let (size, dt) = (size_of(kind), TICK as f32);
    let before = stand.middle(kind, handling);
    let above = MIDDLE * size;
    let Some(loose) = &mut handling.loose else { return };
    let Some((_, limb)) = loose.held else { return };
    let (at, turn) = dragon.hold(anatomy, limb);
    let [turned, gone] = if limb == Limb::Jaws { dragon.grasp.swallowed(anatomy) } else { [0.0; 2] };
    loose.gone = gone;
    loose.since += dt;
    loose.alive &= loose.since < rules.struggle_seconds * if limb == Limb::Jaws { 0.5 } else { 1.0 };

    // It slides to where it hangs well, and on into the throat.
    let rest = match limb {
        Limb::Jaws => Vec3::Z * LONG * size * (1.0 * gone - 0.25 * turned), // fixed: follows from the shape of the models
        _ => Vec3::NEG_Y * (0.8 * THICK * size),                            // fixed: follows from the shape of the models
    };
    loose.off += (rest - loose.off) * (1.0 - (-rules.settles_quickly * dt / anatomy.pace).exp());
    let middle = dragon.position + (at + turn * loose.off).as_dvec3();
    let velocity = ((middle - before) / TICK).as_vec3();
    let pull = (velocity - loose.velocity) / dt;
    loose.velocity = velocity;

    let (quick, calm) = if limb == Limb::Jaws { (rules.jaws_swing, rules.jaws_calm) } else { (rules.paw_swings, rules.paw_calms) };
    let aim = if limb == Limb::Jaws {
        // Crosswise first, and then with its nose to the throat.
        let side = if (loose.turn * Vec3::NEG_Z).dot(turn * Vec3::X) > 0.0 { 1.0 } else { -1.0 };
        let part = lerp(0.5, 1.0, turned);
        turn * Quat::from_rotation_y(-side * part * std::f32::consts::PI)
    } else {
        // It hangs down, and trails behind when the dragon speeds up, turns or flies fast.
        let wind = velocity * (velocity.length() * rules.trails_in_wind);
        let up = (Vec3::Y * GRAVITY + pull.clamp_length_max(2.0 * GRAVITY) + wind).normalize_or(Vec3::Y);
        upright(up, turn * Vec3::NEG_Z)
    };
    loose.swing(aim, quick / size.sqrt(), calm);
    stand.position = middle - (loose.turn * Vec3::Y * above).as_dvec3();
}

/// Falls, hits something, slides and lies there. One that still lives gets up and runs.
// fixed: how bodies bounce, roll over and come to rest. It only has to look right
pub(crate) fn fall(
    (land, rules): (&Land, &Carcass),
    is: &SheepIs,
    stand: &mut Stand,
    mood: &mut Mood,
    route: &mut Route,
    handling: &mut Handling,
) {
    let (size, dt) = (size_of(is.kind), TICK as f32);
    let mut p = stand.middle(is.kind, handling);
    let Some(loose) = &mut handling.loose else { return };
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
        loose.alive &= into < rules.deadly_speed && water.is_none();
        loose.velocity += up * (1.15 * into.max(0.0));
        let along = loose.velocity - up * loose.velocity.dot(up);
        let brakes = if water.is_some() { 1.5 * along.length() } else { rules.ground_holds * GRAVITY } * dt;
        loose.velocity -= along.normalize_or_zero() * brakes.min(along.length());
        loose.lies += dt;
        // It comes to lie on its side, or on its feet.
        let side = loose.turn * Vec3::X;
        let now = if loose.alive { loose.turn * Vec3::Y } else { side * if side.dot(up) < 0.0 { -1.0 } else { 1.0 } };
        let aim = Quat::from_rotation_arc(now, up) * loose.turn;
        loose.spin += up.cross(along) * (1.5 * dt / thick);
        loose.swing(aim, 6.0 / size.sqrt(), 0.6);
        if loose.alive && stands > 0.96 && along.length() < 1.5 && loose.lies > rules.gets_up_seconds {
            let ahead = loose.turn * Vec3::NEG_Z;
            (stand.yaw, route.way) = (ahead.x.atan2(-ahead.z), ahead.x.atan2(-ahead.z));
            (mood.doing, mood.left, stand.pace) = (Doing::Flee, 3.0, 0.0);
            stand.position = p.with_y(level);
            handling.loose = None;
            return;
        }
    } else {
        loose.lies = 0.0;
        loose.spin *= 1.0 - 0.3 * dt;
        loose.roll();
    }
    stand.position = p - (loose.turn * Vec3::Y * (MIDDLE * size)).as_dvec3();
}
