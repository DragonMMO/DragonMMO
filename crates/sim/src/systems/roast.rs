//! Fire toasts what it touches, and nobody survives much of it. Balls of it throw animals away. Burning grass does it more slowly.

use bevy_ecs::prelude::*;
use defs::{Creature, Every, FireBreath, Roasting};
use dragon_core::{TICK, smoothstep};
use flight::Limb;

use crate::body::Body;
use crate::breath::Jet;
use crate::carcass::{Loose, tossed};
use crate::components::{BreathReserve, Breed, Burning, Clock, Fireballs, Handling, Stand, Toasted};
use crate::splash::around;
use crate::{Id, Land};

pub(crate) fn run(
    (rules, fire, creatures): (Res<Roasting>, Res<FireBreath>, Res<Every<Creature>>),
    (clock, land, ground): (Res<Clock>, Res<Land>, Res<Burning>),
    balls: Res<Fireballs>,
    dragons: Query<(&Id, &Body, &BreathReserve, &Jet)>,
    mut animals: Query<(&Breed, &Stand, &mut Handling, &mut Toasted)>,
) {
    let mut fires: Vec<_> = dragons.iter().filter_map(|fire| Some((fire, around(&fire.3.drops)?))).collect();
    fires.sort_by_key(|((id, ..), _)| id.0);
    animals.par_iter_mut().for_each(|(is, stand, mut handling, mut toasted)| {
        let body = is.body(&creatures);
        let (middle, size) = (stand.middle(body, &handling), body.size);
        for blast in &balls.blasts {
            tossed(blast, body, stand, &mut handling, &mut toasted);
        }
        // Whose fire it is, and how much of the heat comes from the hottest one.
        let (mut heat, mut own, mut hottest) = (0.0, None, 0.0);
        let mut adds = |from: f32, id: &Id| {
            heat += from;
            if from > hottest {
                (own, hottest) = (Some(id.0), from);
            }
        };
        for ((id, body, breath, jet), [low, high]) in &fires {
            let reach = f64::from(0.45 * size + 0.75 * body.anatomy.growth); // fixed: how thick an animal and the flames are
            // fixed: metres, farther than any breath
            if middle.distance(body.dragon.position) > 160.0 {
                continue;
            }
            if handling.held() == Some((id.0, Limb::Jaws)) {
                // Between its own teeth, behind where the jet begins.
                adds(rules.jaws_heat * smoothstep(fire.opens_at, 1.0, breath.flame.length()), id);
                continue;
            }
            if middle.cmplt(*low - reach).any() || middle.cmpgt(*high + reach).any() {
                continue;
            }
            let near = jet.drops.iter().filter(|drop| drop.at.distance_squared(middle) < reach * reach);
            adds(near.map(|drop| 1.0 - drop.age).sum::<f32>(), id);
        }
        let above = (middle.y - f64::from(land.island.height(middle.x, middle.z))) as f32;
        // That alone doesn't burn a meal.
        // fixed: how high burning grass is, and how wide an animal
        if toasted.toasted < 1.0 && (-0.5..1.5 * size).contains(&above) && ground.burns.burning(middle, 0.8 * size, clock.tick) {
            heat += rules.grass_heat;
        }
        if heat <= 0.0 {
            return;
        }
        let hot = 1.0 - (-heat / rules.full_heat).exp();
        let now = (toasted.toasted + hot * TICK as f32 / rules.roast_seconds).min(2.0);
        toasted.toasted = now;
        toasted.by = own.or(toasted.by);
        if now > rules.dies_at {
            handling.loose.get_or_insert_with(|| Loose::new(stand)).alive = false;
        }
    });
}
