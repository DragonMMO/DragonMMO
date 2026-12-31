//! Jaws close, crashes hurt, and nobody stays inside somebody else.

use bevy_ecs::prelude::*;
use defs::{Biting, CrashHarm, Dodging, Healing};
use dragon_core::glam::Vec3A;
use flight::Mode;
use protocol::combat::Blow;

use crate::Id;
use crate::body::Body;
use crate::combat::{Shape, bitten, crashes, harm, keep_apart, soft};
use crate::components::Fighter;

pub(crate) fn run(
    (rules, dodging, crash, healing): (Res<Biting>, Res<Dodging>, Res<CrashHarm>, Res<Healing>),
    mut all: Query<(Entity, &Id, &mut Body, &mut Fighter)>,
) {
    for (.., body, mut fighter) in &mut all {
        fighter.goes_on(&healing, body.dragon.mode);
        let harm = crashes(&crash, body.dragon.crash.blow, body.dragon.mode == Mode::Water);
        let left = fighter.life - crash.crash_leaves;
        fighter.hurt(harm.min(left));
    }
    let bites = {
        let mut shapes: Vec<_> =
            all.iter().map(|(entity, id, body, fighter)| Shape::new(&dodging, entity, id.0, body, fighter.beaten)).collect();
        // In a fixed order, or a save would decide who is first.
        shapes.sort_by_key(|shape| shape.id);
        let bites = shapes.iter().filter(|own| own.body.dragon.fight.snaps_shut(&rules, &own.body.anatomy) && !own.beaten);
        let bites = bites.filter_map(|own| Some((own.entity, own.id, own.body.anatomy.mass, bitten(&rules, own, &shapes)?)));
        bites.collect::<Vec<_>>()
    };
    for (entity, id, mass, target) in bites {
        if let Ok((.., mut body, mut fighter)) = all.get_mut(entity) {
            let Body { anatomy, dragon, .. } = &mut *body;
            dragon.fight.lands(anatomy);
            fighter.foe = Some(target.id);
        }
        let Ok((.., mut body, mut fighter)) = all.get_mut(target.entity) else { continue };
        let Body { anatomy, dragon, .. } = &mut *body;
        let harm = harm(&healing, rules.bite_damage * soft(&healing, target.part), mass, anatomy.mass);
        let at = (target.at - dragon.position).as_vec3();
        let places = dragon.places(anatomy);
        let way = (places.at[target.piece] - Vec3A::from(at)).normalize_or(Vec3A::Y);
        dragon.flinch(anatomy, &places, target.piece, at.into(), way);
        fighter.hurt(harm);
        fighter.foe = Some(id);
        let count = fighter.blow.map_or(0, |old| old.count) + 1;
        fighter.blow = Some(Blow { count, by: id, part: target.part, at, harm });
    }
    keep_apart(&mut all);
}
