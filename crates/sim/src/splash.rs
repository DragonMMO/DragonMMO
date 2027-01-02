//! What happens where the breath of a dragon hits another one: most drops cling to it and burn there, and some glance
//! off and fall.
//!
//! All of it follows from the poses in a snapshot, so a client finds the same as the simulation. See [`crate::breath`].

use dragon_core::glam::{DVec3, Vec3, Vec3A};
use dragon_core::{EntityId, TICK};
use flight::strike::Piece;
use flight::{Anatomy, Hide, Mode, Part, Pose};
use serde::{Deserialize, Serialize};

use crate::breath::Drop;
use crate::combat::LONG;
use crate::together::together;

/// The share of the drops that glance off when they hit straight on, and how much that grows until they only graze.
const GLANCES: (f32, f32) = (0.15, 0.6); // fixed: about how burning oil sticks to skin
/// The share of their speed that those keep along the skin, and how fast they leave it.
const KEEPS: f32 = 0.45; // fixed: about how burning oil slides over skin
const LEAVES: f32 = 0.1; // fixed: about how burning oil slides over skin
/// Metres that a drop and a dragon never move towards each other in a tick.
const SLACK: f64 = 3.0; // fixed: faster than any dive

/// What a drop has met on its way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Met {
    #[default]
    Nobody,
    /// It burns on a dragon, at a place as the body of that piece sees it. See [`flight::hide`].
    Clings { to: EntityId, piece: u8, at: Vec3 },
    /// It has hit somebody and is in the air again.
    Glanced,
}

impl Drop {
    /// Whether it burns on somebody.
    pub fn clings(&self) -> bool {
        matches!(self.met, Met::Clings { .. })
    }
}

/// A drop has just hit somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub on: EntityId,
    /// Which piece of that dragon, and what that belongs to.
    pub piece: usize,
    pub body: usize,
    pub part: Part,
    /// From the position of the dragon that was hit.
    pub at: Vec3,
    /// Out of its skin.
    pub out: Vec3,
    /// How the drop came, as the dragon that was hit sees it.
    pub velocity: Vec3,
    /// How old the drop was.
    pub age: f32,
}

/// A dragon that fire may hit in this tick.
#[derive(Clone, Debug)]
pub struct Target {
    pub id: EntityId,
    pub hide: Hide,
    at: DVec3,
    velocity: Vec3,
    /// Nothing burns on whoever swims.
    wet: bool,
}

/// All of those but the one that breathes.
#[derive(Clone, Copy)]
pub struct Others<'a> {
    pub me: EntityId,
    pub all: &'a [Target],
}

/// The box around some drops.
pub(crate) fn around(drops: &[Drop]) -> Option<[DVec3; 2]> {
    let first = drops.first()?.at;
    Some(drops.iter().fold([first; 2], |[low, high], drop| [low.min(drop.at), high.max(drop.at)]))
}

fn reaches([low, high]: [DVec3; 2], at: DVec3, wide: f64) -> bool {
    at.cmpge(low - wide).all() && at.cmple(high + wide).all()
}

impl Target {
    /// The dragons that any of these jets can reach. All of them are given with who breathes and what is around the
    /// drops.
    pub fn all(jets: &[(EntityId, [DVec3; 2])], mut dragons: Vec<(EntityId, &Anatomy, Pose, Vec3)>) -> Vec<Self> {
        dragons.retain(|(id, anatomy, pose, _)| {
            let wide = f64::from(LONG * anatomy.size) + SLACK;
            jets.iter().any(|(from, jet)| from != id && reaches(*jet, pose.position, wide))
        });
        // Always in the same order, also after a save was read.
        dragons.sort_by_key(|dragon| dragon.0);
        let new = |(id, anatomy, pose, velocity): &(EntityId, &Anatomy, Pose, Vec3)| Self {
            id: *id,
            hide: Hide::new(anatomy, pose),
            at: pose.position,
            velocity: *velocity,
            wet: pose.mode == Mode::Water,
        };
        together(&dragons, 8, new)
    }

    fn seen(&self, at: DVec3) -> Vec3A {
        (at - self.at).as_vec3a()
    }
}

impl<'a> Others<'a> {
    /// Those that drops in a box can reach.
    pub(crate) fn near(self, drops: &[Drop]) -> Vec<&'a Target> {
        let Some(jet) = around(drops) else { return Vec::new() };
        let close = |target: &&Target| {
            let way = jet.map(|corner| target.seen(corner));
            target.id != self.me && target.hide.near(way, SLACK as f32)
        };
        self.all.iter().filter(close).collect()
    }
}

/// Those of them that anything in a box can hit that is so wide.
pub(crate) fn close<'a>(near: &[&'a Target], [low, high]: [DVec3; 2], wide: f32) -> impl Iterator<Item = &'a Target> {
    near.iter().copied().filter(move |target| {
        // Seen from a dragon, the box goes the way back that the dragon went in this tick, see [`hits`].
        let moves = Vec3A::from(target.velocity) * TICK as f32;
        let way = [target.seen(low) + moves.min(Vec3A::ZERO), target.seen(high) + moves.max(Vec3A::ZERO)];
        target.hide.near(way, wide + 0.01) // fixed: numbers are rounded
    })
}

/// A drop that clings to somebody goes where that one goes. False once there is nothing left to cling to.
pub(crate) fn carried(drop: &mut Drop, near: &[&Target]) -> bool {
    let Met::Clings { to, piece, at } = drop.met else { return true };
    let Some(target) = near.iter().find(|target| target.id == to) else { return false };
    drop.at = target.at + Vec3::from(target.hide.point(piece.into(), at)).as_dvec3();
    drop.velocity = target.velocity;
    if target.wet {
        drop.met = Met::Glanced;
    }
    true
}

// fixed: too slow to say where it goes
/// Lets a drop hit whoever is in its way, after it has flown from a place to where it is now. `room` is how thick it is,
/// and `lucky` a number from 0 to 1.
pub(crate) fn hits(drop: &mut Drop, from: DVec3, near: &[&Target], room: f32, lucky: f32) -> Option<Contact> {
    if drop.met != Met::Nobody {
        return None;
    }
    let dt = TICK as f32;
    let hit = |target: &&Target| {
        // The way that it flew as this dragon sees it, which has moved as well.
        let from = target.seen(from) + Vec3A::from(target.velocity) * dt;
        target.hide.hit([from, target.seen(drop.at)], room).map(|hit| (from.distance_squared(hit.at), hit))
    };
    let all = near.iter().filter_map(|target| hit(target).map(|(far, hit)| (far, hit, *target)));
    let (_, hit, target) = all.min_by(|a, b| a.0.total_cmp(&b.0))?;
    let (at, out) = (Vec3::from(hit.at), Vec3::from(hit.out));
    let velocity = drop.velocity - target.velocity;
    let Piece { part, body, .. } = target.hide.pieces[hit.piece];
    let contact = Contact { on: target.id, piece: hit.piece, body, part, at, out, velocity, age: drop.age };
    drop.at = target.at + at.as_dvec3();
    let straight = (velocity.dot(out).abs() / velocity.length().max(1e-3)).min(1.0);
    if target.wet || lucky < GLANCES.0 + GLANCES.1 * (1.0 - straight) {
        let along = velocity - out * velocity.dot(out);
        drop.velocity = target.velocity + along * KEEPS + out * (velocity.length() * LEAVES);
        drop.met = Met::Glanced;
    } else {
        drop.velocity = target.velocity;
        drop.met = Met::Clings { to: target.id, piece: hit.piece as u8, at: target.hide.local(hit.piece, hit.at) };
    }
    Some(contact)
}
