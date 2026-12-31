//! Dragons grab each other.
//!
//! The key is the one for sheep. Whoever holds it down close to another dragon takes hold of that one, and keeps it as
//! long as the key is down. Nothing steers it there: the player has to get close enough.
//!
//! From behind it hangs on the back of the other one. That costs it strength all the time, but it can bite as often as
//! its jaws move, and the other one can't bite back. Face to face both have hold of each other, and bite as always. In
//! the air they fall together until somebody lets go, or until there is no air left below them.
//!
//! Whoever is held throws itself aside to get free, with the key for that. From behind that costs whoever holds it a part
//! of its strength, and face to face it tears a part of the hold. How the bodies move is the business of
//! [`flight::grapple`].

use std::cell::OnceCell;

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec3, Vec3, Vec3A};
use dragon_core::{EntityId, TICK};
use flight::grapple::{Hide, Knot, One, Side, rides, side};
use flight::pilot::unit;
use flight::{Anatomy, Dragon, Goal, Limb, Mark, Mode, Steer, Style};
use protocol::combat::Clinch;
use serde::{Deserialize, Serialize};

use crate::combat::{Fighter, Rules, Shape};
use crate::hunt::Hunt;
use crate::place::Place;
use crate::{Body, Id, Land, Looks, Wish};

/// How far apart two may be at most, in their sizes, and still hold each other. Somebody else moved one of them then.
const TORN: f32 = 6.0;
/// Two in the air that are this close to the ground wrestle there, in sizes.
const LOW: f32 = 2.6;
/// From where on its paws stretch out to the other one, next to how far they reach.
const STRETCHES: f32 = 2.4;
/// Parts of a neck and of a chest that jaws go for in turn, and where on them, from their lower end to the upper one.
const BITES: [(usize, f32); 4] = [(5, 0.75), (7, 0.35), (3, 0.9), (5, 0.35)];

/// The numbers for this in `assets/data/combat.ron`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grappling {
    pub reach: (f32, f32),
    pub shows: f32,
    pub least: f32,
    pub drains: f32,
    pub again: f32,
    pub harm: f32,
    pub lasts: f32,
    pub tears: (f32, f32),
    pub rests: f32,
    pub spares: f32,
    pub slows: f32,
    pub sinks: f32,
}

/// Whom a dragon holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Hold {
    whom: EntityId,
    side: Side,
    since: f32,
    /// How much of a hold face to face is torn, from 0 to 1.
    torn: f32,
    /// What is between them face to face.
    knot: Option<Knot>,
}

/// Who pulls at it, and how much.
#[derive(Clone, Copy, Debug)]
struct Load {
    goal: Goal,
    /// The weight of the one on its back, compared with its own.
    weight: f32,
}

/// What a dragon has to do with others that are close.
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Grip {
    hold: Option<Hold>,
    /// Whoever holds it, and from where.
    held: Option<(EntityId, Side)>,
    /// Seconds until it can take hold of somebody, and until somebody can take hold of it.
    waits: f32,
    spared: f32,
    /// How often it has jerked at a hold.
    jerks: u32,
    /// Whom it could go for. Each tick finds that anew.
    #[serde(skip)]
    pub near: Option<EntityId>,
    #[serde(skip)]
    load: Pull,
}

/// The same for everybody who compares two dragons, because it follows from all else.
#[derive(Clone, Copy, Debug, Default)]
struct Pull(Option<Load>);

impl PartialEq for Pull {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Grip {
    /// Whoever it holds or is held by, and whether nothing but claws keeps the two apart.
    pub fn with(&self) -> Option<EntityId> {
        self.hold.as_ref().map(|hold| hold.whom).or(self.held.map(|held| held.0))
    }

    /// Whether it hangs on the back of another one.
    pub fn rides(&self) -> bool {
        self.hold.as_ref().is_some_and(|hold| hold.side == Side::Back)
    }

    /// Whether another one hangs on its back.
    pub fn carries(&self) -> bool {
        self.held.is_some_and(|held| held.1 == Side::Back)
    }

    /// Whether it holds somebody.
    pub fn holds(&self) -> bool {
        self.hold.is_some()
    }

    /// Whether the other one moves it, and not its own wings and legs.
    pub fn moved(&self) -> bool {
        self.hold.is_some() || self.held.is_some_and(|held| held.1 == Side::Front)
    }

    /// Whoever is on its back pulls at it too, and weighs it down.
    pub fn bend(&self, rules: &Rules, dragon: &Dragon, anatomy: &Anatomy, goal: &mut Goal) {
        let Some(Load { goal: pull, weight }) = self.load.0 else { return };
        // One of its own weight has a quarter of the say, and one that is much heavier takes it along.
        let share = weight / (3.0 + weight);
        goal.go = goal.go.lerp(pull.go, share) * (1.0 - (1.0 - rules.grapple.slows) * weight.min(1.5));
        if dragon.mode == Mode::Air {
            goal.go.y -= rules.grapple.sinks * weight.min(1.5) * unit(anatomy);
            // It has more than enough to do.
            goal.effort = goal.effort.max(flight::dragon::STEADY);
        }
    }

    /// How much somebody on its back weighs, compared with itself.
    pub fn weight(&self) -> f32 {
        self.load.0.map_or(0.0, |load| load.weight)
    }

    /// What others can see of whom it holds.
    pub fn own(&self, rules: &Rules, dragon: &Dragon) -> Option<Clinch> {
        let hold = self.hold.as_ref()?;
        let left = match hold.side {
            Side::Back => dragon.reserve,
            Side::Front => (1.0 - hold.torn - hold.since / rules.grapple.lasts).max(0.0),
        };
        Some(Clinch { with: hold.whom, holds: true, side: hold.side, since: hold.since, left, jerks: self.jerks })
    }

    /// The same for a dragon that somebody else may hold. `holds` has all of that.
    pub fn shown(&self, id: EntityId, holds: &[Clinch], rules: &Rules, dragon: &Dragon) -> Option<Clinch> {
        self.own(rules, dragon).or_else(|| {
            let (by, _) = self.held?;
            let held = holds.iter().find(|clinch| clinch.with == id)?;
            Some(Clinch { with: by, holds: false, jerks: self.jerks, ..*held })
        })
    }
}

/// Where jaws go that can't miss: to the neck and the shoulders of the other one, never twice to the same place. The big
/// head of a big one stays above a small neck, and not in the ground below it.
pub(crate) fn mark(other: &Shape, count: u32, size: f32) -> Option<Mark> {
    let dragon = &other.body.dragon;
    let (body, along) = BITES[count as usize % BITES.len()];
    let piece = other.pieces().iter().find(|piece| piece.body == body)?;
    let (at, up) = (piece.ends[0].lerp(piece.ends[1], along), Vec3A::from(dragon.turn * Vec3::Y));
    let above = 0.5 * piece.radius + 0.4 * (size - other.body.anatomy.size).max(0.0);
    Some(Mark { at: dragon.position + (at + up * above).as_dvec3(), velocity: dragon.velocity })
}

type Everybody<'a> = (&'a Id, &'a Wish, &'a mut Body, &'a mut Fighter, &'a mut Grip, &'a mut Hunt);

/// One of two dragons that have hold of each other.
struct Wrestler<'a> {
    id: EntityId,
    wish: Steer,
    body: &'a mut Body,
    fighter: &'a mut Fighter,
    grip: &'a mut Grip,
    hunt: &'a mut Hunt,
}

impl Wrestler<'_> {
    fn one(&self) -> One<'_> {
        (&self.body.dragon, &self.body.anatomy)
    }

    /// Whether anybody could take hold of it, or it of anybody.
    fn able(&self) -> bool {
        let Body { dragon, style, .. } = &*self.body;
        !self.fighter.beaten && dragon.mode != Mode::Water && !dragon.crash.tumbles() && *style == Style::Poses
    }

    /// Whether its claws and jaws have nothing else to hold.
    fn free(&self) -> bool {
        Limb::ALL.into_iter().all(|limb| !self.body.dragon.grasp.holds(limb))
    }

    /// Where it pulls to while the other one has hold of it too.
    fn pulls(&self, stands: bool) -> Goal {
        let Body { dragon, anatomy, .. } = &*self.body;
        let whole = |v: Vec3| if v.is_finite() { v.clamp_length_max(1.0) } else { Vec3::ZERO };
        let share = |x: f32| if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 };
        let (aim, walk) = (whole(self.wish.aim), whole(self.wish.walk).with_y(0.0));
        let go = if stands {
            walk * 1.5
        } else {
            let level = aim.with_y(0.0).normalize_or(dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
            level * (4.0 * share(self.wish.ahead)) + walk * 2.0 + Vec3::Y * (2.0 * share(self.wish.up))
        };
        Goal { go: go * unit(anatomy), look: aim, ..Goal::default() }
    }
}

fn place<'a>(land: &'a Land, at: DVec3) -> Place<'a> {
    Place { island: &land.island, trunks: &land.trunks, at, caved: land.island.in_cave(at) }
}

/// All dragons in a fixed order, or a save would decide who is first.
fn sorted<'a>(
    all: impl Iterator<Item = (&'a Id, &'a Wish, Mut<'a, Body>, Mut<'a, Fighter>, Mut<'a, Grip>, Mut<'a, Hunt>)>,
) -> Vec<Wrestler<'a>> {
    let mut list: Vec<_> = all
        .map(|(id, wish, body, fighter, grip, hunt)| Wrestler {
            id: id.0,
            wish: wish.0,
            body: body.into_inner(),
            fighter: fighter.into_inner(),
            grip: grip.into_inner(),
            hunt: hunt.into_inner(),
        })
        .collect();
    list.sort_by_key(|one| one.id);
    list
}

/// Everybody looks for whom they could grab, takes hold, and lets go.
pub(crate) fn choose(rules: Res<Rules>, land: Res<Land>, mut all: Query<Everybody>) {
    if all.iter().len() < 2 && all.iter().all(|(.., grip, _)| grip.with().is_none()) {
        for (_, _, mut body, _, mut grip, _) in &mut all {
            if grip.near.is_some() || grip.load.0.is_some() {
                (grip.near, grip.load) = (None, Pull(None));
                body.dragon.grasp.grabs = None;
            }
        }
        return;
    }
    let numbers = &rules.grapple;
    let dt = TICK as f32;
    let mut list = sorted(all.iter_mut());
    for one in &mut list {
        let grip = &mut *one.grip;
        (grip.waits, grip.spared) = ((grip.waits - dt).max(0.0), (grip.spared - dt).max(0.0));
        (grip.near, grip.load) = (None, Pull(None));
        one.body.dragon.grasp.grabs = None;
    }

    // Who has to let go.
    for i in 0..list.len() {
        let Some(whom) = list[i].grip.hold.as_ref().map(|hold| hold.whom) else { continue };
        let Ok(j) = list.binary_search_by_key(&whom, |one| one.id) else {
            // The other one has left.
            leave(numbers, &mut list[i], Vec3::Y, 0.3);
            continue;
        };
        let Ok([own, other]) = list.get_disjoint_mut([i, j]) else { continue };
        let apart = (own.body.dragon.position - other.body.dragon.position).length() as f32;
        let torn = apart > TORN * (own.body.anatomy.size + other.body.anatomy.size) || other.grip.held.is_none_or(|(by, _)| by != own.id);
        if !own.hunt.down() || !own.able() || !other.able() || torn {
            part(numbers, own, other, 0.8);
        }
    }
    for i in 0..list.len() {
        // Nobody holds it any more, however that came.
        if let Some((by, side)) = list[i].grip.held
            && !list.iter().any(|one| one.id == by && one.grip.hold.as_ref().is_some_and(|hold| hold.whom == list[i].id))
        {
            list[i].grip.held = None;
            if side == Side::Front {
                let Body { anatomy, dragon, .. } = &mut *list[i].body;
                dragon.lets_go(anatomy, Vec3::ZERO, 0.0);
            }
        }
    }

    // Who takes hold of whom.
    let hides: Vec<OnceCell<Hide>> = list.iter().map(|_| OnceCell::new()).collect();
    for i in 0..list.len() {
        let own = &list[i];
        let ready = own.grip.waits <= 0.0 && own.body.dragon.reserve >= numbers.least;
        if !ready || own.grip.with().is_some() || !own.able() || !own.free() || land.island.in_cave(own.body.dragon.position) {
            continue;
        }
        let size = own.body.anatomy.size;
        let mut near: Option<(f32, usize, Vec3)> = None;
        for (j, other) in list.iter().enumerate() {
            let most = near.map_or(numbers.shows * size, |near| near.0);
            let off = (other.body.dragon.position - own.body.dragon.position).length() as f32;
            // No trunk is longer than that.
            let far = off - 4.0 * (size + other.body.anatomy.size) > most;
            if j == i || far || other.grip.with().is_some() || !other.able() {
                continue;
            }
            let [mine, theirs] = [i, j].map(|k| hides[k].get_or_init(|| Hide::new(list[k].one())));
            if let Some((gap, way)) = mine.reach(theirs, most).filter(|(gap, _)| *gap < most) {
                near = Some((gap, j, way));
            }
        }
        let Some((gap, j, way)) = near else { continue };
        let wants = own.hunt.wants();
        let flies = own.body.dragon.mode == Mode::Air;
        let reaches = if flies { numbers.reach.0 } else { numbers.reach.1 } * size;
        let free = list[j].grip.spared <= 0.0 && !list[j].body.dragon.fight.slips(&list[j].body.anatomy);
        let from = side(own.one(), list[j].one(), way).filter(|_| wants && free && gap < reaches);
        let whom = list[j].id;
        let own = &mut list[i];
        own.grip.near = Some(whom);
        if wants && flies && gap < STRETCHES * reaches {
            let throat = own.body.dragon.throat(&own.body.anatomy);
            own.body.dragon.grasp.grabs = Some((throat - own.body.dragon.position).as_vec3() + way);
        }
        if let Some(side) = from
            && let Ok([own, other]) = list.get_disjoint_mut([i, j])
        {
            seize(&land, own, other, side);
        }
    }

    // Whoever carries somebody feels that.
    for i in 0..list.len() {
        let Some(hold) = list[i].grip.hold.as_ref().filter(|hold| hold.side == Side::Back) else { continue };
        let Ok(j) = list.binary_search_by_key(&hold.whom, |one| one.id) else { continue };
        let Ok([own, other]) = list.get_disjoint_mut([i, j]) else { continue };
        // The one on top pulls as if it was its own body.
        let goal = own.wish.goal(&other.body.dragon, &other.body.anatomy);
        other.grip.load = Pull(Some(Load { goal, weight: own.body.anatomy.mass / other.body.anatomy.mass }));
    }
}

/// One takes hold of another one.
fn seize(land: &Land, own: &mut Wrestler, other: &mut Wrestler, side: Side) {
    let place = place(land, own.body.dragon.position);
    let knot = (side == Side::Front).then(|| {
        let low = |one: &Wrestler| {
            let dragon = &one.body.dragon;
            dragon.mode == Mode::Ground || dragon.above * one.body.anatomy.span < LOW * one.body.anatomy.size
        };
        Knot::new([own.one(), other.one()], &place, low(own) || low(other))
    });
    let (a, b) = (own.body.anatomy.mass, other.body.anatomy.mass);
    let common = (own.body.dragon.velocity * a + other.body.dragon.velocity * b) / (a + b);
    let Body { anatomy, dragon, .. } = &mut *other.body;
    dragon.seized(anatomy, common);
    for Body { anatomy, dragon, .. } in [&mut *own.body, &mut *other.body] {
        dragon.fight.hurl.drops(anatomy);
        dragon.grasp.grabs = None;
    }
    own.grip.hold = Some(Hold { whom: other.id, side, since: 0.0, torn: 0.0, knot });
    other.grip.held = Some((own.id, side));
    (own.fighter.foe, other.fighter.foe) = (Some(other.id), Some(own.id));
    // Nobody stays quiet when that happens.
    other.fighter.calls += 1;
}

/// The one who held somebody lets go.
fn leave(numbers: &Grappling, own: &mut Wrestler, way: Vec3, hard: f32) {
    let Body { anatomy, dragon, .. } = &mut *own.body;
    dragon.lets_go(anatomy, way, hard);
    own.grip.hold = None;
    own.grip.waits = numbers.rests;
    // The same press doesn't take hold again.
    own.hunt.rests(true);
}

/// Two that held each other part.
fn part(numbers: &Grappling, own: &mut Wrestler, other: &mut Wrestler, hard: f32) {
    let to = (own.body.dragon.position - other.body.dragon.position).as_vec3();
    let back = own.grip.hold.as_ref().is_some_and(|hold| hold.side == Side::Back);
    let way = if back {
        other.body.dragon.turn * Vec3::new(if own.id.0.is_multiple_of(2) { 0.5 } else { -0.5 }, 0.8, 0.5)
    } else {
        to.with_y(0.0).normalize_or(Vec3::X) + Vec3::Y * 0.15
    };
    leave(numbers, own, way, hard);
    if !back {
        let Body { anatomy, dragon, .. } = &mut *other.body;
        dragon.lets_go(anatomy, -way.with_y(-0.15), hard);
    }
    other.grip.held = None;
    other.grip.spared = numbers.spares;
}

/// Moves whoever holds somebody, after all others have moved.
pub(crate) fn wrestle((rules, land, looks): (Res<Rules>, Res<Land>, Res<Looks>), mut all: Query<Everybody>) {
    if all.iter().all(|(.., grip, _)| grip.hold.is_none()) {
        return;
    }
    let numbers = &rules.grapple;
    let dt = TICK as f32;
    let mut list = sorted(all.iter_mut());
    for i in 0..list.len() {
        let Some(mut hold) = list[i].grip.hold.take() else { continue };
        let Ok(j) = list.binary_search_by_key(&hold.whom, |one| one.id) else {
            list[i].grip.hold = Some(hold);
            continue;
        };
        let Ok([own, other]) = list.get_disjoint_mut([i, j]) else { continue };
        hold.since += dt;
        let threw = |one: &Wrestler| one.body.dragon.fight.threw(&one.body.anatomy);
        let jerks = [threw(own), threw(other)];
        let around = place(&land, own.body.dragon.position);
        let touches;
        let spent;
        if let Some(knot) = &mut hold.knot {
            let stands = knot.stands;
            let goals = [own.pulls(stands), other.pulls(stands)];
            knot.pass([own.one(), other.one()], [&goals[0], &goals[1]], &around);
            let hits = [0, 1].map(|which| {
                let (one, two) = if which == 0 { (&mut *own, &*other) } else { (&mut *other, &*own) };
                let Body { anatomy, dragon, .. } = &mut *one.body;
                let berth = knot.berth(which, anatomy, &around);
                dragon.clings(anatomy, &looks.0, &around, &berth, two.one())
            });
            let Body { anatomy, dragon, .. } = &mut *own.body;
            dragon.clutches(anatomy, other.one(), Some((knot, 0)), &around);
            let Body { anatomy, dragon, .. } = &mut *other.body;
            dragon.clutches(anatomy, own.one(), Some((knot, 1)), &around);
            touches = hits[0] || hits[1];
            hold.torn += numbers.tears.1 * f32::from(jerks[1]) + numbers.tears.1 * f32::from(jerks[0]);
            spent = hold.torn + hold.since / numbers.lasts >= 1.0;
        } else {
            let heavier = (other.body.anatomy.mass / own.body.anatomy.mass).powf(rules.weight).clamp(rules.limits.0, rules.limits.1);
            let berth = rides(own.one(), other.one(), &around);
            let Body { anatomy, dragon, .. } = &mut *own.body;
            touches = dragon.clings(anatomy, &looks.0, &around, &berth, other.one());
            dragon.clutches(anatomy, other.one(), None, &around);
            // It costs strength to hang on, and more when the other one throws itself about.
            let costs = numbers.drains * dt + numbers.tears.0 * f32::from(jerks[1]);
            dragon.reserve = (dragon.reserve - costs * heavier).max(0.0);
            spent = dragon.reserve <= 0.0;
        }
        for (one, jerks) in [&mut *own, &mut *other].into_iter().zip(jerks) {
            one.grip.jerks += u32::from(jerks);
        }
        let front = hold.side == Side::Front;
        let since = hold.since;
        own.grip.hold = Some(hold);
        // They hit the land with all the speed that they have. What happens then is the business of their bodies.
        if touches && since > 0.25 {
            part(numbers, own, other, if front { 0.0 } else { 0.5 });
        } else if spent {
            part(numbers, own, other, 1.3);
        }
    }
}
