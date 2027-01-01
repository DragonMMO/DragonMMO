//! Jaws close, crashes hurt, and nobody stays inside somebody else, but for those who hold each other.

use bevy_ecs::prelude::*;
use defs::{Biting, CrashHarm, Dodging, Grappling, Healing};
use dragon_core::glam::Vec3A;
use flight::Mode;

use crate::Id;
use crate::body::Body;
use crate::combat::{Shape, bitten, crashes, harm, keep_apart, soft};
use crate::components::Fighter;
use crate::grapple::Grip;

pub(crate) fn run(
    (rules, dodging, crash, healing): (Res<Biting>, Res<Dodging>, Res<CrashHarm>, Res<Healing>),
    grappling: Res<Grappling>,
    mut all: Query<(Entity, &Id, &Grip, &mut Body, &mut Fighter)>,
) {
    for (.., mut body, mut fighter) in &mut all {
        if fighter.beaten && body.dragon.fight.hurl.holds() {
            let Body { anatomy, dragon, .. } = &mut *body;
            dragon.fight.hurl.drops(anatomy);
        }
        fighter.goes_on(&healing, body.dragon.mode);
        let harm = crashes(&crash, body.dragon.crash.blow, body.dragon.mode == Mode::Water);
        let left = fighter.life - crash.crash_leaves;
        fighter.hurt(harm.min(left));
    }
    let bites = {
        let mut shapes: Vec<_> =
            all.iter().map(|(entity, id, _, body, fighter)| Shape::new(&dodging, entity, id.0, body, fighter.beaten)).collect();
        // In a fixed order, or a save would decide who is first.
        shapes.sort_by_key(|shape| shape.id);
        let bites = shapes.iter().filter(|own| own.body.dragon.fight.snaps_shut(&rules, &own.body.anatomy) && !own.beaten);
        let bites = bites.filter_map(|own| {
            let grip = all.get(own.entity).ok()?.2;
            let target = match grip.with().and_then(|with| shapes.iter().find(|shape| shape.id == with)) {
                // Whoever has hold of somebody doesn't miss, and nobody slips away there.
                Some(other) => bitten(&rules, own, std::slice::from_ref(other), true)?,
                None => bitten(&rules, own, &shapes, false)?,
            };
            let damage = rules.bite_damage * if grip.rides() { grappling.cling_harm } else { 1.0 };
            Some((own.entity, own.id, (own.body.anatomy.mass, damage), target))
        });
        bites.collect::<Vec<_>>()
    };
    for (entity, id, (mass, damage), target) in bites {
        if let Ok((.., mut body, mut fighter)) = all.get_mut(entity) {
            let Body { anatomy, dragon, .. } = &mut *body;
            dragon.fight.lands(anatomy);
            fighter.foe = Some(target.id);
        }
        let Ok((.., mut body, mut fighter)) = all.get_mut(target.entity) else { continue };
        let Body { anatomy, dragon, .. } = &mut *body;
        let harm = harm(&healing, damage * soft(&healing, target.part), mass, anatomy.mass);
        let at = (target.at - dragon.position).as_vec3();
        let places = dragon.places(anatomy);
        let way = (places.at[target.piece] - Vec3A::from(at)).normalize_or(Vec3A::Y);
        dragon.flinch(anatomy, &places, target.piece, at.into(), way);
        fighter.struck(id, target.part, at, harm);
    }
    keep_apart(&mut all);
}
