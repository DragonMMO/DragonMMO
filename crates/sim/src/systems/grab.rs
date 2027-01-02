//! Dragons take hold of animals, carry them, let go of them and swallow them.
//!
//! One dragon after the other does all of this. If all of them caught first and let go later, another one would get an
//! animal that two want.

use bevy_ecs::prelude::*;
use deeds::Deed;
use defs::{Carcass, Creature, DeedName, Every, Hunting};
use dragon_core::TICK;
use dragon_core::glam::Vec3;
use flight::grasp::throw;
use flight::pilot::unit;
use flight::{Dragon, Limb, Mode};

use crate::births::Remover;
use crate::body::Body;
use crate::carcass::{Loose, hang};
use crate::components::{AnimalEntity, Breed, Deeds, Handling, Hunt, Intent, Stand, Toasted};
use crate::hunt::Seen;
use crate::{Id, Land};

/// How much of an animal may be in the throat for the jaws to let go of it.
const STUCK: f32 = 0.2; // fixed: until then its head is still between the teeth

pub(crate) fn run(
    (rules, carcass, creatures, land): (Res<Hunting>, Res<Carcass>, Res<Every<Creature>>, Res<Land>),
    mut gone: Remover<AnimalEntity>,
    mut deeds: ResMut<Deeds>,
    mut dragons: Query<(&Id, &Intent, &mut Body, &mut Hunt)>,
    mut animals: Query<(Entity, &Id, &Breed, &mut Stand, &mut Handling, &Toasted)>,
) {
    // In a fixed order, or a save would decide who is first.
    let mut dragons: Vec<_> = dragons.iter_mut().collect();
    dragons.sort_by_key(|dragon| dragon.0.0);
    let mut herd: Vec<_> = animals.iter_mut().collect();
    herd.sort_by_key(|(_, id, ..)| id.0);

    for (id, intent, body, hunt) in &mut dragons {
        let id = id.0;
        let Body { anatomy, dragon, .. } = &mut **body;
        let hunt = &mut **hunt;
        if hunt.goes
            && let Some((_, _, is, stand, handling, _)) = herd.iter_mut().find(|(_, id, ..)| Some(id.0) == hunt.prey)
            && handling.held().is_none()
            && handling.loose.as_ref().is_none_or(|loose| loose.lies <= carcass.rot_seconds)
            && let Some((limb, gap)) = dragon.catches(anatomy, &Seen { body: is.body(&creatures), stand, handling }.prey(&land))
        {
            let loose = handling.loose.get_or_insert_with(|| Loose::new(stand));
            loose.held = Some((id, limb));
            loose.off = dragon.hold(anatomy, limb).1.inverse() * gap;
            (loose.by, loose.since, loose.lies) = (Some(id), 0.0, 0.0);
            (hunt.kept, hunt.eats, hunt.spent, hunt.pressed) = (intent.hunts.then_some(0.0), false, true, false);
        }

        // The key.
        let has = |limb: Limb, dragon: &Dragon| dragon.grasp.holds(limb);
        let paw = [Limb::Right, Limb::Left].into_iter().find(|&limb| has(limb, dragon));
        // Whoever presses it during a toss already means the catch after that.
        let holds = paw.is_some() || has(Limb::Jaws, dragon) && !dragon.grasp.tosses();
        hunt.kept = hunt.kept.filter(|_| intent.hunts && holds).map(|kept| kept + TICK as f32);
        hunt.eats = holds && (hunt.eats || hunt.pressed || hunt.kept.is_some_and(|kept| kept > rules.eats_after_seconds));
        hunt.spent |= intent.hunts && holds;
        if !dragon.grasp.tosses() {
            hunt.pressed = false;
        }
        if std::mem::take(&mut hunt.drops) && holds {
            if let Some(paw) = paw {
                dragon.grasp.free(paw);
            } else if dragon.grasp.eats() && dragon.grasp.swallowed(anatomy)[1] < STUCK {
                dragon.grasp.free(Limb::Jaws);
            } else {
                dragon.grasp.toss(anatomy);
            }
            (hunt.eats, hunt.kept) = (false, None);
        }
        // For fire, and for a landing on all four feet, it takes what a paw has into its mouth.
        // fixed: the key for going down is on or off
        let lands = dragon.mode == Mode::Air && intent.steer.up < -0.1;
        let brings = paw.is_some() && !has(Limb::Jaws, dragon) && (intent.breathes || lands);
        if hunt.eats || brings {
            dragon.grasp.eat(anatomy);
        }
        if let Some(paw) = paw.filter(|_| dragon.mode != Mode::Air) {
            dragon.grasp.free(paw);
        }
        let passes = dragon.grasp.passes();
        if let Some(paw) = passes {
            dragon.grasp.pass(paw);
        }
        let tossed = dragon.grasp.tossed();
        if tossed {
            dragon.grasp.free(Limb::Jaws);
        }

        for (entity, animal, is, stand, handling, toasted) in &mut herd {
            let Some((_, limb)) = handling.held().filter(|held| held.0 == id) else { continue };
            let body = is.body(&creatures);
            let middle = stand.middle(body, handling);
            let Some(loose) = &mut handling.loose else { continue };
            if passes == Some(limb) {
                let (at, turn) = dragon.hold(anatomy, Limb::Jaws);
                loose.held = Some((id, Limb::Jaws));
                loose.off = turn.inverse() * ((middle - dragon.position).as_vec3() - at);
            } else if tossed && limb == Limb::Jaws {
                loose.let_go(throw(anatomy, dragon.velocity));
                // It turns over in the air.
                loose.spin = dragon.turn * Vec3::X * 5.0; // fixed: radians per second, about once around in a usual toss
            } else if !dragon.grasp.holds(limb) {
                let velocity = loose.velocity.clamp_length_max(dragon.velocity.length() + 2.0 * unit(anatomy));
                loose.let_go(velocity);
            } else if limb == Limb::Jaws && dragon.grasp.swallowed(anatomy)[1] >= 1.0 {
                dragon.grasp.done();
                deeds.now.push(Deed {
                    to: Some(animal.0),
                    creature: Some((is.creature, is.form)),
                    toasted: toasted.toasted,
                    much: body.weighs,
                    ..Deed::new(DeedName::Eats, id, middle)
                });
                hunt.eats = false;
                gone.remove(*entity);
            } else {
                hang(&carcass, body, stand, handling, dragon, anatomy);
            }
        }
    }
}
