//! Fights: who hits whom, and how much that hurts.
//!
//! Everybody has 100 points of health, and every attack has a number for its damage. What is heavier hurts what is
//! lighter a little more, and some parts of a body are softer than others. That is all: a hit never throws anybody
//! off its way, so each player can go on flying before the server has said what happened. Bodies that touch only glide
//! apart.
//!
//! How a body bites, throws itself aside and flinches is the business of [`flight::strike`], and what its claws do is that
//! of [`flight::rake`]. The systems `aim`, `meet`,
//! `hurl` and `scorch` say when.

use std::sync::OnceLock;

use bevy_ecs::prelude::*;
use defs::{Biting, Clawing, CrashHarm, Dodging, FireBreath, FireHarm, Fireball, Healing, Roaring};
use dragon_core::glam::{DVec3, Vec3, Vec3A};
use dragon_core::{EntityId, TICK};
use flight::anatomy::CHEST;
use flight::grapple::line;
use flight::strike::{Piece, REACHES, closest};
use flight::{Intent as Wish, Mark, Mode, Part};
use protocol::combat::{self, Bite, Blow, Claws, Clinch, Scratch};

use crate::Id;
use crate::body::Body;
use crate::components::{BreathReserve, Fighter};
use crate::grapple::Grip;

/// Points that everybody has.
pub(crate) const HEALTH: f32 = 100.0; // fixed: what the ontology means by points of health
/// Seconds since something that never happened.
const LONG_AGO: f32 = 1e6; // fixed: longer than any fight
/// How far a dragon reaches around its position with all it has, in sizes.
pub(crate) const LONG: f32 = 8.5; // fixed: follows from the shape of the model
/// How thick a trunk is, in sizes. Others stay out of it.
const TRUNK: f32 = 0.62; // fixed: follows from the shape of the model
/// How far from its hips all of a trunk is, in sizes.
const NEAR: f32 = 3.5; // fixed: follows from the shape of the model
/// Two that are inside each other glide apart by this share of that in a tick, and neither moves more than so many
/// metres.
const APART: f32 = 0.5;
const GLIDES: f32 = 0.3; // fixed: too little to see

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
            swipe: false,
            swiped: false,
            roars: false,
            hoarse: 0.0,
            dodge: None,
            charges: false,
            throws_at: None,
            life: 1.0,
            beaten: false,
            foe: None,
            harmed_by: None,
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

    /// The same for its claws.
    pub fn swipe(&mut self, on: bool) {
        self.swiped |= on && !self.swipe;
        self.swipe = on;
    }

    /// Wants to throw itself aside.
    pub fn throw(&mut self, way: Vec3) {
        self.dodge = way.is_finite().then_some(way);
    }

    /// Charges a ball of fire for a place, or lets go of it.
    pub fn hurl(&mut self, at: Option<DVec3>) {
        self.charges = at.is_some_and(|at| at.is_finite());
        self.throws_at = at.filter(|at| at.is_finite()).or(self.throws_at);
    }

    pub fn shown(
        &self,
        (biting, clawing, dodging, fire, ball): (&Biting, &Clawing, &Dodging, &FireBreath, &Fireball),
        Body { dragon, anatomy, .. }: &Body,
        breath: &BreathReserve,
        clinch: Option<Clinch>,
    ) -> combat::Fight {
        let fight = &dragon.fight;
        let doing = |winds: bool, lunges: bool| match (winds, lunges) {
            (true, _) => Bite::Winds,
            (_, true) => Bite::Lunges,
            _ => Bite::Rest,
        };
        let bite = doing(fight.winds(), fight.lunges());
        let rides = clinch.is_some_and(|clinch| clinch.holds && clinch.side == combat::Side::Back);
        let claws = Claws {
            bite: doing(fight.rake.winds(anatomy), fight.rake.cuts(anatomy)),
            // Whoever has just got on a back can use them there at once.
            ready: fight.rake.ready(clawing.claw_again_seconds),
            costs: if rides { clawing.rake_costs } else { clawing.claw_costs },
        };
        let Self { life, beaten, foe, calls, blow, .. } = *self;
        let (ready, rested) = (fight.ready(biting.bite_again_seconds), fight.rested(dodging, anatomy));
        let hurls = fight.hurl.way() * fight.hurl.grown();
        // A full one also needs enough fire, and a little more than that after it had none left.
        let costs = if breath.recharging(fire) { ball.ball_costs.max(fire.restarts_at) } else { ball.ball_costs };
        let loads = fight.hurl.ready(ball.ball_again_seconds).min(if costs > 0.0 { breath.fuel / costs } else { 1.0 });
        let (burns, snaps) = (self.burns_for > 0.0, fight.snaps());
        combat::Fight { life, beaten, burns, bite, ready, claws, snaps, rested, hurls, loads, foe, calls, blow, clinch }
    }

    /// Something hits a part of it at a place, from the position of the dragon.
    pub fn struck(&mut self, by: EntityId, part: Part, at: Vec3, harm: f32, scratch: Option<Scratch>) {
        self.hurt(harm);
        (self.foe, self.harmed_by) = (Some(by), Some(by));
        let count = self.blow.map_or(0, |old| old.count) + 1;
        self.blow = Some(Blow { count, by, part, at, harm, scratch });
    }

    /// Fire catches it, and it burns for a while. Both weights are in kilograms.
    pub fn kindled(&mut self, (fire, healing): (&FireHarm, &Healing), by: EntityId, from: f32, to: f32) {
        self.scorches = harm(healing, fire.burning_damage, from, to);
        self.burns_for = if self.beaten { 0.0 } else { fire.burning_seconds };
        (self.foe, self.harmed_by) = (Some(by), Some(by));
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

    /// Roars if its player wants that, and has the breath for it.
    pub fn speaks(&mut self, rules: &Roaring) {
        self.hoarse = (self.hoarse - TICK as f32).max(0.0);
        if std::mem::take(&mut self.roars) && self.hoarse == 0.0 {
            self.hoarse = rules.roar_again_seconds;
            self.calls += 1;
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
            self.harmed_by = None;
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
    pieces: OnceLock<Vec<Piece>>,
}

impl<'a> Shape<'a> {
    pub fn new(rules: &Dodging, entity: Entity, id: EntityId, body: &'a Body, beaten: bool) -> Self {
        Self { entity, id, body, beaten, slips: body.dragon.fight.slips(rules, &body.anatomy), pieces: OnceLock::new() }
    }

    pub fn pieces(&self) -> &[Piece] {
        let Body { anatomy, dragon, .. } = self.body;
        self.pieces.get_or_init(|| dragon.pieces(anatomy, &dragon.places(anatomy)))
    }
}

/// What the jaws of a dragon would close around, or what its claws would catch on.
pub(crate) struct Target {
    pub entity: Entity,
    pub id: EntityId,
    pub part: Part,
    pub piece: usize,
    pub at: DVec3,
    velocity: Vec3,
}

/// Whom jaws or claws that reach so far go for: whoever is in reach and closest to where the player looks, or else whoever
/// is right in front of the dragon. `wide` says how far beside that somebody can be, all in sizes.
pub(crate) fn mark(own: &Shape, look: Vec3, reach: f32, wide: [f32; 2], shapes: &[Shape]) -> Option<Mark> {
    let Body { anatomy, dragon, .. } = own.body;
    let throat = dragon.throat(anatomy);
    let near = |way: Vec3, wide: f32| {
        let line = [Vec3A::ZERO, Vec3A::from(way) * (reach * anatomy.size)];
        nearest(own, throat, line, wide, shapes.iter())
    };
    let target = near(look, wide[0]).or_else(|| near(dragon.ahead(), wide[1]))?;
    Some(Mark { at: target.at, velocity: target.velocity })
}

// fixed: the lower half of the leg and a little more, and how much farther claws find somebody whom it holds anyway
/// What the claws of a swipe catch on right now. Whoever dodges at the right moment is not among that, unless it is `held`.
pub(crate) fn clawed(rules: &Clawing, own: &Shape, shapes: &[Shape], held: bool) -> Option<Target> {
    let Body { anatomy, dragon, .. } = own.body;
    let rake = &dragon.fight.rake;
    let places = dragon.places(anatomy);
    let shoulder = places.point(CHEST, anatomy.hips[rake.paw()] - anatomy.hinges[CHEST].at);
    let paw = (dragon.legs.feet[rake.paw()].at - dragon.position).as_vec3a() - shoulder;
    // Whoever holds somebody doesn't miss.
    let wide = rules.claw_wide * if held && rake.passes(anatomy) { 5.0 } else { 1.0 };
    let shapes = shapes.iter().filter(|shape| held || !shape.slips);
    nearest(own, dragon.position + shoulder.as_dvec3(), [paw * 0.4, paw * 1.1], wide, shapes)
}

// fixed: how much farther a rake turns the body around than a swipe
/// Claws go over a part of a dragon at some place, from its position, and pull it along. `both` is for a rake with both paws.
pub(crate) fn scratched(
    Body { anatomy, dragon, .. }: &mut Body,
    fighter: &mut Fighter,
    by: EntityId,
    (part, body): (Part, usize),
    (at, way): (Vec3, Vec3A),
    (harm, both): (f32, bool),
) {
    let places = dragon.places(anatomy);
    let way = way.normalize_or(Vec3A::NEG_Y);
    dragon.recoils(anatomy, &places, body, at.into(), way, if both { 1.8 } else { 1.2 });
    let scratch = Scratch { body: body as u8, along: way.into(), both };
    fighter.struck(by, part, at, harm, Some(scratch));
}

// fixed: the front of the mouth
/// What the jaws of a dragon close around right now. Whoever dodges at the right moment is not among that, unless it is
/// `held`.
pub(crate) fn bitten(rules: &Biting, own: &Shape, shapes: &[Shape], held: bool) -> Option<Target> {
    let Body { anatomy, dragon, .. } = own.body;
    let throat = dragon.throat(anatomy);
    let jaws = (dragon.jaws(anatomy) - throat).as_vec3a();
    nearest(own, throat, [jaws * 0.7, jaws], rules.bite_wide, shapes.iter().filter(|shape| held || !shape.slips))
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
/// little. It hurts nobody, and changes neither where they fly nor how fast. Two that hold each other stay as they are.
pub(crate) fn keep_apart(all: &mut Query<(Entity, &Id, &Grip, &mut Body, &mut Fighter)>) {
    let trunk = |body: &Body| line(&body.anatomy, &body.dragon.places(&body.anatomy));
    let moves = {
        let mut bodies: Vec<_> =
            all.iter().map(|(entity, id, grip, body, _)| (entity, (id.0, grip.with()), body, OnceLock::new())).collect();
        bodies.sort_by_key(|(_, (id, _), ..)| *id);
        let mut moves: Vec<_> = bodies.iter().map(|(entity, ..)| (*entity, Vec3A::ZERO)).collect();
        for (j, (_, (_, with), b, theirs)) in bodies.iter().enumerate() {
            for (i, (_, (id, _), a, own)) in bodies[..j].iter().enumerate() {
                if *with == Some(*id) {
                    // Their claws keep them where they are.
                    continue;
                }
                let off = (b.dragon.position - a.dragon.position).as_vec3a();
                if off.length() > NEAR * (a.anatomy.size + b.anatomy.size) {
                    continue;
                }
                let (own, theirs) = (own.get_or_init(|| trunk(a)), theirs.get_or_init(|| trunk(b)));
                let thick = TRUNK * (a.anatomy.size + b.anatomy.size);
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
