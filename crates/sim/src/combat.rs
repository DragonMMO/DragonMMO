//! Fights: who hits whom, and how much that hurts.
//!
//! Everybody has 100 points of health, and every attack has a number for its damage. What is heavier hurts what is
//! lighter a little more, and some parts of a body are softer than others. That is all: a hit never throws anybody
//! off its way, so each player can go on flying before the server has said what happened. Bodies that touch only glide
//! apart.
//!
//! How a body bites, throws itself aside and flinches is the business of [`flight::strike`].

use std::cell::OnceCell;

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec3, Vec3, Vec3A};
use dragon_core::{EntityId, TICK};
use flight::grapple::line;
use flight::strike::{Piece, REACHES, closest};
use flight::{Dragon, Intent, Mark, Mode, Part, Throw};
use protocol::combat::{self, Bite, Blow, Clinch};
use serde::{Deserialize, Serialize};

use crate::breath::{Breath, Jet, Spray};
use crate::fireball::Hurling;
use crate::grapple::{self, Grappling, Grip};
use crate::{Body, Clock, Id, Wish};

pub(crate) const HEALTH: f32 = 100.0;
/// Seconds before the jaws are ready from which on a press counts.
const EARLY: f32 = 0.4;
/// How far a dragon reaches around its position with all it has, in sizes.
pub(crate) const LONG: f32 = 8.5;
/// How far away someone still counts as whom it fights, in sizes, and from where on its eyes go there.
const LEAVES: f32 = 400.0;
const WATCHES: f32 = 45.0;
/// How thick a trunk is, in sizes. Others stay out of it.
const TRUNK: f32 = 0.62;
/// How far from its hips all of a trunk is, in sizes.
const NEAR: f32 = 3.5;
/// Two that are inside each other glide apart by this share of that in a tick, and neither moves more than so many
/// metres.
const APART: f32 = 0.5;
const GLIDES: f32 = 0.3;
/// From tail to head, and how thick that is for fire, in sizes.
const CATCHES: ([f32; 2], f32) = ([-1.5, 2.5], 1.3);
/// Fire looks for whom it hits only in each of so many ticks, and only with some of its drops. So many of those
/// are all the heat there is.
const LOOKS: u64 = 4;
const SOME: usize = 3;
const HOT: f32 = 4.0;

/// The numbers in `assets/data/combat.ron`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Resource)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub bite: Biting,
    pub fire: Burning,
    pub fireball: Hurling,
    pub grapple: Grappling,
    pub crash: Crashing,
    pub weight: f32,
    pub limits: (f32, f32),
    pub head: f32,
    pub body: f32,
    pub wing: f32,
    pub tail: f32,
    pub calm: f32,
    pub heals: f32,
    pub rests: f32,
    pub rises: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Biting {
    pub damage: f32,
    pub again: f32,
    pub helps: f32,
    pub front: f32,
    pub wide: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Burning {
    pub damage: f32,
    pub after: f32,
    pub lasts: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crashing {
    pub from: f32,
    pub to: f32,
    pub damage: f32,
    pub water: f32,
    pub leaves: f32,
}

impl Crashing {
    /// The share of its health that it loses when it flies so fast into something.
    fn harm(&self, hard: f32, water: bool) -> f32 {
        let soft = if water { self.water } else { 1.0 };
        soft * self.damage / HEALTH * ((hard - self.from) / (self.to - self.from)).clamp(0.0, 1.25)
    }
}

impl Rules {
    /// How much a hit counts there.
    pub fn soft(&self, part: Part) -> f32 {
        match part {
            Part::Head => self.head,
            Part::Body => self.body,
            Part::Wing => self.wing,
            Part::Tail => self.tail,
        }
    }

    /// The share of its health that so much damage takes from somebody. Both weights are in kilograms.
    pub(crate) fn harm(&self, damage: f32, from: f32, to: f32) -> f32 {
        damage / HEALTH * (from / to).powf(self.weight).clamp(self.limits.0, self.limits.1)
    }
}

/// How a dragon is doing in a fight, and what its player wants there.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Fighter {
    /// Whether the key is down. A press shorter than a tick counts too.
    bite: bool,
    tapped: bool,
    snap: Option<Vec3>,
    /// Whether a ball of fire should grow between its jaws, and where that should go.
    charges: bool,
    hurl: Option<DVec3>,
    /// The share of its health that is left.
    pub life: f32,
    pub beaten: bool,
    pub foe: Option<EntityId>,
    /// Seconds since something hurt it.
    calm: f32,
    /// Seconds for which it still burns, and how much health that takes in a second.
    burns: f32,
    scorches: f32,
    pub calls: u32,
    blow: Option<Blow>,
    /// What the flight code needs to know. Each tick makes it anew.
    #[serde(skip)]
    pub intent: Intent,
}

impl Default for Fighter {
    fn default() -> Self {
        Self {
            bite: false,
            tapped: false,
            snap: None,
            charges: false,
            hurl: None,
            life: 1.0,
            beaten: false,
            foe: None,
            calm: 1e6,
            burns: 0.0,
            scorches: 0.0,
            calls: 0,
            blow: None,
            intent: Intent::default(),
        }
    }
}

impl Fighter {
    pub fn press(&mut self, on: bool) {
        self.tapped |= on && !self.bite;
        self.bite = on;
    }

    pub fn snap(&mut self, way: Vec3) {
        self.snap = way.is_finite().then_some(way);
    }

    /// Charges a ball of fire for a place, or lets go of it.
    pub fn hurl(&mut self, at: Option<DVec3>) {
        self.charges = at.is_some_and(|at| at.is_finite());
        self.hurl = at.filter(|at| at.is_finite()).or(self.hurl);
    }

    /// The place that its ball of fire is for.
    pub fn throws_at(&self) -> Option<DVec3> {
        self.hurl
    }

    /// Seconds since something hurt it.
    pub fn calm(&self) -> f32 {
        self.calm
    }

    pub fn shown(
        &self,
        rules: &Rules,
        Body { dragon, anatomy, .. }: &Body,
        breath: &Breath,
        least: f32,
        clinch: Option<Clinch>,
    ) -> combat::Fight {
        let fight = &dragon.fight;
        let bite = match (fight.winds(), fight.lunges()) {
            (true, _) => Bite::Winds,
            (_, true) => Bite::Lunges,
            _ => Bite::Rest,
        };
        let Self { life, beaten, foe, calls, blow, .. } = *self;
        let (ready, rested) = (fight.ready(rules.bite.again), fight.rested(anatomy));
        let hurls = fight.hurl.way() * fight.hurl.grown();
        // A full one also needs enough fire, and a little more than that after it had none left.
        let costs = if breath.recharging(least) { rules.fireball.costs.max(least) } else { rules.fireball.costs };
        let loads = fight.hurl.ready(rules.fireball.again).min(breath.reserve / costs.max(1e-3));
        let (burns, snaps) = (self.burns > 0.0, fight.snaps());
        combat::Fight { life, beaten, burns, bite, ready, snaps, rested, hurls, loads, foe, calls, blow, clinch }
    }

    /// Something hits a part of it at a place, from the position of the dragon.
    pub(crate) fn struck(&mut self, by: EntityId, part: Part, at: Vec3, harm: f32) {
        self.hurt(harm);
        self.foe = Some(by);
        let count = self.blow.map_or(0, |old| old.count) + 1;
        self.blow = Some(Blow { count, by, part, at, harm });
    }

    /// Fire catches it, and it burns for a while.
    pub(crate) fn kindled(&mut self, rules: &Rules, by: EntityId, from: f32, to: f32) {
        self.scorches = rules.harm(rules.fire.after, from, to);
        self.burns = if self.beaten { 0.0 } else { rules.fire.lasts };
        self.foe = Some(by);
    }

    fn hurt(&mut self, harm: f32) {
        if self.beaten || harm <= 0.0 {
            return;
        }
        self.calm = 0.0;
        self.life -= harm;
        if self.life <= 0.0 {
            (self.life, self.beaten, self.burns) = (0.0, true, 0.0);
        }
    }

    /// Burns on, or gets better.
    fn goes_on(&mut self, rules: &Rules, mode: Mode) {
        let dt = TICK as f32;
        self.calm = (self.calm + dt).min(1e6);
        // Water puts it out.
        self.burns = if mode == Mode::Water { 0.0 } else { (self.burns - dt).max(0.0) };
        if self.burns > 0.0 {
            self.hurt(self.scorches * dt);
        }
        if self.beaten {
            self.life += rules.rises / rules.rests * dt;
            self.beaten = self.life < rules.rises;
        } else if self.calm > rules.calm {
            self.life = (self.life + dt / rules.heals).min(1.0);
        }
    }
}

/// A dragon that others can touch.
pub(crate) struct Shape<'a> {
    entity: Entity,
    pub id: EntityId,
    pub body: &'a Body,
    beaten: bool,
    /// It throws itself aside, so nobody can bite it now.
    slips: bool,
    /// Made when somebody comes close.
    pieces: OnceCell<Vec<Piece>>,
}

impl<'a> Shape<'a> {
    pub fn new(entity: Entity, id: EntityId, body: &'a Body, beaten: bool) -> Self {
        Self { entity, id, body, beaten, slips: body.dragon.fight.slips(&body.anatomy), pieces: OnceCell::new() }
    }

    pub fn pieces(&self) -> &[Piece] {
        let Body { anatomy, dragon, .. } = self.body;
        self.pieces.get_or_init(|| dragon.pieces(anatomy, &dragon.places(anatomy)))
    }
}

/// What the jaws of a dragon would close around.
struct Target {
    entity: Entity,
    id: EntityId,
    part: Part,
    piece: usize,
    at: DVec3,
    velocity: Vec3,
}

/// Whom the jaws of a dragon go for: whoever is in reach and closest to where its player looks, or else whoever is
/// right in front of it.
fn mark(rules: &Rules, own: &Shape, look: Vec3, shapes: &[Shape]) -> Option<Mark> {
    let Body { anatomy, dragon, .. } = own.body;
    let throat = dragon.throat(anatomy);
    let near = |way: Vec3, wide: f32| {
        let line = [Vec3A::ZERO, Vec3A::from(way) * (REACHES * anatomy.size)];
        nearest(own, throat, line, wide, shapes.iter())
    };
    let target = near(look, rules.bite.helps).or_else(|| near(dragon.ahead(), rules.bite.front))?;
    Some(Mark { at: target.at, velocity: target.velocity })
}

/// What the jaws of a dragon close around right now. Whoever dodges at the right moment is not among that.
fn bitten(rules: &Rules, own: &Shape, shapes: &[Shape], held: bool) -> Option<Target> {
    let Body { anatomy, dragon, .. } = own.body;
    let throat = dragon.throat(anatomy);
    let jaws = (dragon.jaws(anatomy) - throat).as_vec3a();
    nearest(own, throat, [jaws * 0.7, jaws], rules.bite.wide, shapes.iter().filter(|shape| held || !shape.slips))
}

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

fn look(wish: &Wish, dragon: &Dragon) -> Vec3 {
    if wish.0.aim.is_finite() { wish.0.aim.normalize_or(dragon.ahead()) } else { dragon.ahead() }
}

/// Turns wishes into what the flight code needs to know: where the jaws go, and whom to look at.
pub(crate) fn aim(rules: Res<Rules>, spray: Res<Spray>, mut all: Query<(Entity, &Id, &Wish, &Body, &Breath, &Grip, &mut Fighter)>) {
    let mut shapes: Vec<_> =
        all.iter().map(|(entity, id, _, body, _, _, fighter)| Shape::new(entity, id.0, body, fighter.beaten)).collect();
    shapes.sort_by_key(|shape| shape.id);
    let mut intents = Vec::with_capacity(shapes.len());
    for own in &shapes {
        let Ok((_, _, wish, body, breath, grip, fighter)) = all.get(own.entity) else { continue };
        let Body { anatomy, dragon, .. } = body;
        let look = look(wish, dragon);
        // Nobody reaches whoever is on its back.
        let bite = (fighter.bite || fighter.tapped) && !fighter.beaten && !grip.carries();
        let with = grip.with().and_then(|with| shapes.iter().find(|shape| shape.id == with));
        let mark = match with {
            _ if !(bite || dragon.fight.winds() || dragon.fight.lunges()) => None,
            Some(other) => grapple::mark(other, dragon.fight.bites(), own.body.anatomy.size),
            None => mark(&rules, own, look, &shapes),
        };
        let pause = if grip.rides() { rules.grapple.again } else { rules.bite.again };
        let foe = fighter.foe.and_then(|foe| shapes.iter().find(|shape| shape.id == foe));
        let off = foe.map(|foe| (foe.body.dragon.position - dragon.position).as_vec3());
        let off = off.filter(|off| off.length() < LEAVES * anatomy.size);
        // Whoever breathes fire looks where that goes.
        let throwing = dragon.fight.hurl.holds();
        let watched = foe.is_some_and(|foe| !foe.beaten) && breath.now == Vec3::ZERO && !throwing;
        let watches = off.filter(|off| watched && off.length() < WATCHES * anatomy.size);
        // It needs enough fire for the smallest one. When nothing is left, that is all, and the ball flies.
        let Hurling { charges, least, again, costs, .. } = rules.fireball;
        let loaded = breath.reserve >= if throwing { 1e-4 } else { costs * least } && (throwing || !breath.recharging(spray.least));
        let hurl = fighter.hurl.filter(|_| fighter.charges && !fighter.beaten && loaded && grip.with().is_none());
        // The small have less to fill, and are quicker at everything.
        let charges = charges * anatomy.growth.sqrt();
        let throw = hurl.map(|at| Throw { way: (at - dragon.throat(anatomy)).as_vec3(), charges, least, again });
        let intent = Intent { bite, again: pause, snap: fighter.snap, aim: look, mark, watches, hurl: throw };
        let early = (0.01..EARLY).contains(&dragon.fight.waits());
        intents.push((own.entity, intent, off.is_some(), early));
    }
    for (entity, intent, near, early) in intents {
        let Ok((.., mut fighter)) = all.get_mut(entity) else { continue };
        fighter.intent = intent;
        fighter.snap = None;
        // A press that comes a little too early still counts.
        fighter.tapped &= early;
        if !near {
            fighter.foe = None;
        }
    }
}

/// Jaws close, and nobody stays inside somebody else, but for those who hold each other.
pub(crate) fn meet(rules: Res<Rules>, mut all: Query<(Entity, &Id, &Grip, &mut Body, &mut Fighter)>) {
    for (.., mut body, mut fighter) in &mut all {
        if fighter.beaten && body.dragon.fight.hurl.holds() {
            let Body { anatomy, dragon, .. } = &mut *body;
            dragon.fight.hurl.drops(anatomy);
        }
        fighter.goes_on(&rules, body.dragon.mode);
        let harm = rules.crash.harm(body.dragon.crash.blow, body.dragon.mode == Mode::Water);
        let left = fighter.life - rules.crash.leaves;
        fighter.hurt(harm.min(left));
    }
    let bites = {
        let mut shapes: Vec<_> = all.iter().map(|(entity, id, _, body, fighter)| Shape::new(entity, id.0, body, fighter.beaten)).collect();
        // In a fixed order, or a save would decide who is first.
        shapes.sort_by_key(|shape| shape.id);
        let bites = shapes.iter().filter(|own| own.body.dragon.fight.snaps_shut(&own.body.anatomy) && !own.beaten);
        let bites = bites.filter_map(|own| {
            let grip = all.get(own.entity).ok()?.2;
            let target = match grip.with().and_then(|with| shapes.iter().find(|shape| shape.id == with)) {
                // Whoever has hold of somebody doesn't miss, and nobody slips away there.
                Some(other) => bitten(&rules, own, std::slice::from_ref(other), true)?,
                None => bitten(&rules, own, &shapes, false)?,
            };
            let share = if grip.rides() { rules.grapple.harm } else { 1.0 };
            Some((own.entity, own.id, (own.body.anatomy.mass, share), target))
        });
        bites.collect::<Vec<_>>()
    };
    for (entity, id, (mass, share), target) in bites {
        if let Ok((.., mut body, mut fighter)) = all.get_mut(entity) {
            let Body { anatomy, dragon, .. } = &mut *body;
            dragon.fight.lands(anatomy);
            fighter.foe = Some(target.id);
        }
        let Ok((.., mut body, mut fighter)) = all.get_mut(target.entity) else { continue };
        let Body { anatomy, dragon, .. } = &mut *body;
        let harm = rules.harm(rules.bite.damage * share * rules.soft(target.part), mass, anatomy.mass);
        let at = (target.at - dragon.position).as_vec3();
        let places = dragon.places(anatomy);
        let way = (places.at[target.piece] - Vec3A::from(at)).normalize_or(Vec3A::Y);
        dragon.flinch(anatomy, &places, target.piece, at.into(), way);
        fighter.struck(id, target.part, at, harm);
    }
    keep_apart(&mut all);
}

/// Trunks that are inside each other glide apart, and the lighter one moves more. That only moves them a
/// little. It hurts nobody, and changes neither where they fly nor how fast.
fn keep_apart(all: &mut Query<(Entity, &Id, &Grip, &mut Body, &mut Fighter)>) {
    let trunk = |body: &Body| line(&body.anatomy, &body.dragon.places(&body.anatomy));
    let moves = {
        let mut bodies: Vec<_> =
            all.iter().map(|(entity, id, grip, body, _)| (entity, (id.0, grip.with()), body, OnceCell::new())).collect();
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

/// How much of a jet hits somebody, from 0 to 1.
fn heat(jet: &Jet, body: &Body) -> f32 {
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

/// Fire hurts whom it touches, and that one burns for a while.
pub(crate) fn scorch(
    rules: Res<Rules>,
    clock: Res<Clock>,
    bodies: Query<(&Id, &Body, &Breath)>,
    mut all: Query<(&Id, &Body, &mut Fighter)>,
) {
    struct Fire<'a> {
        id: EntityId,
        mass: f32,
        jet: &'a Jet,
        middle: DVec3,
        wide: f64,
    }
    let fires = bodies.iter().filter_map(|(id, body, breath)| {
        let drops = &breath.jet.drops;
        let middle = drops.iter().map(|drop| drop.at).sum::<DVec3>() / drops.len().max(1) as f64;
        let wide = drops.iter().map(|drop| drop.at.distance_squared(middle)).reduce(f64::max)?.sqrt();
        Some(Fire { id: id.0, mass: body.anatomy.mass, jet: &breath.jet, middle, wide })
    });
    let mut fires: Vec<_> = fires.collect();
    if fires.is_empty() {
        return;
    }
    fires.sort_by_key(|fire| fire.id);
    all.par_iter_mut().for_each(|(id, body, mut fighter)| {
        // Not all in the same tick.
        if fighter.beaten || body.dragon.mode == Mode::Water || !(clock.tick + id.0.0).is_multiple_of(LOOKS) {
            return;
        }
        for fire in fires.iter().filter(|fire| fire.id != id.0) {
            let near = fire.wide + f64::from((CATCHES.0[1] + CATCHES.1) * body.anatomy.size);
            if fire.middle.distance_squared(body.dragon.position) > near * near {
                continue;
            }
            let heat = heat(fire.jet, body);
            if heat > 0.0 {
                fighter.hurt(rules.harm(rules.fire.damage, fire.mass, body.anatomy.mass) * heat * LOOKS as f32 * TICK as f32);
                fighter.kindled(&rules, fire.id, fire.mass, body.anatomy.mass);
            }
        }
    });
}
