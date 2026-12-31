//! Fights: who hits whom, and how much that hurts.
//!
//! Everybody has 100 points of health, and every attack has a number for its damage. What is heavier hurts what is
//! lighter a little more, and some parts of a body are softer than others. That is all: a hit never throws anybody
//! off its way, so each player can go on flying before the server has said what happened. Bodies that touch only glide
//! apart.
//!
//! How a body bites, throws itself aside and flinches is the business of [`flight::strike`]. The systems `aim`, `meet` and
//! `scorch` say when.

use std::cell::OnceCell;

use bevy_ecs::prelude::*;
use defs::{Biting, CrashHarm, Dodging, Healing};
use dragon_core::glam::{DVec3, Vec3, Vec3A};
use dragon_core::{EntityId, TICK};
use flight::strike::{Piece, REACHES, closest};
use flight::{Anatomy, Dragon, Intent as Wish, Mark, Mode, Part};
use protocol::combat::{self, Bite};

use crate::Id;
use crate::body::Body;
use crate::breath::Jet;
use crate::components::Fighter;

/// Points that everybody has.
const HEALTH: f32 = 100.0; // fixed: what the ontology means by points of health
/// Seconds since something that never happened.
const LONG_AGO: f32 = 1e6; // fixed: longer than any fight
/// How far a dragon reaches around its position with all it has, in sizes.
const LONG: f32 = 8.5; // fixed: follows from the shape of the model
/// So many pieces of a body are its trunk, from the hips on, and it is so thick, in sizes. Others stay out of it.
const TRUNK: (usize, f32) = (3, 0.62); // fixed: follows from the shape of the model
/// How far from its hips all of a trunk is, in sizes.
const NEAR: f32 = 3.5; // fixed: follows from the shape of the model
/// Two that are inside each other glide apart by this share of that in a tick, and neither moves more than so many
/// metres.
const APART: f32 = 0.5;
const GLIDES: f32 = 0.3; // fixed: too little to see
/// From tail to head, and how thick that is for fire, in sizes.
pub(crate) const CATCHES: ([f32; 2], f32) = ([-1.5, 2.5], 1.3); // fixed: follows from the shape of the model
/// Fire looks for whom it hits only with some of its drops. So many of those are all the heat there is.
const SOME: usize = 3;
const HOT: f32 = 4.0; // fixed: so many drops are always around someone in the middle of a jet

/// The share of its health that somebody loses who flies so fast into something.
// fixed: a little more than at full speed, for the fastest dives
pub(crate) fn crashes(rules: &CrashHarm, hard: f32, water: bool) -> f32 {
    let soft = if water { rules.water_softer } else { 1.0 };
    let full = (rules.crash_full - rules.crash_begins).max(0.01);
    soft * rules.crash_damage / HEALTH * ((hard - rules.crash_begins) / full).clamp(0.0, 1.25)
}

/// How much a hit counts there.
pub(crate) fn soft(rules: &Healing, part: Part) -> f32 {
    match part {
        Part::Head => rules.head_soft,
        Part::Body => rules.body_soft,
        Part::Wing => rules.wing_soft,
        Part::Tail => rules.tail_soft,
    }
}

/// The share of its health that so much damage takes from somebody. Both weights are in kilograms.
pub(crate) fn harm(rules: &Healing, damage: f32, from: f32, to: f32) -> f32 {
    damage / HEALTH * (from / to).powf(rules.weight_counts).clamp(rules.weight_least, rules.weight_most)
}

impl Fighter {
    pub fn new() -> Self {
        Self {
            bite: false,
            tapped: false,
            dodge: None,
            life: 1.0,
            beaten: false,
            foe: None,
            calm: LONG_AGO,
            burns_for: 0.0,
            scorches: 0.0,
            calls: 0,
            blow: None,
            intent: Wish::default(),
        }
    }

    pub fn press(&mut self, on: bool) {
        self.tapped |= on && !self.bite;
        self.bite = on;
    }

    /// Wants to throw itself aside.
    pub fn throw(&mut self, way: Vec3) {
        self.dodge = way.is_finite().then_some(way);
    }

    pub fn shown(&self, (biting, dodging): (&Biting, &Dodging), dragon: &Dragon, anatomy: &Anatomy) -> combat::Fight {
        let fight = &dragon.fight;
        let bite = match (fight.winds(), fight.lunges()) {
            (true, _) => Bite::Winds,
            (_, true) => Bite::Lunges,
            _ => Bite::Rest,
        };
        let Self { life, beaten, foe, calls, blow, .. } = *self;
        let (ready, rested) = (fight.ready(biting.bite_again_seconds), fight.rested(dodging, anatomy));
        combat::Fight { life, beaten, burns: self.burns_for > 0.0, bite, ready, snaps: fight.snaps(), rested, foe, calls, blow }
    }

    pub fn hurt(&mut self, harm: f32) {
        if self.beaten || harm <= 0.0 {
            return;
        }
        self.calm = 0.0;
        self.life -= harm;
        if self.life <= 0.0 {
            (self.life, self.beaten, self.burns_for) = (0.0, true, 0.0);
        }
    }

    /// Burns on, or gets better.
    pub fn goes_on(&mut self, rules: &Healing, mode: Mode) {
        let dt = TICK as f32;
        self.calm = (self.calm + dt).min(LONG_AGO);
        // Water puts it out.
        self.burns_for = if mode == Mode::Water { 0.0 } else { (self.burns_for - dt).max(0.0) };
        if self.burns_for > 0.0 {
            self.hurt(self.scorches * dt);
        }
        if self.beaten {
            self.life += rules.rises_with / rules.rests_seconds * dt;
            self.beaten = self.life < rules.rises_with;
        } else if self.calm > rules.heals_after_seconds {
            self.life = (self.life + dt / rules.heals_seconds).min(1.0);
        }
    }
}

/// A dragon that others can touch.
pub(crate) struct Shape<'a> {
    pub entity: Entity,
    pub id: EntityId,
    pub body: &'a Body,
    pub beaten: bool,
    /// It throws itself aside, so nobody can bite it now.
    slips: bool,
    /// Made when somebody comes close.
    pieces: OnceCell<Vec<Piece>>,
}

impl<'a> Shape<'a> {
    pub fn new(rules: &Dodging, entity: Entity, id: EntityId, body: &'a Body, beaten: bool) -> Self {
        Self { entity, id, body, beaten, slips: body.dragon.fight.slips(rules, &body.anatomy), pieces: OnceCell::new() }
    }

    fn pieces(&self) -> &[Piece] {
        let Body { anatomy, dragon, .. } = self.body;
        self.pieces.get_or_init(|| dragon.pieces(anatomy, &dragon.places(anatomy)))
    }
}

/// What the jaws of a dragon would close around.
pub(crate) struct Target {
    pub entity: Entity,
    pub id: EntityId,
    pub part: Part,
    pub piece: usize,
    pub at: DVec3,
    velocity: Vec3,
}

/// Whom the jaws of a dragon go for: whoever is in reach and closest to where its player looks, or else whoever is
/// right in front of it.
pub(crate) fn mark(rules: &Biting, own: &Shape, look: Vec3, shapes: &[Shape]) -> Option<Mark> {
    let Body { anatomy, dragon, .. } = own.body;
    let throat = dragon.throat(anatomy);
    let near = |way: Vec3, wide: f32| {
        let line = [Vec3A::ZERO, Vec3A::from(way) * (REACHES * anatomy.size)];
        nearest(own, throat, line, wide, shapes.iter())
    };
    let target = near(look, rules.bite_helps_within).or_else(|| near(dragon.ahead(), rules.bite_front_within))?;
    Some(Mark { at: target.at, velocity: target.velocity })
}

// fixed: the front of the mouth
/// What the jaws of a dragon close around right now. Whoever dodges at the right moment is not among that.
pub(crate) fn bitten(rules: &Biting, own: &Shape, shapes: &[Shape]) -> Option<Target> {
    let Body { anatomy, dragon, .. } = own.body;
    let throat = dragon.throat(anatomy);
    let jaws = (dragon.jaws(anatomy) - throat).as_vec3a();
    nearest(own, throat, [jaws * 0.7, jaws], rules.bite_wide, shapes.iter().filter(|shape| !shape.slips))
}

// fixed: how much more a trunk counts than a wing, and how deep teeth go
/// The skin that is closest to a line, and no farther from it than `wide` sizes. The line is seen from the throat.
fn nearest<'a>(own: &Shape, throat: DVec3, line: [Vec3A; 2], wide: f32, shapes: impl Iterator<Item = &'a Shape<'a>>) -> Option<Target> {
    let size = own.body.anatomy.size;
    let mut best: Option<(f32, Target)> = None;
    for shape in shapes.filter(|shape| shape.id != own.id && !shape.beaten) {
        let off = (shape.body.dragon.position - throat).as_vec3a();
        if off.length() > LONG * shape.body.anatomy.size + 1.5 * REACHES * size {
            continue;
        }
        for piece in shape.pieces() {
            let (on, there) = closest(line, piece.ends.map(|end| end + off));
            let gap = on.distance(there) - piece.radius;
            // Trunk and head count a little more than wings.
            let far = gap.max(0.0) + if piece.part == Part::Wing { 0.4 * size } else { 0.0 };
            if gap < wide * size && best.as_ref().is_none_or(|(least, _)| far < *least) {
                // Teeth go into the skin, not to the bones.
                let at = throat + (there + (on - there).clamp_length_max(0.6 * piece.radius)).as_dvec3();
                let velocity = shape.body.dragon.velocity;
                best = Some((far, Target { entity: shape.entity, id: shape.id, part: piece.part, piece: piece.body, at, velocity }));
            }
        }
    }
    best.map(|(_, target)| target)
}

/// Trunks that are inside each other glide apart, and the lighter one moves more. That only moves them a
/// little. It hurts nobody, and changes neither where they fly nor how fast.
pub(crate) fn keep_apart(all: &mut Query<(Entity, &Id, &mut Body, &mut Fighter)>) {
    let moves = {
        let mut bodies: Vec<_> = all.iter().map(|(entity, id, body, _)| (entity, id.0, body, OnceCell::new())).collect();
        bodies.sort_by_key(|(_, id, ..)| *id);
        let mut moves: Vec<_> = bodies.iter().map(|(entity, ..)| (*entity, Vec3A::ZERO)).collect();
        for (j, (_, _, b, theirs)) in bodies.iter().enumerate() {
            for (i, (_, _, a, own)) in bodies[..j].iter().enumerate() {
                let off = (b.dragon.position - a.dragon.position).as_vec3a();
                if off.length() > NEAR * (a.anatomy.size + b.anatomy.size) {
                    continue;
                }
                let (own, theirs) = (own.get_or_init(|| trunk(a)), theirs.get_or_init(|| trunk(b)));
                let thick = TRUNK.1 * (a.anatomy.size + b.anatomy.size);
                let pairs = own.windows(2).flat_map(|own| theirs.windows(2).map(move |theirs| (own, theirs)));
                let gaps = pairs.map(|(own, theirs)| closest([own[0], own[1]], [off + theirs[0], off + theirs[1]]));
                let near = gaps.min_by(|(a, b), (c, d)| a.distance_squared(*b).total_cmp(&c.distance_squared(*d)));
                let Some((on, there)) = near else { continue };
                let deep = thick - on.distance(there);
                if deep <= 0.0 {
                    continue;
                }
                let mut away = (there - on).normalize_or(off.normalize_or(Vec3A::Y));
                if a.dragon.mode == Mode::Ground || b.dragon.mode == Mode::Ground {
                    away = away.with_y(0.0).normalize_or(Vec3A::X);
                }
                let part = away * (APART * deep / (a.anatomy.mass + b.anatomy.mass));
                moves[i].1 -= part * b.anatomy.mass;
                moves[j].1 += part * a.anatomy.mass;
            }
        }
        moves
    };
    for (entity, moved) in moves.into_iter().filter(|(_, moved)| *moved != Vec3A::ZERO) {
        if let Ok((.., mut body, _)) = all.get_mut(entity) {
            body.dragon.position += moved.clamp_length_max(GLIDES).as_dvec3();
        }
    }
}

/// The line through a trunk as it bends right now, from the position of the dragon.
fn trunk(Body { anatomy, dragon, .. }: &Body) -> [Vec3A; TRUNK.0 + 1] {
    let places = dragon.places(anatomy);
    let end = |i: usize, way: f32| {
        let tube = &anatomy.tubes[i];
        places.point(tube.body, tube.middle + tube.along * (0.5 * way * tube.length))
    };
    std::array::from_fn(|i| if i == 0 { end(0, -1.0) } else { end(i - 1, 1.0) })
}

/// How much of a jet hits somebody, from 0 to 1.
pub(crate) fn heat(jet: &Jet, body: &Body) -> f32 {
    let (size, dragon) = (body.anatomy.size, &body.dragon);
    let (ends, thick) = CATCHES;
    let ends = ends.map(|end| Vec3A::from(dragon.ahead()) * (end * size));
    let thick = thick * size;
    let inside = jet.drops.iter().step_by(SOME).filter(|drop| {
        let to = (drop.at - dragon.position).as_vec3a();
        let line = ends[1] - ends[0];
        let along = ((to - ends[0]).dot(line) / line.length_squared()).clamp(0.0, 1.0);
        to.distance_squared(ends[0] + line * along) < thick * thick
    });
    (inside.count() as f32 / HOT).min(1.0)
}
