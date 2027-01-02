//! Where herds and shoals live. Each region says which creatures live there, and how many herds of each. The game finds each
//! herd a pasture by luck, on ground that its creature likes: when a world begins, and again when a whole herd is gone.
//! Shoals find their water the same way.

use std::f32::consts::TAU;

use bevy_ecs::prelude::World;
use defs::{Creature, Definitions, Every, Fish, FishWater, Habitat, Region, Resident, Shoal, Wildlife};
use dragon_core::glam::{DVec2, DVec3};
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

/// A herd or a shoal, and where it lives.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pasture {
    /// The place of its region in the list of regions.
    pub region: u32,
    /// The place of its creature in the list of who lives there, or of its fish in the list of shoals.
    pub resident: u32,
    /// Which of the herds or shoals of this kind there it is.
    pub herd: u32,
    /// The middle.
    pub at: DVec2,
}

impl Pasture {
    /// Whether it is the same herd, wherever it lives.
    fn is(&self, other: &Self) -> bool {
        (self.region, self.resident, self.herd) == (other.region, other.resident, other.herd)
    }

    /// What the herd is like when it is complete. A save may know a herd that is no longer in any region.
    pub fn resident<'a>(&self, regions: &'a [Region]) -> Option<&'a Resident> {
        let resident = regions.get(self.region as usize)?.residents.get(self.resident as usize)?;
        (self.herd < resident.herds).then_some(resident)
    }

    /// The same for a shoal.
    pub fn shoal<'a>(&self, regions: &'a [Region]) -> Option<&'a Shoal> {
        let shoal = regions.get(self.region as usize)?.shoals.get(self.resident as usize)?;
        (self.herd < shoal.shoals).then_some(shoal)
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

/// All that herds and shoals need to know to find a place.
pub(crate) struct Ground<'a> {
    pub land: &'a Land,
    pub wild: &'a Wildlife,
    pub creatures: &'a [Creature],
    pub habitats: &'a [Habitat],
    pub fish: &'a [Fish],
    pub waters: &'a [FishWater],
    pub regions: &'a [Region],
    /// The luck of this world.
    pub seed: u64,
}

impl Ground<'_> {
    /// A pasture for a herd in its region, apart from all others and from places that are `taken` with some metres around
    /// them, and how good it is. `when` gives another one each time. If none of so many `tries` is good enough, it is the
    /// best that it saw.
    pub fn find(&self, herd: &Pasture, others: &[Pasture], taken: &[(DVec2, f64)], (tries, when): (u32, u64)) -> Option<(f32, DVec2)> {
        let resident = herd.resident(self.regions)?;
        let habitat = &self.habitats[self.creatures[resident.creature as usize].habitat as usize];
        let roams = resident.roam_metres;
        let others = others.iter().filter(|other| !other.is(herd));
        let others = others.filter_map(|other| Some((other.at, other.resident(self.regions)?.roam_metres + roams)));
        let taken: Vec<(DVec2, f64)> = others.chain(taken.iter().copied()).collect();

        let luck = fold(when) ^ SEED;
        self.spot(herd, roams, &taken, (tries, luck), |at| fit(self.land, habitat, at, roams))
    }

    /// The same for a shoal.
    fn find_water(&self, own: &Pasture, others: &[Pasture]) -> Option<(f32, DVec2)> {
        let shoal = own.shoal(self.regions)?;
        let water = &self.waters[self.fish[shoal.fish as usize].likes_water as usize];
        let roams = shoal.shoal_roam;
        let others = others.iter().filter_map(|other| Some((other.at, other.shoal(self.regions)?.shoal_roam + roams)));
        let taken: Vec<(DVec2, f64)> = others.collect();
        self.spot(own, roams, &taken, (self.wild.place_tries, FISH), |at| swims(&self.land.island, water, at, roams))
    }

    /// Tries some places in the region of a herd or a shoal, and says how good the best one is.
    fn spot(
        &self,
        herd: &Pasture,
        roams: f64,
        taken: &[(DVec2, f64)],
        (tries, luck): (u32, u32),
        likes: impl Fn(DVec2) -> f32,
    ) -> Option<(f32, DVec2)> {
        let region = self.regions.get(herd.region as usize)?;
        let whole: f64 = region.areas.iter().map(|area| area.radius * area.radius).sum();
        let own = hash(herd.region as i32, (herd.resident * 1000 + herd.herd) as i32, fold(self.seed) ^ luck);
        let mut best: Option<(f32, DVec2)> = None;
        for turn in 0..tries {
            let luck = |which: u32| unit(hash(own as i32, (turn * 3 + which) as i32, SEED));
            // A larger piece of the region gets more herds.
            let mut left = f64::from(luck(0)) * whole;
            let area = region.areas.iter().find(|area| {
                left -= area.radius * area.radius;
                left <= 0.0
            });
            let area = area.or(region.areas.last())?;
            let middle = DVec2::new(area.east, area.south);
            // Programs that need a place that never changes ask for a region without any room.
            if area.radius == 0.0 {
                return Some((1.0, middle));
            }
            // So that its animals stay in the region.
            let wide = (area.radius - roams).max(0.0);
            let at = middle + ahead(luck(1) * TAU) * f64::from(luck(2).sqrt()) * wide;
            if taken.iter().any(|(other, apart)| other.distance(at) < *apart) {
                continue;
            }
            let good = likes(at);
            if best.is_none_or(|(most, _)| good > most) {
                best = Some((good, at));
            }
            if good >= self.wild.good_ground {
                break;
            }
        }
        best.filter(|(good, _)| *good > 0.0)
    }

    /// Adds a pasture for each herd that has none yet. Those that are there keep their places and their numbers.
    pub fn settle(&self, pastures: &mut Vec<Pasture>) {
        for (region, all) in (0..).zip(self.regions) {
            for (resident, one) in (0..).zip(&all.residents) {
                for herd in 0..one.herds {
                    let new = Pasture { region, resident, herd, at: DVec2::ZERO };
                    if !pastures.iter().any(|old| new.is(old)) {
                        // Without any room, the herd isn't there in this world.
                        let found = self.find(&new, pastures, &[], (self.wild.place_tries, 0));
                        pastures.extend(found.map(|(_, at)| Pasture { at, ..new }));
                    }
                }
            }
        }
    }

    /// The water of all shoals.
    pub fn shoals(&self) -> Vec<Pasture> {
        let mut pastures = Vec::new();
        for (region, all) in (0..).zip(self.regions) {
            for (resident, one) in (0..).zip(&all.shoals) {
                for herd in 0..one.shoals {
                    let new = Pasture { region, resident, herd, at: DVec2::ZERO };
                    let found = self.find_water(&new, &pastures);
                    pastures.extend(found.map(|(_, at)| Pasture { at, ..new }));
                }
            }
        }
        pastures
    }
}

/// Both halves of a long number in a short one.
fn fold(long: u64) -> u32 {
    (long ^ (long >> 32)) as u32
}

/// Where all herds of a new world begin, for whoever draws a map or measures something.
pub fn all(land: &Land, defs: &Definitions, seed: u64) -> Vec<Pasture> {
    let mut pastures = Vec::new();
    ground(land, defs, seed).settle(&mut pastures);
    pastures
}

/// The same for all shoals.
pub fn shoals(land: &Land, defs: &Definitions, seed: u64) -> Vec<Pasture> {
    ground(land, defs, seed).shoals()
}

fn ground<'a>(land: &'a Land, defs: &'a Definitions, seed: u64) -> Ground<'a> {
    let Definitions { wildlife: wild, creatures, habitats, fish, fish_waters: waters, regions, .. } = defs;
    Ground { land, wild, creatures, habitats, fish, waters, regions, seed }
}

/// The ground of a world that is there.
pub(crate) fn of(world: &World) -> Ground<'_> {
    Ground {
        land: world.resource::<Land>(),
        wild: world.resource::<Wildlife>(),
        creatures: &world.resource::<Every<Creature>>().0,
        habitats: &world.resource::<Every<Habitat>>().0,
        fish: &world.resource::<Every<Fish>>().0,
        waters: &world.resource::<Every<FishWater>>().0,
        regions: &world.resource::<Every<Region>>().0,
        seed: world.resource::<WorldSeed>().begins_with,
    }
}

/// Finds a pasture for all herds of a world that have none.
pub(crate) fn settle(world: &mut World) {
    let mut pastures = std::mem::take(&mut world.resource_mut::<Pastures>().grazed);
    of(world).settle(&mut pastures);
    world.resource_mut::<Pastures>().grazed = pastures;
}
