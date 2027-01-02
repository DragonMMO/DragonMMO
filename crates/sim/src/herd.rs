//! Animals live in herds. They graze, stay together, look up at dragons, and run from those that come too close. This is
//! where they can go and how they appear. What they do is in the systems `think` and `walk`, and what happens to one that
//! a dragon catches is in [`crate::carcass`].

use std::f32::consts::{PI, TAU};

use bevy_ecs::prelude::*;
use defs::{Creature, Every, Form, FormName, Habitat, Region, Temperament, body_of};
use dragon_core::EntityId;
use dragon_core::glam::{DVec2, DVec3, Vec2, Vec3, Vec3Swizzles};
use protocol::animal::Doing;
use world::noise::{hash, unit};

use crate::components::{Breed, Burning, Handling, Luck, Mood, NextId, Pastures, Route, Stand, Toasted, WorldSeed};
use crate::{Id, Land};

/// All that animals do by luck begins here.
const SEED: u32 = 0x5EE9;
/// Metres ahead that must be free. A single tick is too short to tell a slope from a wall.
pub(crate) const NEXT: f64 = 0.7; // fixed: half the length of an animal

/// What an animal knows about another one of its herd.
pub(crate) struct Mate {
    pub id: EntityId,
    pub form: FormName,
    pub herd: u32,
    pub at: DVec2,
    pub yaw: f32,
    /// What it saw and runs from.
    pub danger: Option<DVec2>,
}

/// All animals, by their herds. So each one only looks at its own herd, however many there are.
pub(crate) struct Herds(Vec<Mate>);

impl Herds {
    /// Everyone sees the others as they were before a system changes them. In a fixed order, sums come out the same after
    /// a save. Whoever isn't on its own feet is no company.
    pub fn new<'a>(animals: impl Iterator<Item = (&'a Id, &'a Breed, &'a Stand, &'a Mood, &'a Handling)>) -> Self {
        let mate = |(id, is, stand, mood, _): (&Id, &Breed, &Stand, &Mood, _)| Mate {
            id: id.0,
            form: is.form,
            herd: is.herd,
            at: stand.position.xz(),
            yaw: stand.yaw,
            danger: (mood.saw && mood.doing == Doing::Flee).then_some(mood.danger),
        };
        let mut all: Vec<_> = animals.filter(|(.., handling)| handling.loose.is_none()).map(mate).collect();
        all.sort_unstable_by_key(|mate| (mate.herd, mate.id));
        Self(all)
    }

    /// The herd of one animal.
    pub fn around(&self, id: EntityId, herd: u32) -> Company<'_> {
        let from = self.0.partition_point(|mate| mate.herd < herd);
        let count = self.0[from..].partition_point(|mate| mate.herd == herd);
        Company { herd: &self.0[from..from + count], id }
    }
}

/// The others of its herd, as one animal sees them.
#[derive(Clone, Copy)]
pub(crate) struct Company<'a> {
    herd: &'a [Mate],
    id: EntityId,
}

impl<'a> Company<'a> {
    pub fn iter(self) -> impl Iterator<Item = &'a Mate> {
        self.herd.iter().filter(move |mate| mate.id != self.id)
    }
}

/// North is 0, and east a quarter turn.
pub(crate) fn heading(way: Vec2) -> f32 {
    way.x.atan2(-way.y)
}

pub(crate) fn ahead(yaw: f32) -> DVec2 {
    Vec2::new(yaw.sin(), -yaw.cos()).as_dvec2()
}

impl Breed {
    /// How large and how heavy it is.
    pub fn body<'a>(&self, creatures: &'a Every<Creature>) -> &'a Form {
        body_of(&creatures.0, self.creature, self.form)
    }

    /// How it lives.
    pub fn life<'a>(&self, creatures: &Every<Creature>, lives: &'a Every<Temperament>) -> &'a Temperament {
        life(self.creature, creatures, lives)
    }
}

/// How the animals of a creature live.
pub(crate) fn life<'a>(creature: u32, creatures: &Every<Creature>, lives: &'a Every<Temperament>) -> &'a Temperament {
    &lives.0[creatures.0[creature as usize].temperament as usize]
}

/// The middle of the pasture of a herd, and how far an animal may be from there.
pub(crate) fn home(pastures: &Pastures, regions: &Every<Region>, is: &Breed, here: DVec2) -> (DVec2, f64) {
    let own = pastures.grazed.get(is.herd as usize).and_then(|own| Some((own.at, own.resident(&regions.0)?.roam_metres)));
    own.unwrap_or((here, 20.0)) // fixed: only for a save that knows a herd that is no longer there
}

/// The next number from 0 to 1 that is up to luck for this animal.
pub(crate) fn random(luck: &mut Luck, id: EntityId) -> f32 {
    luck.draws = luck.draws.wrapping_add(1);
    unit(hash(id.0 as i32, luck.draws as i32, SEED))
}

/// Where an animal comes to stand that goes from one point to another one nearby, unless there is water, a tree or
/// a steep step in the way.
// fixed: they follow from the size of an animal: how deep its hooves are, and how wide it is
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
    let steps = (from.xz().distance(to) / 1.5).ceil().max(1.0) as u32; // fixed: metres, a little more than an animal is long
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

/// Everything that an animal has but its id.
pub(crate) type NewAnimal = (Breed, Stand, Mood, Route, Luck, Handling, Toasted);

/// A new animal in a herd, at a place where there is room, if there is one within `wide` metres of the middle.
/// Each `seed` has a luck of its own.
// fixed: how it looks for a level place, and that not all of them begin to walk at once
pub(crate) fn appear(
    land: &Land,
    (life, habitat): (&Temperament, &Habitat),
    (middle, number, creature): (DVec2, u32, u32),
    form: FormName,
    wide: f64,
    taken: &[DVec2],
    seed: i32,
) -> Option<NewAnimal> {
    let mut luck = 0;
    let mut random = || {
        luck += 1;
        unit(hash(seed, luck, SEED + 1))
    };
    let level = habitat.steepest_slope.to_radians().cos();
    let position = (0..60).find_map(|_| {
        let (far, side) = (f64::from(random().sqrt()) * wide, random() * TAU);
        let at = middle + ahead(side) * far;
        let high = land.island.height(at.x, at.y);
        let good = land.island.normal(at.x, at.y).y > level && taken.iter().all(|other| other.distance(at) > life.herds.room_metres);
        step(land, DVec3::new(at.x, high.into(), at.y), at, life.moves.climb_slope).filter(|_| good)
    })?;
    let yaw = random() * TAU;
    Some((
        Breed { creature, form, herd: number },
        Stand { position, yaw, pace: 0.0 },
        Mood { doing: Doing::Graze, left: random() * 15.0, gaze: Vec3::ZERO, danger: position.xz(), saw: false, used: 0.0, tired: 0.0 },
        Route { way: yaw, goal: position.xz(), trail: Vec::new(), tries: 0 },
        Luck { draws: 0 },
        Handling { loose: None },
        Toasted { toasted: 0.0 },
    ))
}

/// Finds all herds a pasture, and puts them there.
pub(crate) fn settle(world: &mut World) {
    crate::pasture::settle(world);
    let (land, pastures) = (world.resource::<Land>().clone(), world.resource::<Pastures>().grazed.clone());
    let (regions, habitats) = (world.resource::<Every<Region>>().clone(), world.resource::<Every<Habitat>>().clone());
    let (creatures, lives) = (world.resource::<Every<Creature>>().clone(), world.resource::<Every<Temperament>>().clone());
    let seed = world.resource::<WorldSeed>().begins_with;
    for (number, own) in (0..).zip(&pastures) {
        let Some(herd) = own.resident(&regions.0) else { continue };
        let likes = (life(herd.creature, &creatures, &lives), &habitats.0[creatures.0[herd.creature as usize].habitat as usize]);
        let count = herd.females + herd.males + herd.young;
        let wide = (f64::from(count).sqrt() * 4.5).min(herd.roam_metres); // fixed: metres, so that small herds begin close together
        let mut taken: Vec<DVec2> = Vec::new();
        for i in 0..count {
            let form = match i {
                i if i < herd.females => FormName::Female,
                i if i < herd.females + herd.males => FormName::Male,
                _ => FormName::Young,
            };
            // There may be no room for more.
            let luck = (number * 1000 + i) as i32 ^ seed as i32;
            let Some(animal) = appear(&land, likes, (own.at, number, herd.creature), form, wide, &taken, luck) else { continue };
            taken.push(animal.1.position.xz());
            let id = Id(world.resource_mut::<NextId>().take());
            world.spawn((id, animal));
        }
    }
}

/// The fire around an animal that it runs from.
// fixed: metres around it, a little more than it is long
pub(crate) fn burning(fire: &Burning, at: DVec3, tick: u64) -> Option<DVec3> {
    let mut ways = [DVec3::NEG_Z, DVec3::X, DVec3::Z, DVec3::NEG_X].into_iter().map(|way| at + way * 3.5);
    ways.find(|&at| fire.burns.burning(at, 2.0, tick))
}

/// What clients get to see of it.
pub(crate) fn shown(id: &Id, is: &Breed, stand: &Stand, mood: &Mood, handling: &Handling, toasted: &Toasted) -> protocol::Animal {
    let Stand { position, yaw, pace } = *stand;
    let loose = handling.loose.as_ref().map(crate::carcass::Loose::shown);
    protocol::Animal {
        id: id.0,
        creature: is.creature,
        form: is.form,
        position,
        yaw,
        pace,
        doing: mood.doing,
        gaze: mood.gaze,
        loose,
        toasted: toasted.toasted,
    }
}
