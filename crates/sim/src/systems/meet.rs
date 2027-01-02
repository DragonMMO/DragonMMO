//! Jaws close, claws catch, crashes hurt, roars are heard, and nobody stays inside somebody else, but for those who hold each other.

use bevy_ecs::prelude::*;
use defs::{Biting, Changeable, Clawing, CrashHarm, Dodging, Grappling, Healing, Roaring};
use dragon_core::glam::Vec3A;
use flight::Mode;
use flight::anatomy::CHEST;

use crate::Id;
use crate::body::Body;
use crate::combat::{Shape, bitten, clawed, crashes, harm, keep_apart, scratched, soft, weighs};
use crate::components::{Effects, Fighter};
use crate::grapple::Grip;

type Everybody<'w, 's, 'a> = Query<'w, 's, (Entity, &'a Id, &'a Grip, &'a mut Effects, &'a mut Body, &'a mut Fighter)>;

pub(crate) fn run(
    (rules, claws, dodging): (Res<Biting>, Res<Clawing>, Res<Dodging>),
    (crash, healing, grappling): (Res<CrashHarm>, Res<Healing>, Res<Grappling>),
    roaring: Res<Roaring>,
    mut all: Everybody,
) {
    for (.., mut body, mut fighter) in &mut all {
        if fighter.beaten && body.dragon.fight.hurl.holds() {
            let Body { anatomy, dragon, .. } = &mut *body;
            dragon.fight.hurl.drops(anatomy);
        }
        fighter.speaks(&roaring);
        let harm = crashes(&crash, body.dragon.crash.blow, body.dragon.mode == Mode::Water);
        let left = fighter.life - crash.crash_leaves;
        fighter.hurt(harm.min(left));
    }
    let bites = {
        let mut shapes: Vec<_> =
            all.iter().map(|(entity, id, _, _, body, fighter)| Shape::new(&dodging, entity, id.0, body, fighter.beaten)).collect();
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
            let damage = all.get(own.entity).ok()?.3.times(Changeable::HarmDealt)
                * rules.bite_damage
                * if grip.rides() { grappling.cling_harm } else { 1.0 };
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
        let Ok((.., mut effects, mut body, mut fighter)) = all.get_mut(target.entity) else { continue };
        let Body { anatomy, dragon, .. } = &mut *body;
        let harm = effects.times(Changeable::HarmTaken) * harm(&healing, damage * soft(&healing, target.part), mass, anatomy.mass);
        let at = (target.at - dragon.position).as_vec3();
        let places = dragon.places(anatomy);
        let way = (places.at[target.piece] - Vec3A::from(at)).normalize_or(Vec3A::Y);
        dragon.flinch(anatomy, &places, target.piece, at.into(), way);
        fighter.struck(id, target.part, at, harm, None);
        effects.gets(&rules.bite_gives, weighs(&healing, mass, anatomy.mass));
    }
    swipes((&claws, &dodging, &healing), &mut all);
    keep_apart(&mut all);
}

/// Claws of a swipe catch on whoever is there. What a rake does to a back is the business of the system `wrestle`.
fn swipes((claws, dodging, healing): (&Clawing, &Dodging, &Healing), all: &mut Everybody) {
    let swipes = {
        if !all.iter().any(|(.., body, _)| body.dragon.fight.rake.catches(&body.anatomy)) {
            return;
        }
        let mut shapes: Vec<_> =
            all.iter().map(|(entity, id, _, _, body, fighter)| Shape::new(dodging, entity, id.0, body, fighter.beaten)).collect();
        shapes.sort_by_key(|shape| shape.id);
        let swipes = shapes.iter().filter(|own| own.body.dragon.fight.rake.catches(&own.body.anatomy) && !own.beaten);
        let swipes = swipes.filter_map(|own| {
            let (_, _, grip, effects, ..) = all.get(own.entity).ok()?;
            let target = match grip.with().and_then(|with| shapes.iter().find(|shape| shape.id == with)) {
                Some(other) => clawed(claws, own, std::slice::from_ref(other), true)?,
                None => clawed(claws, own, &shapes, false)?,
            };
            let Body { anatomy, dragon, .. } = own.body;
            // How the paw goes over the skin.
            let paw = dragon.legs.feet[dragon.fight.rake.paw()];
            let damage = effects.times(Changeable::HarmDealt) * claws.claw_damage;
            Some((own.entity, own.id, (anatomy.mass, damage), dragon.places(anatomy).turn[CHEST] * Vec3A::from(paw.drift()), target))
        });
        swipes.collect::<Vec<_>>()
    };
    for (entity, id, (mass, damage), way, target) in swipes {
        if let Ok((.., mut body, mut fighter)) = all.get_mut(entity) {
            body.dragon.fight.rake.lands();
            fighter.foe = Some(target.id);
        }
        let Ok((.., mut effects, mut body, mut fighter)) = all.get_mut(target.entity) else { continue };
        let harm = effects.times(Changeable::HarmTaken) * harm(healing, damage * soft(healing, target.part), mass, body.anatomy.mass);
        let at = (target.at - body.dragon.position).as_vec3();
        scratched(&mut body, &mut fighter, id, (target.part, target.piece), (at, way), (harm, false));
        effects.gets(&claws.claw_gives, weighs(healing, mass, body.anatomy.mass));
    }
}
