//! Dragons drink from lakes and rivers.
//!
//! How a dragon moves for that is the business of [`flight::drink`]. This finds a place at the water, and the
//! system `seek` says when it drinks. The key is the one for hunting: whatever is closer comes first, and a player who looks straight
//! at an animal means the animal. A short press is one dip of the head. Held down, the dragon drinks until it is full.

use defs::Drinking;
use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::drink::{reach, root};
use flight::{Anatomy, Dragon, Mode};

use crate::place::Place;

/// The steps that it tries, in sizes, up to where the ontology says, and how far it turns, in radians.
const WALKS: [f32; 9] = [0.0, 0.5, 1.0, 1.7, 2.5, 3.5, 4.7, 6.0, 7.5]; // fixed: the ways that it tries
const TURNS: [f32; 11] = [0.0, 0.3, -0.3, 0.6, -0.6, 1.0, -1.0, 1.5, -1.5, 2.2, -2.2]; // fixed: the ways that it tries
/// The best place to drink that a dragon can get to in a few steps.
// fixed: how deep the water has to be, and which places are nearer than others
pub(crate) fn find(rules: &Drinking, place: &Place, anatomy: &Anatomy, dragon: &Dragon, view: Vec3) -> Option<DVec3> {
    let island = place.island;
    let size = anatomy.size;
    let [high, ahead] = root(anatomy);
    let heading = dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z);
    let at = |p: DVec3| f64::from(island.height(p.x, p.z));
    let swims = dragon.mode == Mode::Water;
    let own = if swims { dragon.position.y - f64::from(anatomy.stand) } else { at(dragon.position) };
    let mut found: Vec<(f32, DVec3)> = Vec::new();
    for turn in &TURNS[..if swims { 1 } else { TURNS.len() }] {
        let way = Quat::from_rotation_y(*turn) * heading;
        // Whoever swims doesn't turn for that.
        let off = if swims { 0.0 } else { way.angle_between(view) };
        if off > rules.drink_sees_within {
            continue;
        }
        for walk in WALKS[..if swims { 1 } else { WALKS.len() }].iter().filter(|walk| **walk <= rules.drink_walks) {
            let neck = dragon.position + (way * (ahead + walk * size)).as_dvec3();
            // Nobody climbs down a cliff for a drink, or wades in too deep.
            let ground = if swims { own } else { at(neck) };
            let steep = (ground - own).abs() as f32 / (ahead + walk * size);
            let level = |p: DVec3| island.water(p.x, p.z).map(f64::from);
            if steep > 0.7 || !swims && level(neck).is_some_and(|level| level > ground + f64::from(0.5 * anatomy.stand)) {
                break;
            }
            let Some(near) = level(neck + (way * (1.6 * size)).as_dvec3()) else { continue };
            let Some([easy, _]) = reach(anatomy, high + (ground - near) as f32) else { continue };
            let spot = neck + (way * easy).as_dvec3();
            let deep = |level: &f64| *level > at(spot) + 0.10 + 0.06 * f64::from(size) && (level - near).abs() < 0.3;
            if let Some(level) = level(spot).filter(deep) {
                found.push((walk + 1.3 * turn.abs() + 1.2 * off, spot.with_y(level)));
                break;
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let seen = |(_, spot): (f32, DVec3)| {
        let level = f64::from(island.fresh(spot.x, spot.z)?);
        (level > at(spot) + 0.08 + 0.05 * f64::from(size)).then(|| spot.with_y(level))
    };
    found.into_iter().take(5).find_map(seen)
}
