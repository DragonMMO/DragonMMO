//! The land is the same whichever parts of it are in memory.

use std::path::Path;

use rayon::prelude::*;
use world::island::{Island, SEABED};
use world::noise::cell;

fn island() -> Island {
    Island::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/island")).expect("make it with `tools island`")
}

/// All that the simulation asks about a place.
fn what(island: &Island, [x, z]: [f64; 2]) -> (u32, u32, [u32; 2], Option<u32>, [u8; 8]) {
    let (height, rise) = island.height_and_rise(x, z);
    let bits = |x: f32| x.to_bits();
    (bits(height), bits(island.bare_height(x, z)), rise.map(bits), island.water(x, z).map(bits), island.ground(x, z))
}

#[test]
fn a_place_is_the_same_whichever_tiles_are_loaded() {
    let place = |i: i32| cell::<2>(i, 7, 21).map(|x| (f64::from(x) - 0.5) * 9000.0);
    // One after the other, all at once, and each time with nothing else loaded.
    let (first, second) = (island(), island());
    let one: Vec<_> = (0..4000).map(|i| what(&first, place(i))).collect();
    let mut two: Vec<_> = (0..4000).into_par_iter().rev().map(|i| what(&second, place(i))).collect();
    two.reverse();
    assert!(one == two);
    for i in (0..4000).step_by(400) {
        assert_eq!(what(&island(), place(i)), one[i as usize]);
    }
}

#[test]
fn tiles_meet_without_gaps() {
    let island = island();
    for i in 0..6000 {
        let [along, line, turn] = cell(i, 3, 5);
        let (along, line) = (f64::from(along - 0.5) * 8000.0, f64::from((line * 30.0).floor() - 15.0) * 256.0);
        let at = |off: f64| if turn < 0.5 { [line + off, along] } else { [along, line + off] };
        let [before, on, after] = [-1e-6, 0.0, 1e-6].map(at).map(|[x, z]| island.height(x, z));
        assert!((before - on).abs() < 0.002 && (after - on).abs() < 0.002, "{before} {on} {after} at {:?}", at(0.0));
    }
}

#[test]
fn far_away_is_only_the_sea() {
    let island = island();
    for (x, z) in [(9000.0, 0.0), (-16_000.0, 16_000.0), (40_000.0, 5.0), (1e7, -1e7)] {
        assert_eq!((island.height(x, z), island.water(x, z)), (SEABED, Some(0.0)));
    }
    assert!(island.covers(-2000.0, 300.0) && !island.covers(9000.0, 0.0));
}
