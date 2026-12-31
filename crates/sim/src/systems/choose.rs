//! Every dragon looks for something to catch.

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, TICK, smoothstep};
use flight::{Limb, Mode, Style};

use crate::body::Body;
use crate::components::Intent;
use crate::hunt::{Hunt, Hunting};
use crate::place::Place;
use crate::sheep::Sheep;
use crate::{Id, Land};

pub(crate) fn run(
    hunting: Res<Hunting>,
    land: Res<Land>,
    sheep: Query<(&Id, &Sheep), Without<Body>>,
    mut dragons: Query<(&Id, &Intent, &Body, &mut Hunt)>,
) {
    for (id, intent, body, mut hunt) in &mut dragons {
        let hunt = &mut *hunt;
        let Body { anatomy, dragon, style } = body;
        hunt.left = (hunt.left - TICK as f32).max(0.0);
        (hunt.aim, hunt.sees, hunt.hunts) = (None, None, false);
        let holds = Limb::ALL.into_iter().any(|limb| dragon.grasp.holds(limb));
        if holds || dragon.mode == Mode::Water || *style != Style::Poses {
            hunt.prey = None;
            continue;
        }

        // The middle of the picture is a little below where the dragon flies.
        let aim = if intent.steer.aim.is_finite() { intent.steer.aim.normalize_or(dragon.ahead()) } else { dragon.ahead() };
        let down = aim.y.clamp(-1.0, 1.0).asin() - hunting.below;
        let flat = aim.with_y(0.0).normalize_or(dragon.ahead());
        let aim = flat * down.cos() + Vec3::Y * down.sin();
        let from = dragon.position + DVec3::Y * f64::from(0.9 * anatomy.size);
        let flies = dragon.mode == Mode::Air;
        let far = if flies { hunting.far.0 } else { hunting.far.1 };
        // How well one could catch a sheep, where less is better.
        let cost = |sheep: &Sheep, far: f32| {
            let to = (sheep.middle() - from).as_vec3();
            let away = to.length() / anatomy.size;
            if sheep.held().is_some() || away > far {
                return None;
            }
            if sheep.falls() && away < 25.0 {
                return Some(0.02 * away - 1.0);
            }
            // What is close is hard to have in the middle of the picture.
            let wide = hunting.sees + 0.9 * smoothstep(9.0, 2.0, away);
            let angle = to.angle_between(aim);
            (angle < wide).then_some(angle + 0.35 * away / far)
        };

        let reaches = dragon.grasp.reaches();
        let wants = (intent.hunts || hunt.left > 0.0) && !hunt.spent || reaches && !flies;
        let old = hunt.prey.and_then(|prey| sheep.iter().find(|(id, _)| id.0 == prey)).map(|(_, sheep)| sheep);
        let old = old.filter(|sheep| sheep.held().is_none());
        // Something in the air doesn't wait.
        let falls = sheep.iter().any(|(_, sheep)| sheep.falls() && cost(sheep, far).is_some());
        let stays = old.filter(|sheep| !flies && (reaches || !falls || sheep.falls())).is_some_and(|sheep| {
            if cost(sheep, 1.5 * far).is_some() {
                hunt.look = aim;
                return wants;
            }
            // The dragon may have run past it. Only a player who looks somewhere else ends the hunt.
            reaches || wants && aim.angle_between(hunt.look) < hunting.leaves
        });
        if !stays {
            let better = |a: &(f32, EntityId), b: &(f32, EntityId)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
            let costs = sheep.iter().filter_map(|(id, sheep)| {
                let again = if hunt.prey == Some(id.0) { 0.12 } else { 0.0 };
                cost(sheep, far).map(|cost| (cost - again, id.0))
            });
            hunt.prey = costs.min_by(better).map(|(_, id)| id);
            hunt.look = aim;
        }

        // Fire goes for it too, until it is done.
        let raw = sheep.iter().find(|(id, sheep)| Some(id.0) == hunt.prey && sheep.toasted < 1.2);
        hunt.sees = raw.map(|(_, sheep)| (sheep.middle(), sheep.moves()));

        // It needs a moment after it tossed something.
        let own = |sheep: &Sheep| sheep.loose.as_ref().is_some_and(|loose| loose.by == Some(id.0) && loose.since < 0.7 * anatomy.pace);
        if flies {
            hunt.hunts = wants;
            if !wants {
                continue;
            }
            // Its claws take what comes closest to them, wherever the player looks.
            let place =
                Place { island: &land.island, trunks: &land.trunks, at: dragon.position, caved: land.island.in_cave(dragon.position) };
            let near = f64::from(40.0 * anatomy.size);
            let meets = sheep.iter().filter_map(|(id, sheep)| {
                if sheep.held().is_some() || own(sheep) || sheep.middle().distance_squared(dragon.position) > near * near {
                    return None;
                }
                let prey = sheep.prey(&land, &hunting);
                let again = if reaches && hunt.prey == Some(id.0) { 1.0 } else { 0.0 };
                dragon.meets(anatomy, &place, &prey).map(|cost| (cost - again, id.0, prey))
            });
            if let Some((_, id, prey)) = meets.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))) {
                (hunt.prey, hunt.aim) = (Some(id), Some(prey));
            }
            continue;
        }

        // Whoever leaps does that first.
        if wants
            && intent.steer.up <= 0.5
            && let Some((_, prey)) = sheep.iter().find(|(id, _)| Some(id.0) == hunt.prey)
            && !own(prey)
        {
            hunt.aim = Some(prey.prey(&land, &hunting));
            hunt.hunts = true;
        }
    }
}
