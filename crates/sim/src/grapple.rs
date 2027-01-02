//! Dragons grab each other.
//!
//! The key is the one for animals. Whoever holds it down close to another dragon takes hold of that one, and keeps it as
//! long as the key is down. Nothing steers it there: the player has to get close enough.
//!
//! From behind it hangs on the back of the other one. That costs it strength all the time, but it can bite as often as
//! its jaws move, and the other one can't bite back. Face to face both have hold of each other, and bite as always. In
//! the air they fall together until somebody lets go, or until there is no air left below them.
//!
//! Whoever hangs on a back can also rake it with both front paws. That hurts a lot and kicks it off, so it ends the hold.
//! It needs a good part of its strength for that, and has to do it before too little is left.
//!
//! Whoever is held throws itself aside to get free, with the key for that. From behind that costs whoever holds it a part
//! of its strength, and face to face it tears a part of the hold. How the bodies move is the business of
//! [`flight::grapple`]. The system `clinch` lets them take hold and let go, and `wrestle` moves them.

use bevy_ecs::prelude::*;
use defs::{Clawing, Grappling, Healing};
use dragon_core::EntityId;
use dragon_core::glam::{DVec3, Vec3, Vec3A};
use flight::anatomy::{CHEST, ROOT};
use flight::grapple::{Knot, One, Side};
use flight::pilot::unit;
use flight::{Anatomy, Dragon, Goal, Limb, Mark, Mode, Part, Style};
use protocol::combat::Clinch;
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::combat::{Shape, harm, scratched, soft};
use crate::components::{Fighter, Hunt, Intent};
use crate::place::Place;
use crate::{Id, Land};

/// How far apart two may be at most, in their sizes, and still hold each other. Somebody else moved one of them then.
pub(crate) const TORN: f32 = 6.0; // fixed: farther than any claws reach
/// Two in the air that are this close to the ground wrestle there, in sizes.
const LOW: f32 = 2.6; // fixed: how high two bodies are that stand up against each other
/// From where on its paws stretch out to the other one, next to how far they reach.
pub(crate) const STRETCHES: f32 = 2.4; // fixed: only a look, and it does nothing else
/// Parts of a neck and of a chest that jaws go for in turn, and where on them, from their lower end to the upper one.
const BITES: [(usize, f32); 4] = [(5, 0.75), (7, 0.35), (3, 0.9), (5, 0.35)]; // fixed: follows from the shape of the model
/// Where a rake with both paws hurts, in the model at rest: between the wings.
const WITHERS: Vec3A = Vec3A::new(0.0, 2.50, -0.45); // fixed: follows from the shape of the model
/// How hard the one below is thrown around by that, as a spin in its pace.
const BUCKS: f32 = 1.5; // fixed: it only has to look right, because it comes back by itself

/// Whom a dragon holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Hold {
    pub whom: EntityId,
    pub side: Side,
    pub since: f32,
    /// How much of a hold face to face is torn, from 0 to 1.
    pub torn: f32,
    /// What is between them face to face.
    pub knot: Option<Knot>,
}

/// Who pulls at it, and how much.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Load {
    pub goal: Goal,
    /// The weight of the one on its back, compared with its own.
    pub weight: f32,
}

/// What a dragon has to do with others that are close.
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Grip {
    pub hold: Option<Hold>,
    /// Whoever holds it, and from where.
    pub held: Option<(EntityId, Side)>,
    /// Seconds until it can take hold of somebody, and until somebody can take hold of it.
    pub waits: f32,
    pub spared: f32,
    /// How often it has jerked at a hold.
    pub jerks: u32,
    /// Whom it could go for. An opponent decides by what it was in the last tick, so a save holds it.
    pub near: Option<EntityId>,
    #[serde(skip)]
    pub load: Pull,
}

/// The same for everybody who compares two dragons, because it follows from all else.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pull(pub Option<Load>);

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
    // fixed: how the wishes of two add up. How heavy the other one is for it is in the ontology
    pub fn bend(&self, rules: &Grappling, dragon: &Dragon, anatomy: &Anatomy, goal: &mut Goal) {
        let Some(Load { goal: pull, weight }) = self.load.0 else { return };
        // One of its own weight has a quarter of the say, and one that is much heavier takes it along.
        let share = weight / (3.0 + weight);
        goal.go = goal.go.lerp(pull.go, share) * (1.0 - (1.0 - rules.carry_slows) * weight.min(1.5));
        if dragon.mode == Mode::Air {
            goal.go.y -= rules.carry_sinks * weight.min(1.5) * unit(anatomy);
            // It has more than enough to do.
            goal.effort = goal.effort.max(flight::dragon::STEADY);
        }
    }

    /// How much somebody on its back weighs, compared with itself.
    pub fn weight(&self) -> f32 {
        self.load.0.map_or(0.0, |load| load.weight)
    }

    /// What others can see of whom it holds.
    pub fn own(&self, rules: &Grappling, dragon: &Dragon) -> Option<Clinch> {
        let hold = self.hold.as_ref()?;
        let left = match hold.side {
            Side::Back => dragon.reserve,
            Side::Front => (1.0 - hold.torn - hold.since / rules.wrestles_seconds).max(0.0),
        };
        Some(Clinch { with: hold.whom, holds: true, side: hold.side, since: hold.since, left, jerks: self.jerks })
    }

    /// The same for a dragon that somebody else may hold. `holds` has all of that.
    pub fn shown(&self, id: EntityId, holds: &[Clinch], rules: &Grappling, dragon: &Dragon) -> Option<Clinch> {
        self.own(rules, dragon).or_else(|| {
            let (by, _) = self.held?;
            let held = holds.iter().find(|clinch| clinch.with == id)?;
            Some(Clinch { with: by, holds: false, jerks: self.jerks, ..*held })
        })
    }
}

/// Where jaws go that can't miss: to the neck and the shoulders of the other one, never twice to the same place. The big
/// head of a big one stays above a small neck, and not in the ground below it.
// fixed: follows from the shape of the model
pub(crate) fn mark(other: &Shape, count: u32, size: f32) -> Option<Mark> {
    let dragon = &other.body.dragon;
    let (body, along) = BITES[count as usize % BITES.len()];
    let piece = other.pieces().iter().find(|piece| piece.body == body)?;
    let (at, up) = (piece.ends[0].lerp(piece.ends[1], along), Vec3A::from(dragon.turn * Vec3::Y));
    let above = 0.5 * piece.radius + 0.4 * (size - other.body.anatomy.size).max(0.0);
    Some(Mark { at: dragon.position + (at + up * above).as_dvec3(), velocity: dragon.velocity })
}

/// One of two dragons that have hold of each other.
pub(crate) struct Wrestler<'a> {
    pub id: EntityId,
    pub intent: &'a Intent,
    pub body: &'a mut Body,
    pub fighter: &'a mut Fighter,
    pub grip: &'a mut Grip,
    pub hunt: &'a mut Hunt,
}

impl Wrestler<'_> {
    pub fn one(&self) -> One<'_> {
        (&self.body.dragon, &self.body.anatomy)
    }

    /// Whether anybody could take hold of it, or it of anybody.
    pub fn able(&self) -> bool {
        let Body { dragon, style, .. } = &*self.body;
        !self.fighter.beaten && dragon.mode != Mode::Water && !dragon.crash.tumbles() && *style == Style::Poses
    }

    /// Whether its claws and jaws have nothing else to hold.
    pub fn free(&self) -> bool {
        Limb::ALL.into_iter().all(|limb| !self.body.dragon.grasp.holds(limb))
    }

    /// Where it pulls to while the other one has hold of it too.
    // fixed: metres in a second, which only have to look right. What tears a hold is in the ontology
    pub fn pulls(&self, stands: bool) -> Goal {
        let Body { dragon, anatomy, .. } = &*self.body;
        let whole = |v: Vec3| if v.is_finite() { v.clamp_length_max(1.0) } else { Vec3::ZERO };
        let share = |x: f32| if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 };
        let (aim, walk) = (whole(self.intent.steer.aim), whole(self.intent.steer.walk).with_y(0.0));
        let go = if stands {
            walk * 1.5
        } else {
            let level = aim.with_y(0.0).normalize_or(dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
            level * (4.0 * share(self.intent.steer.ahead)) + walk * 2.0 + Vec3::Y * (2.0 * share(self.intent.steer.up))
        };
        Goal { go: go * unit(anatomy), look: aim, ..Goal::default() }
    }
}

pub(crate) fn place<'a>(land: &'a Land, at: DVec3) -> Place<'a> {
    Place::new(&land.island, &land.trunks, at)
}

/// All dragons in a fixed order, or a save would decide who is first.
pub(crate) fn sorted<'a>(
    all: impl Iterator<Item = (&'a Id, &'a Intent, Mut<'a, Body>, Mut<'a, Fighter>, Mut<'a, Grip>, Mut<'a, Hunt>)>,
) -> Vec<Wrestler<'a>> {
    let mut list: Vec<_> = all
        .map(|(id, intent, body, fighter, grip, hunt)| Wrestler {
            id: id.0,
            intent,
            body: body.into_inner(),
            fighter: fighter.into_inner(),
            grip: grip.into_inner(),
            hunt: hunt.into_inner(),
        })
        .collect();
    list.sort_by_key(|one| one.id);
    list
}

/// One takes hold of another one.
pub(crate) fn seize(rules: &Grappling, land: &Land, own: &mut Wrestler, other: &mut Wrestler, side: Side) {
    let place = place(land, own.body.dragon.position);
    let knot = (side == Side::Front).then(|| {
        let low = |one: &Wrestler| {
            let dragon = &one.body.dragon;
            dragon.mode == Mode::Ground || dragon.above * one.body.anatomy.span < LOW * one.body.anatomy.size
        };
        Knot::new(rules, [own.one(), other.one()], &place, low(own) || low(other))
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
pub(crate) fn leave(rules: &Grappling, own: &mut Wrestler, way: Vec3, hard: f32) {
    let Body { anatomy, dragon, .. } = &mut *own.body;
    dragon.lets_go(rules, anatomy, way, hard);
    own.grip.hold = None;
    own.grip.waits = rules.grab_rests_seconds;
    // The same press doesn't take hold again.
    (own.hunt.prey, own.hunt.aim, own.hunt.away) = (None, None, None);
    own.hunt.spent = true;
}

/// Two that held each other part.
// fixed: which way they fall, which only has to look right
pub(crate) fn part(rules: &Grappling, own: &mut Wrestler, other: &mut Wrestler, hard: f32) {
    let to = (own.body.dragon.position - other.body.dragon.position).as_vec3();
    let back = own.grip.hold.as_ref().is_some_and(|hold| hold.side == Side::Back);
    let way = if back {
        other.body.dragon.turn * Vec3::new(if own.id.0.is_multiple_of(2) { 0.5 } else { -0.5 }, 0.8, 0.5)
    } else {
        to.with_y(0.0).normalize_or(Vec3::X) + Vec3::Y * 0.15
    };
    leave(rules, own, way, hard);
    if !back {
        let Body { anatomy, dragon, .. } = &mut *other.body;
        dragon.lets_go(rules, anatomy, -way.with_y(-0.15), hard);
    }
    other.grip.held = None;
    other.grip.spared = rules.grab_spares_seconds;
}

// fixed: which way both go, which only has to look right. How hard is in the ontology
/// Whoever hangs on a back tears that open with both front paws, and kicks itself off. `much` is how many times as much that
/// hurts as usual.
pub(crate) fn rake((rules, claws, healing): (&Grappling, &Clawing, &Healing), much: f32, own: &mut Wrestler, other: &mut Wrestler) {
    let turn = other.body.dragon.turn;
    let harm = much * harm(healing, claws.rake_damage * soft(healing, Part::Body), own.body.anatomy.mass, other.body.anatomy.mass);
    let Body { anatomy, dragon, .. } = &*other.body;
    let withers = (WITHERS - ROOT) * anatomy.size - anatomy.hinges[CHEST].at;
    let at = dragon.places(anatomy).point(CHEST, withers);
    let along = Vec3A::from(turn * Vec3::new(0.0, -0.25, 1.0));
    scratched(other.body, other.fighter, own.id, (Part::Body, CHEST), (at.into(), along), (harm, true));
    let Body { anatomy, dragon, .. } = &mut *other.body;
    // Its front goes down under the kick, and it rolls away from there.
    let side = if own.id.0.is_multiple_of(2) { 1.0 } else { -1.0 };
    dragon.bucks((turn * Vec3::new(-0.8, 0.0, 0.7 * side)) * (BUCKS / anatomy.pace));
    // Nobody stays quiet when that happens.
    other.fighter.calls += 1;
    other.grip.held = None;
    other.grip.spared = rules.grab_spares_seconds;

    let way = turn * Vec3::new(0.25 * side, 0.9, 0.75);
    let Body { anatomy, dragon, .. } = &mut *own.body;
    dragon.fight.rake.lands();
    dragon.kicks_off(rules, anatomy, way, claws.rake_leaves);
    own.grip.hold = None;
    own.grip.waits = rules.grab_rests_seconds;
    // The same press doesn't take hold again.
    (own.hunt.prey, own.hunt.aim, own.hunt.away) = (None, None, None);
    own.hunt.spent = true;
}
