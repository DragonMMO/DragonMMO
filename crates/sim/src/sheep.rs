//! Sheep live in flocks, and deer in smaller ones just like them. They graze, stay together, look up at dragons, and run from those that come too
//! close. This is where they can go and how they appear. What they do is in the systems `think` and `walk`, and what
//! happens to one that a dragon catches is in [`crate::carcass`].

use std::f32::consts::{PI, TAU};

use bevy_ecs::prelude::*;
use defs::{Every, Flock, SheepKind, SheepLife};
use dragon_core::EntityId;
use dragon_core::glam::{DVec2, DVec3, Vec2, Vec3, Vec3Swizzles};
use protocol::sheep::{Doing, Kind};
use world::noise::{hash, unit};

use crate::components::{Burning, Handling, Luck, Mood, NextId, Route, SheepIs, Stand, Toasted};
use crate::{Id, Land};

/// All that sheep do by luck begins here.
const SEED: u32 = 0x5EE9;
/// Metres ahead that must be free. A single tick is too short to tell a slope from a wall.
pub(crate) const NEXT: f64 = 0.7; // fixed: half the length of a sheep

/// What a sheep knows about another one of its flock.
pub(crate) struct Mate {
    pub id: EntityId,
    pub kind: Kind,
    pub flock: u32,
    pub at: DVec2,
    pub yaw: f32,
    /// What it saw and runs from.
    pub danger: Option<DVec2>,
}

impl Mate {
    /// Everyone sees the others as they were before a system changes them. In a fixed order, sums come out the same after
    /// a save. Whoever isn't on its own feet is no company.
    pub fn all<'a>(sheep: impl Iterator<Item = (&'a Id, &'a SheepIs, &'a Stand, &'a Mood, &'a Handling)>) -> Vec<Self> {
        let mate = |(id, is, stand, mood, _): (&Id, &SheepIs, &Stand, &Mood, _)| Self {
            id: id.0,
            kind: is.kind,
            flock: is.flock,
            at: stand.position.xz(),
            yaw: stand.yaw,
            danger: (mood.saw && mood.doing == Doing::Flee).then_some(mood.danger),
        };
        let mut all: Vec<_> = sheep.filter(|(.., handling)| handling.loose.is_none()).map(mate).collect();
        all.sort_by_key(|mate| mate.id);
        all
    }
}

/// North is 0, and east a quarter turn.
pub(crate) fn heading(way: Vec2) -> f32 {
    way.x.atan2(-way.y)
}

pub(crate) fn ahead(yaw: f32) -> DVec2 {
    Vec2::new(yaw.sin(), -yaw.cos()).as_dvec2()
}

/// The entry of a kind of sheep. The build makes sure that they are in the order of their names.
pub(crate) fn of_kind(kinds: &Every<SheepKind>, kind: Kind) -> &SheepKind {
    &kinds.0[kind as usize]
}

/// The middle of the pasture of a flock, and how far a sheep may be from there.
pub(crate) fn home(flocks: &Every<Flock>, is: &SheepIs, here: DVec2) -> (DVec2, f64) {
    // fixed: only for a save that knows a flock that is no longer there
    flocks.0.get(is.flock as usize).map_or((here, 20.0), |flock| (pasture(flock), flock.roam_metres))
}

pub(crate) fn pasture(flock: &Flock) -> DVec2 {
    DVec2::new(flock.pasture_east, flock.pasture_south)
}

/// The next number from 0 to 1 that is up to luck for this sheep.
pub(crate) fn random(luck: &mut Luck, id: EntityId) -> f32 {
    luck.draws = luck.draws.wrapping_add(1);
    unit(hash(id.0 as i32, luck.draws as i32, SEED))
}

/// Where a sheep comes to stand that goes from one point to another one nearby, unless there is water, a tree or
/// a steep step in the way.
// fixed: they follow from the size of a sheep: how deep its hooves are, and how wide it is
pub(crate) fn step(land: &Land, from: DVec3, to: DVec2, steep: f64) -> Option<DVec3> {
    let island = &land.island;
    let at = DVec3::new(to.x, island.floor(DVec3::new(to.x, from.y + 1.0, to.y)), to.y);
    let (rise, long) = (at.y - from.y, from.xz().distance(to));
    let wet = island.water(to.x, to.y).is_some_and(|level| f64::from(level) > at.y + 0.12);
    let tree = || land.trunks.near(at + DVec3::Y * 0.5).is_some_and(|(far, _)| far < 0.45);
    // What it can run down it can also climb, or it would never come home.
    (!wet && rise.abs() < 0.12 + steep * long && !tree()).then_some(at)
}

/// Whether a straight line is free.
pub(crate) fn straight(land: &Land, from: DVec3, to: DVec2, steep: f64) -> bool {
    let steps = (from.xz().distance(to) / 1.5).ceil().max(1.0) as u32; // fixed: metres, a little more than a sheep is long
    let mut p = Some(from);
    for i in 1..=steps {
        p = p.and_then(|p| step(land, p, from.xz().lerp(to, f64::from(i) / f64::from(steps)), steep));
    }
    p.is_some()
}

/// The heading nearest to `wish` that is free for some metres, or free for the longest way.
// fixed: the directions it tries, and how much a free way counts more than the right one
pub(crate) fn free(land: &Land, from: DVec3, wish: f32, far: f64, steep: f64) -> f32 {
    let clear = |yaw: f32| {
        let (mut p, mut long) = (from, NEXT);
        loop {
            match step(land, p, from.xz() + ahead(yaw) * long, steep) {
                Some(_) if long >= far => return 1.0,
                Some(next) => p = next,
                None => return ((long - NEXT) / far) as f32,
            }
            long += 2.0;
        }
    };
    let mut best = (f32::MIN, wish);
    for turned in [0.0, 0.35, -0.35, 0.7, -0.7, 1.1, -1.1, 1.6, -1.6, 2.2, -2.2, PI] {
        let score = turned.cos() + 2.5 * clear(wish + turned);
        if score > best.0 {
            best = (score, wish + turned);
        }
        if turned == 0.0 && score > 3.4 {
            break;
        }
    }
    best.1
}

/// Everything that a sheep has but its id.
pub(crate) type NewSheep = (SheepIs, Stand, Mood, Route, Luck, Handling, Toasted);

/// A new sheep in a flock, at a place where there is room, if there is one within `wide` metres of the middle.
/// Each `seed` has a luck of its own.
// fixed: how it looks for a level place, and that not all of them begin to walk at once
pub(crate) fn appear(
    land: &Land,
    life: &SheepLife,
    (flock, number): (&Flock, u32),
    kind: Kind,
    wide: f64,
    taken: &[DVec2],
    seed: i32,
) -> Option<NewSheep> {
    let mut luck = 0;
    let mut random = || {
        luck += 1;
        unit(hash(seed, luck, SEED + 1))
    };
    let position = (0..60).find_map(|_| {
        let (far, side) = (f64::from(random().sqrt()) * wide, random() * TAU);
        let at = pasture(flock) + ahead(side) * far;
        let high = land.island.height(at.x, at.y);
        let good = land.island.normal(at.x, at.y).y > 0.85 && taken.iter().all(|other| other.distance(at) > life.room_metres);
        step(land, DVec3::new(at.x, high.into(), at.y), at, life.climb_slope).filter(|_| good)
    })?;
    let yaw = random() * TAU;
    Some((
        SheepIs { kind, flock: number },
        Stand { position, yaw, pace: 0.0 },
        Mood { doing: Doing::Graze, left: random() * 15.0, gaze: Vec3::ZERO, danger: position.xz(), saw: false, used: 0.0, tired: 0.0 },
        Route { way: yaw, goal: position.xz(), trail: Vec::new(), tries: 0 },
        Luck { draws: 0 },
        Handling { loose: None },
        Toasted { toasted: 0.0 },
    ))
}

/// Puts all flocks on their pastures.
pub(crate) fn settle(world: &mut World) {
    let (land, flocks) = (world.resource::<Land>().clone(), world.resource::<Every<Flock>>().clone());
    let life = *world.resource::<SheepLife>();
    for (number, flock) in (0..).zip(&flocks.0) {
        let count = flock.rams + flock.ewes + flock.lambs + flock.deer;
        let wide = (f64::from(count).sqrt() * 4.5).min(flock.roam_metres); // fixed: metres, so that small flocks begin close together
        let mut taken: Vec<DVec2> = Vec::new();
        for i in 0..count {
            let kind = match i {
                i if i < flock.ewes => Kind::Ewe,
                i if i < flock.ewes + flock.rams => Kind::Ram,
                i if i < flock.ewes + flock.rams + flock.lambs => Kind::Lamb,
                _ => Kind::Deer,
            };
            // There may be no room for more.
            let Some(sheep) = appear(&land, &life, (flock, number), kind, wide, &taken, (number * 1000 + i) as i32) else { continue };
            taken.push(sheep.1.position.xz());
            let id = Id(world.resource_mut::<NextId>().take());
            world.spawn((id, sheep));
        }
    }
}

/// The fire around a sheep that it runs from.
// fixed: metres around it, a little more than it is long
pub(crate) fn burning(fire: &Burning, at: DVec3, tick: u64) -> Option<DVec3> {
    let mut ways = [DVec3::NEG_Z, DVec3::X, DVec3::Z, DVec3::NEG_X].into_iter().map(|way| at + way * 3.5);
    ways.find(|&at| fire.burns.burning(at, 2.0, tick))
}

/// What clients get to see of it.
pub(crate) fn shown(id: &Id, is: &SheepIs, stand: &Stand, mood: &Mood, handling: &Handling, toasted: &Toasted) -> protocol::Sheep {
    let Stand { position, yaw, pace } = *stand;
    let loose = handling.loose.as_ref().map(crate::carcass::Loose::shown);
    protocol::Sheep { id: id.0, kind: is.kind, position, yaw, pace, doing: mood.doing, gaze: mood.gaze, loose, toasted: toasted.toasted }
}
