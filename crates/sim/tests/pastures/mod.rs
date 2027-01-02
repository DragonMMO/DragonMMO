//! Herds and shoals at places that never change, for tests, recordings and films. In the game, each herd finds its own place by luck.
#![allow(dead_code)]

use defs::{Area, Definitions, Region, Resident, Shoal};

/// A herd, with its creature by name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Herd {
    pub creature: &'static str,
    /// The middle of its pasture, in metres to the east and to the south.
    pub at: [f64; 2],
    pub roam_metres: f64,
    pub males: u32,
    pub females: u32,
    pub young: u32,
}

const fn herd(creature: &'static str, at: [f64; 2], roam_metres: f64, [males, females, young]: [u32; 3]) -> Herd {
    Herd { creature, at, roam_metres, males, females, young }
}

/// The sheep come first. The first herd is beside the plateau, and the third one is the large one on the meadow.
pub const HERDS: [Herd; 12] = [
    herd("sheep", [-1000.0, 1520.0], 45.0, [1, 9, 4]),
    herd("sheep", [-1800.0, 1880.0], 45.0, [1, 7, 3]),
    herd("sheep", [1000.0, 840.0], 60.0, [2, 12, 6]),
    herd("sheep", [-3280.0, 40.0], 35.0, [1, 6, 4]),
    herd("sheep", [2160.0, -2840.0], 50.0, [1, 8, 4]),
    herd("deer", [-1520.0, 1120.0], 45.0, [5, 0, 0]),
    herd("deer", [-1120.0, 2720.0], 45.0, [4, 0, 0]),
    herd("deer", [560.0, 1040.0], 40.0, [5, 0, 0]),
    herd("deer", [1760.0, 1520.0], 45.0, [4, 0, 0]),
    herd("deer", [2640.0, -160.0], 40.0, [6, 0, 0]),
    herd("deer", [1200.0, -2080.0], 45.0, [4, 0, 0]),
    herd("deer", [-2800.0, -800.0], 35.0, [4, 0, 0]),
];

/// A region for each herd that is only the middle of its pasture, so that luck has nothing to choose.
pub fn regions(numbers: &Definitions, herds: &[Herd]) -> Vec<Region> {
    let region = |herd: &Herd| {
        let Herd { at: [east, south], roam_metres, males, females, young, .. } = *herd;
        let creature = numbers.creature(herd.creature).expect("a creature of this name");
        let resident = Resident { creature, herds: 1, roam_metres, males, females, young };
        Region { areas: vec![Area { east, south, radius: 0.0 }], residents: vec![resident], shoals: Vec::new() }
    };
    herds.iter().map(region).collect()
}

/// A shoal of trout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pool {
    /// The middle of its water, in metres to the east and to the south.
    pub at: [f64; 2],
    pub roam_metres: f64,
    pub count: u32,
    /// Metres that the smallest and the largest one are long.
    pub long: [f32; 2],
}

const fn pool(at: [f64; 2], roam_metres: f64, count: u32, long: [f32; 2]) -> Pool {
    Pool { at, roam_metres, count, long }
}

/// At the western shore of the lake, where the river leaves it, at its northern and its eastern shore, and then down the
/// river: in its first bends, beside the meadow, and where it gets wide before the sea.
pub const SHOALS: [Pool; 7] = [
    pool([296.0, 332.0], 17.0, 17, [0.34, 0.56]),
    pool([356.0, 470.0], 16.0, 13, [0.3, 0.5]),
    pool([560.0, 205.0], 18.0, 13, [0.34, 0.6]),
    pool([918.0, 322.0], 17.0, 13, [0.32, 0.54]),
    pool([406.0, 541.0], 15.0, 6, [0.26, 0.38]),
    pool([962.0, 1122.0], 19.0, 11, [0.26, 0.42]),
    pool([1386.0, 1655.0], 20.0, 10, [0.28, 0.44]),
];

/// The same as [`regions`] for shoals.
pub fn waters(numbers: &Definitions, shoals: &[Pool]) -> Vec<Region> {
    let fish = numbers.fish.iter().position(|fish| fish.name == "trout").expect("trout") as u32;
    let region = |pool: &Pool| {
        let Pool { at: [east, south], roam_metres, count, long: [shortest, longest] } = *pool;
        let shoal = Shoal { fish, shoals: 1, shoal_roam: roam_metres, fish_count: count, shortest, longest };
        Region { areas: vec![Area { east, south, radius: 0.0 }], residents: Vec::new(), shoals: vec![shoal] }
    };
    shoals.iter().map(region).collect()
}
