//! Dragons drink from lakes and rivers.
//!
//! How a dragon moves for that is the business of [`flight::drink`]. This finds a place at the water, and says
//! when it drinks. The key is the one for hunting: whatever is closer comes first, and a player who looks straight
//! at a sheep means the sheep. A short press is one dip of the head. Held down, the dragon drinks until it is full.

use bevy_ecs::prelude::*;
use dragon_core::TICK;
use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::drink::{Drink, reach, root};
use flight::pilot::unit;
use flight::{Anatomy, Dragon, Limb, Mode, Style};
use serde::{Deserialize, Serialize};

use crate::breath::Breath;
use crate::combat::Fighter;
use crate::grapple::Grip;
use crate::hunt::Hunt;
use crate::needs::Needs;
use crate::place::Place;
use crate::{Body, Land, Wish};

/// A dragon with more water than this doesn't want any.
const FULL: f32 = 0.92;
/// Seconds between two looks for a place to drink.
const LOOKS: f32 = 0.2;
/// It gives up when it is on its way for longer than this, in its pace.
const LONGEST: f32 = 22.0;
/// How many sizes it walks for a drink, and how far it turns, in radians.
const WALKS: [f32; 9] = [0.0, 0.5, 1.0, 1.7, 2.5, 3.5, 4.7, 6.0, 7.5];
const TURNS: [f32; 11] = [0.0, 0.3, -0.3, 0.6, -0.6, 1.0, -1.0, 1.5, -1.5, 2.2, -2.2];
/// How far from the middle of the picture it may be, in radians.
const SEES: f32 = 1.3;
/// Seconds in which nobody drinks after something hurt it.
const SCARED: f32 = 1.5;

/// What a dragon does about its thirst.
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Thirst {
    /// How its body moves for that.
    pub drink: Drink,
    /// Where it drinks or could drink, and whether it does.
    pub spot: Option<DVec3>,
    pub drinks: bool,
    /// Seconds until it looks for a place again.
    wait: f32,
}

/// The best place to drink that a dragon can get to in a few steps.
fn find(place: &Place, anatomy: &Anatomy, dragon: &Dragon, view: Vec3) -> Option<DVec3> {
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
        if off > SEES {
            continue;
        }
        for walk in &WALKS[..if swims { 1 } else { WALKS.len() }] {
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

type Drinker<'a> = (&'a Wish, &'a Body, &'a Breath, &'a Needs, (&'a Fighter, &'a Grip), &'a mut Hunt, &'a mut Thirst);

/// Every thirsty dragon looks for water, and drinks if its player wants that.
pub(crate) fn choose(land: Res<Land>, mut all: Query<Drinker>) {
    for (wish, body, breath, needs, (fighter, grip), mut hunt, mut thirst) in &mut all {
        let thirst = &mut *thirst;
        let Body { anatomy, dragon, style } = body;
        thirst.wait -= TICK as f32;
        let steer = &wish.0;
        let leaves = steer.walk.length() > 0.1 || steer.up > 0.1;
        let caved = land.island.in_cave(dragon.position);
        let holds = Limb::ALL.into_iter().any(|limb| dragon.grasp.holds(limb)) || dragon.grasp.reaches();
        // Another dragon that it could grab comes first too.
        let grabs = grip.with().is_some() || grip.near.is_some() && !thirst.drinks;
        let fights = dragon.fight.winds() || dragon.fight.lunges() || fighter.calm() < SCARED || grabs;
        if *style != Style::Poses || dragon.mode == Mode::Air || holds || caved || breath.wish || hunt.hunts || fights {
            (thirst.spot, thirst.drinks, thirst.wait) = (None, false, 0.0);
            continue;
        }

        if thirst.drinks {
            // Whoever lets go of the key still gets one whole dip.
            let done = !hunt.down() && thirst.drink.dips() > 0 && thirst.drink.swallows();
            let lost = thirst.drink.comes() > LONGEST * anatomy.pace;
            if done || lost || leaves || needs.water >= 1.0 || thirst.spot.is_none() {
                thirst.drinks = false;
                thirst.wait = 0.0;
            }
        }
        let place = Place { island: &land.island, trunks: &land.trunks, at: dragon.position, caved };
        if !thirst.drinks && needs.water >= FULL {
            thirst.spot = None;
        } else if thirst.wait <= 0.0 && (!thirst.drinks || dragon.mode == Mode::Water) {
            let aim = if steer.aim.is_finite() { steer.aim.with_y(0.0) } else { Vec3::ZERO };
            let view = if thirst.drinks { dragon.ahead().with_y(0.0) } else { aim };
            thirst.spot = find(&place, anatomy, dragon, view.normalize_or(dragon.ahead()));
            thirst.wait = LOOKS;
        }
        let Some(spot) = thirst.spot else {
            thirst.drinks = false;
            continue;
        };

        if !thirst.drinks {
            if hunt.away.is_some_and(|away| away < spot.distance(dragon.position) as f32) {
                // The sheep comes first.
                thirst.spot = None;
                continue;
            }
            let still = dragon.velocity.length() < 2.0 * unit(anatomy);
            thirst.drinks = hunt.wants() && !leaves && still;
        }
        hunt.rests(thirst.drinks);
    }
}
