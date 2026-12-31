//! Every thirsty dragon looks for water, and drinks if its player wants that.

use bevy_ecs::prelude::*;
use defs::Drinking;
use dragon_core::TICK;
use dragon_core::glam::Vec3;
use flight::pilot::unit;
use flight::{Limb, Mode, Style};

use crate::Land;
use crate::body::Body;
use crate::components::{Fighter, Hunt, Intent, Needs, Thirst};
use crate::drink::find;
use crate::grapple::Grip;
use crate::place::Place;

/// Seconds between two looks for a place to drink.
const LOOKS: f32 = 0.2; // fixed: often enough that nobody notices

pub(crate) fn run(
    rules: Res<Drinking>,
    land: Res<Land>,
    mut all: Query<(&Intent, &Body, &Needs, &Fighter, &Grip, &mut Hunt, &mut Thirst)>,
) {
    for (intent, body, needs, fighter, grip, mut hunt, mut thirst) in &mut all {
        let thirst = &mut *thirst;
        let Body { anatomy, dragon, style } = body;
        thirst.wait -= TICK as f32;
        let steer = &intent.steer;
        let leaves = steer.walk.length() > 0.1 || steer.up > 0.1; // fixed: the keys for walking and leaping are on or off
        let caved = land.island.in_cave(dragon.position);
        let holds = Limb::ALL.into_iter().any(|limb| dragon.grasp.holds(limb)) || dragon.grasp.reaches();
        // Another dragon that it could grab comes first too.
        let grabs = grip.with().is_some() || grip.near.is_some() && !thirst.drinks;
        let fights = dragon.fight.winds() || dragon.fight.lunges() || fighter.calm < rules.drink_scared || grabs;
        if *style != Style::Poses || dragon.mode == Mode::Air || holds || caved || intent.breathes || hunt.goes || fights {
            (thirst.spot, thirst.drinks, thirst.wait) = (None, false, 0.0);
            continue;
        }

        if thirst.drinks {
            // Whoever lets go of the key still gets one whole dip.
            let done = !intent.hunts && thirst.drink.dips() > 0 && thirst.drink.swallows();
            let lost = thirst.drink.comes() > rules.drink_gives_up * anatomy.pace;
            if done || lost || leaves || needs.water >= 1.0 || thirst.spot.is_none() {
                thirst.drinks = false;
                thirst.wait = 0.0;
            }
        }
        let place = Place { island: &land.island, trunks: &land.trunks, at: dragon.position, caved };
        if !thirst.drinks && needs.water >= rules.thirsty_below {
            thirst.spot = None;
        } else if thirst.wait <= 0.0 && (!thirst.drinks || dragon.mode == Mode::Water) {
            let aim = if steer.aim.is_finite() { steer.aim.with_y(0.0) } else { Vec3::ZERO };
            let view = if thirst.drinks { dragon.ahead().with_y(0.0) } else { aim };
            thirst.spot = find(&rules, &place, anatomy, dragon, view.normalize_or(dragon.ahead()));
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
            thirst.drinks = hunt.wants(intent) && !leaves && still;
        }
        // The key is for the water now, and this press has done that if it drinks.
        (hunt.prey, hunt.aim, hunt.away) = (None, None, None);
        hunt.spent |= thirst.drinks;
    }
}
