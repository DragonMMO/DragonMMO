//! Where herds and shoals live. Each region says which creatures live there and how densely. Luck does the rest when a world
//! begins: how many herds there are, how large each one is, and which of the places it gets that its creature likes. When a whole herd is gone, another one begins elsewhere. Shoals find their water the same way.

use std::f32::consts::TAU;

use bevy_ecs::prelude::World;
use defs::{Area, Creature, Definitions, Every, FishWater, FormName, Habitat, Region, Wildlife};
use dragon_core::glam::{DVec2, DVec3};
use dragon_core::lerp;
use serde::{Deserialize, Serialize};
use world::island::Island;
use world::noise::{hash, unit};

use crate::Land;
use crate::components::{Pastures, WorldSeed};
use crate::herd::ahead;

/// The luck of places begins here, for herds and for shoals.
const SEED: u32 = 0x9A57;
const FISH: u32 = 0xF154;
/// How far out the points are that a herd or a shoal looks at, as shares of how far it roams, and how many there are.
const RINGS: [(f64, u32); 3] = [(0.0, 1), (0.5, 4), (0.9, 8)]; // fixed: spread evenly over the pasture

/// A herd, where it lives, and how large it is when it is complete.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pasture {
    /// The place of its region in the list of regions. Without one, the herd always comes back to the same place.
    pub region: Option<u32>,
    /// The number of its creature.
    pub creature: u32,
    /// The middle.
    pub at: DVec2,
    /// How far from there its animals graze.
    pub roams: f64,
    pub males: u32,
    pub females: u32,
    pub young: u32,
}

impl Pasture {
    /// How many animals it has when it is complete.
    pub fn count(&self) -> u32 {
        self.males + self.females + self.young
    }
}

/// A shoal and its water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shoal {
    /// The place of its region in the list of regions.
    pub region: Option<u32>,
    /// The number of its fish.
    pub fish: u32,
    /// The middle of its water.
    pub at: DVec2,
    /// How far from there it swims.
    pub roams: f64,
    /// How many fish there are. More than fit are left out.
    pub count: u32,
    /// Metres that the smallest and the largest one are long.
    pub shortest: f32,
    pub longest: f32,
}

/// All herds and shoals of a world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Homes {
    pub herds: Vec<Pasture>,
    pub shoals: Vec<Shoal>,
}

impl Homes {
    /// Where luck puts them in a new world.
    pub fn find(land: &Land, defs: &Definitions, seed: u64) -> Self {
        let Definitions { wildlife: wild, creatures, habitats, regions, .. } = defs;
        let mut herds = Vec::new();
        Ground { land, wild, creatures, habitats, regions, seed }.settle(&mut herds);
        Self { herds, shoals: shoals(&land.island, defs, seed) }
    }
}

/// The points that a herd or a shoal looks at, to see whether it likes a place.
fn around(at: DVec2, roams: f64) -> impl Iterator<Item = DVec2> {
    RINGS.into_iter().flat_map(move |(far, count)| (0..count).map(move |i| at + ahead(i as f32 / count as f32 * TAU) * far * roams))
}

/// How much a creature likes a pasture, from 0 to 1. That is the share of it with the right ground, and less if it has
/// too few or too many trees on average. Most like it mixed, such as the edge of a wood, so no single point says it.
pub fn fit(land: &Land, habitat: &Habitat, at: DVec2, roams: f64) -> f32 {
    let (mut all, mut good, mut trees) = (0.0, 0.0, 0.0);
    for at in around(at, roams) {
        let (high, [east, south]) = land.island.height_and_rise(at.x, at.y);
        let slope = east.hypot(south).atan().to_degrees();
        let right = (habitat.gentlest_slope..=habitat.steepest_slope).contains(&slope)
            && (habitat.lowest_ground..=habitat.highest_ground).contains(&high)
            && land.island.water(at.x, at.y).is_none();
        all += 1.0;
        let kinds = land.island.ground(at.x, at.y).into_iter().zip(habitat.grazes_on);
        let grass: f32 = kinds.map(|(share, good)| f32::from(share) * good).sum();
        good += if right { (grass / f32::from(u8::MAX)).min(1.0) } else { 0.0 };
        trees += land.trunks.canopy(DVec3::new(at.x, f64::from(high) + 1.0, at.y));
    }
    let trees: f32 = trees / all;
    let wrong = (habitat.least_trees - trees).max(trees - habitat.most_trees).max(0.0);
    // fixed: a fifth too many or too few trees, and it is no place at all
    (good / all - 5.0 * wrong).max(0.0)
}

/// How much a fish likes a place to swim, from 0 to 1. It needs good water in the middle, and enough of it around that.
pub fn swims(island: &Island, water: &FishWater, at: DVec2, roams: f64) -> f32 {
    let likes = |at: DVec2| {
        island.fresh_flow(at.x, at.y).is_some_and(|fresh| {
            (water.shallowest_water..=water.deepest_water).contains(&(fresh.level - island.height(at.x, at.y)))
                && (water.slowest_water..=water.fastest_water).contains(&fresh.flow.length())
        })
    };
    if !likes(at) {
        return 0.0;
    }
    let (all, good) = around(at, roams).fold((0.0, 0.0), |(all, good), at| (all + 1.0, good + f32::from(u8::from(likes(at)))));
    (good / all / water.least_water).min(1.0)
}

/// What luck gives one creature in one region. Each `which` is another draw, and always the same one.
#[derive(Clone, Copy)]
struct Chance(u32);

impl Chance {
    /// `sort` is the number of a creature or of a fish, and `begins` is another number for each of both, and each time.
    fn new(seed: u64, region: u32, sort: u32, begins: u32) -> Self {
        Self(hash(region as i32, sort as i32, fold(seed) ^ begins))
    }

    /// From 0 to 1.
    fn draw(self, which: u32) -> f32 {
        unit(hash(self.0 as i32, which as i32, SEED))
    }

    /// A whole number between two others, or one of them.
    fn between(self, which: u32, least: u32, most: u32) -> u32 {
        (least + (self.draw(which) * (most.saturating_sub(least) + 1) as f32) as u32).min(most.max(least))
    }
}

/// Whoever looks for places in a region, where its herds or shoals roam so far.
struct Search<'a> {
    areas: &'a [Area],
    roams: f64,
    likes: &'a dyn Fn(DVec2) -> bool,
    chance: Chance,
}

impl Search<'_> {
    /// Some places by luck that are good, out of so many `tries`, with a larger piece of the region getting more of them.
    fn good(&self, tries: u32) -> impl Iterator<Item = DVec2> {
        // So that nobody leaves the region.
        let wide = |area: &Area| (area.radius - self.roams).max(0.0);
        let whole: f64 = self.areas.iter().map(|area| wide(area).powi(2)).sum();
        (0..tries).filter_map(move |turn| {
            let luck = |which: u32| f64::from(self.chance.draw(turn * 3 + which));
            let mut left = luck(0) * whole;
            let area = self.areas.iter().find(|area| {
                left -= wide(area).powi(2);
                left <= 0.0
            });
            let area = area.or(self.areas.last())?;
            let at = DVec2::new(area.east, area.south) + ahead(luck(1) as f32 * TAU) * luck(2).sqrt() * wide(area);
            (self.likes)(at).then_some(at)
        })
    }

    /// Places for as many herds as fit side by side if nobody else were there, in an order by luck.
    fn room(&self, tries: u32) -> Vec<DVec2> {
        let mut room: Vec<DVec2> = Vec::new();
        for at in self.good(tries) {
            if room.iter().all(|other| other.distance(at) >= 2.0 * self.roams) {
                room.push(at);
            }
        }
        room
    }
}

/// How many herds or shoals there are, if so many would fit.
fn many(density: f32, room: usize, chance: Chance) -> usize {
    // Numbers for this come after those of all tries.
    let luck = |which: u32| chance.draw(u32::MAX - which);
    // fixed: worlds differ by up to a third of the usual number, and less the fuller a region is
    let other = 0.33 * (1.0 - density) * lerp(-1.0, 1.0, luck(0));
    // The luck that is added makes one herd out of half a one in every second world.
    ((density * room as f32 * (1.0 + other) + luck(1)) as usize).min(room)
}

/// All that herds need to know to find a place.
pub(crate) struct Ground<'a> {
    pub land: &'a Land,
    pub wild: &'a Wildlife,
    pub creatures: &'a [Creature],
    pub habitats: &'a [Habitat],
    pub regions: &'a [Region],
    /// The luck of this world.
    pub seed: u64,
}

impl Ground<'_> {
    /// Whether a creature likes a place.
    fn likes(&self, creature: u32, at: DVec2) -> bool {
        let own = &self.creatures[creature as usize];
        fit(self.land, &self.habitats[own.habitat as usize], at, own.roam_metres) >= self.wild.good_ground
    }

    /// A herd of a size by luck. A small one stays closer together, so that each animal has as much grass.
    fn herd(&self, region: u32, creature: u32, at: DVec2, chance: Chance) -> Pasture {
        let own = &self.creatures[creature as usize];
        let form = |name: FormName| own.forms.iter().find(|form| form.form == name);
        let count = |name: FormName| form(name).map_or(0, |form| chance.between(name as u32, form.fewest, form.most));
        let [males, females, young] = FormName::ALL.map(count);
        let most: u32 = own.forms.iter().map(|form| form.most).sum();
        let size = f64::from(males + females + young) / f64::from(most.max(1));
        Pasture { region: Some(region), creature, at, roams: own.roam_metres * size.sqrt(), males, females, young }
    }

    /// Another herd in place of one that is all gone, apart from all others and from places that are `taken` with some
    /// metres around them. It only looks at so many places, and `when` gives others each time.
    pub fn again(&self, gone: &Pasture, others: &[Pasture], taken: &[(DVec2, f64)], (tries, when): (u32, u64)) -> Option<Pasture> {
        let Some(region) = gone.region else { return Some(*gone) };
        let Pasture { creature, .. } = *gone;
        let roams = self.creatures[creature as usize].roam_metres;
        let others = || others.iter().filter(|other| other.at != gone.at).map(|other| (other.at, other.roams + roams));
        let free = |at: DVec2| others().chain(taken.iter().copied()).all(|(other, apart)| other.distance(at) >= apart);
        let chance = Chance::new(self.seed, region, creature, SEED ^ fold(when));
        let likes = |at: DVec2| free(at) && self.likes(creature, at);
        let areas = &self.regions.get(region as usize)?.areas;
        let at = Search { areas, roams, likes: &likes, chance }.good(tries).next()?;
        Some(self.herd(region, creature, at, Chance(chance.0 ^ FISH)))
    }

    /// Adds the herds of all creatures that have none yet in a region. Those that are there keep their places and their
    /// numbers.
    pub fn settle(&self, herds: &mut Vec<Pasture>) {
        for (number, region) in (0..).zip(self.regions) {
            let old: Vec<u32> = herds.iter().filter(|old| old.region == Some(number)).map(|old| old.creature).collect();
            let mut waiting = Vec::new();
            for one in region.residents.iter().filter(|one| !old.contains(&one.creature)) {
                let roams = self.creatures[one.creature as usize].roam_metres;
                let chance = Chance::new(self.seed, number, one.creature, SEED);
                let likes = |at: DVec2| self.likes(one.creature, at);
                let room = Search { areas: &region.areas, roams, likes: &likes, chance }.room(self.wild.place_tries);
                let left = many(one.density, room.len(), chance);
                waiting.push((one.creature, roams, chance, left, room.into_iter()));
            }
            // They take turns, or whoever is first in the list would get all the land where a region is full.
            while waiting.iter().any(|(.., left, _)| *left > 0) {
                for (creature, roams, chance, left, room) in waiting.iter_mut().filter(|(.., left, _)| *left > 0) {
                    let free = |at: &DVec2| herds.iter().all(|other| other.at.distance(*at) >= other.roams + *roams);
                    let Some(at) = room.find(free) else {
                        *left = 0;
                        continue;
                    };
                    herds.push(self.herd(number, *creature, at, Chance(hash(chance.0 as i32, *left as i32, SEED))));
                    *left -= 1;
                }
            }
        }
    }
}

/// The shoals of a new world. Different fish may share their water.
fn shoals(island: &Island, defs: &Definitions, seed: u64) -> Vec<Shoal> {
    let wild = &defs.wildlife;
    let mut shoals = Vec::new();
    for (number, region) in (0..).zip(&defs.regions) {
        for one in &region.fish {
            let (fish, chance) = (&defs.fish[one.fish as usize], Chance::new(seed, number, one.fish, FISH));
            let (water, roams) = (&defs.fish_waters[fish.likes_water as usize], fish.roam_metres);
            let likes = |at: DVec2| swims(island, water, at, roams) >= wild.good_ground;
            let room = Search { areas: &region.areas, roams, likes: &likes, chance }.room(wild.place_tries);
            let count = many(one.density, room.len(), chance);
            shoals.extend(room.into_iter().take(count).zip(0..).map(|(at, which)| {
                let chance = Chance(hash(chance.0 as i32, which, SEED));
                // fixed: the fish of one shoal are of about the same size, within half of what there is
                let half = 0.5 * (fish.longest - fish.shortest);
                let shortest = fish.shortest + half * chance.draw(0);
                let count = chance.between(1, fish.fewest, fish.most);
                Shoal { region: Some(number), fish: one.fish, at, roams, count, shortest, longest: shortest + half }
            }));
        }
    }
    shoals
}

/// Both halves of a long number in a short one.
fn fold(long: u64) -> u32 {
    (long ^ (long >> 32)) as u32
}

/// Finds a pasture for all herds of a world that have none.
pub(crate) fn settle(world: &mut World) {
    let mut pastures = std::mem::take(&mut world.resource_mut::<Pastures>().grazed);
    let ground = Ground {
        land: world.resource::<Land>(),
        wild: world.resource::<Wildlife>(),
        creatures: &world.resource::<Every<Creature>>().0,
        habitats: &world.resource::<Every<Habitat>>().0,
        regions: &world.resource::<Every<Region>>().0,
        seed: world.resource::<WorldSeed>().begins_with,
    };
    ground.settle(&mut pastures);
    world.resource_mut::<Pastures>().grazed = pastures;
}
