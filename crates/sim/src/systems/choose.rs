//! Every dragon looks for something to catch.

use bevy_ecs::prelude::*;
use defs::{Aiming, Creature, Every, Hunting};
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, TICK, smoothstep};
use flight::{Limb, Mode, Style};

use crate::body::Body;
use crate::components::{Breed, Handling, Hunt, Intent, Stand, Thirst, Toasted};
use crate::grapple::Grip;
use crate::hunt::Seen;
use crate::place::Place;
use crate::{Id, Land};

pub(crate) fn run(
    (rules, aiming, creatures, land): (Res<Hunting>, Res<Aiming>, Res<Every<Creature>>, Res<Land>),
    animals: Query<(&Id, &Breed, &Stand, &Handling, &Toasted)>,
    mut dragons: Query<(&Id, &Intent, &Body, &Thirst, &Grip, &mut Hunt)>,
) {
    let all = || {
        animals
            .iter()
            .map(|(id, is, stand, handling, toasted)| (id.0, Seen { body: is.body(&creatures), stand, handling }, toasted.toasted))
    };
    // No dragon needs to know what another one looks at.
    dragons.par_iter_mut().for_each(|(id, intent, body, thirst, grip, mut hunt)| {
        let hunt = &mut *hunt;
        let Body { anatomy, dragon, style } = body;
        hunt.still = (hunt.still - TICK as f32).max(0.0);
        (hunt.aim, hunt.sees, hunt.away, hunt.goes) = (None, None, None, false);
        let holds = Limb::ALL.into_iter().any(|limb| dragon.grasp.holds(limb));
        if holds || dragon.mode == Mode::Water || *style != Style::Poses {
            hunt.prey = None;
            return;
        }
        // The key is for another dragon if there is one, and then claws open for that.
        if grip.with().is_some() || grip.near.is_some() {
            (hunt.prey, hunt.goes) = (None, grip.with().is_none() && dragon.mode == Mode::Air && hunt.wants(intent));
            return;
        }

        // The middle of the picture is a little below where the dragon flies.
        let aim = if intent.steer.aim.is_finite() { intent.steer.aim.normalize_or(dragon.ahead()) } else { dragon.ahead() };
        let down = aim.y.clamp(-1.0, 1.0).asin() - aiming.looks_below_flight;
        let flat = aim.with_y(0.0).normalize_or(dragon.ahead());
        let aim = flat * down.cos() + Vec3::Y * down.sin();
        let from = dragon.position + DVec3::Y * f64::from(0.9 * anatomy.size); // fixed: the shoulders of the model
        let flies = dragon.mode == Mode::Air;
        let far = if flies { rules.reach_flying } else { rules.reach_on_foot };
        // How well one could catch an animal, where less is better.
        let cost = |animal: &Seen, far: f32| {
            let to = (animal.middle() - from).as_vec3();
            let away = to.length() / anatomy.size;
            if animal.handling.held().is_some() || away > far {
                return None;
            }
            if animal.handling.falls() && away < rules.snaps_within {
                return Some(0.02 * away - 1.0); // fixed: better than anything on the ground, and the nearest first
            }
            // What is close is hard to have in the middle of the picture.
            let wide = rules.sees_within + rules.near_widens * smoothstep(9.0, 2.0, away); // fixed: from where on it fills the picture
            let angle = to.angle_between(aim);
            (angle < wide).then_some(angle + rules.far_costs * away / far)
        };

        let reaches = dragon.grasp.reaches();
        // The key is for the water if that is closer.
        let wants = hunt.wants(intent) && thirst.spot.is_none() || reaches && !flies;
        let old = hunt.prey.and_then(|prey| all().find(|(id, ..)| *id == prey)).map(|(_, animal, _)| animal);
        let old = old.filter(|animal| animal.handling.held().is_none());
        // Something in the air doesn't wait.
        let falls = all().any(|(_, animal, _)| animal.handling.falls() && cost(&animal, far).is_some());
        let stays = old.filter(|animal| !flies && (reaches || !falls || animal.handling.falls())).is_some_and(|animal| {
            // fixed: a little farther than where the hunt began, so that it doesn't end at once
            if cost(&animal, 1.5 * far).is_some() {
                hunt.look = aim;
                return wants;
            }
            // The dragon may have run past it. Only a player who looks somewhere else ends the hunt.
            reaches || wants && aim.angle_between(hunt.look) < rules.leaves_beyond
        });
        if !stays {
            let better = |a: &(f32, EntityId), b: &(f32, EntityId)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
            let costs = all().filter_map(|(id, animal, _)| {
                let again = if hunt.prey == Some(id) { rules.keeps_prey } else { 0.0 };
                cost(&animal, far).map(|cost| (cost - again, id))
            });
            hunt.prey = costs.min_by(better).map(|(_, id)| id);
            hunt.look = aim;
        }

        let chosen = all().find(|(id, ..)| Some(*id) == hunt.prey);
        hunt.away = chosen.map(|(_, animal, _)| {
            let to = (animal.middle() - from).as_vec3();
            // fixed: whoever looks straight at an animal means that
            to.length() * smoothstep(0.08, 0.22, to.angle_between(aim))
        });

        // Fire goes for it too, until it is done.
        let raw = all().find(|(id, _, toasted)| Some(*id) == hunt.prey && *toasted < rules.done_at);
        hunt.sees = raw.map(|(_, animal, _)| (animal.middle(), animal.moves()));

        // It needs a moment after it tossed something.
        let own = |animal: &Seen| {
            let loose = animal.handling.loose.as_ref();
            loose.is_some_and(|loose| loose.by == Some(id.0) && loose.since < rules.toss_pause * anatomy.pace)
        };
        if flies {
            hunt.goes = wants;
            if !wants {
                return;
            }
            // Its claws take what comes closest to them, wherever the player looks.
            let place = Place::new(&land.island, &land.trunks, dragon.position);
            let near = f64::from(rules.claws_notice * anatomy.size);
            let meets = all().filter_map(|(id, animal, _)| {
                if animal.handling.held().is_some() || own(&animal) || animal.middle().distance_squared(dragon.position) > near * near {
                    return None;
                }
                let prey = animal.prey(&land);
                let again = if reaches && hunt.prey == Some(id) { 1.0 } else { 0.0 };
                dragon.meets(anatomy, &place, &prey).map(|cost| (cost - again, id, prey))
            });
            if let Some((_, id, prey)) = meets.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))) {
                (hunt.prey, hunt.aim) = (Some(id), Some(prey));
            }
            return;
        }

        // Whoever leaps does that first.
        if wants
            && intent.steer.up <= 0.5
            && let Some((_, prey, _)) = all().find(|(id, ..)| Some(*id) == hunt.prey)
            && !own(&prey)
        {
            hunt.aim = Some(prey.prey(&land));
            hunt.goes = true;
        }
    });
}
