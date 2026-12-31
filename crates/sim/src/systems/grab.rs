//! Dragons take hold, carry, let go and eat, and what nobody holds falls.

use bevy_ecs::prelude::*;
use defs::Diet;
use dragon_core::TICK;
use dragon_core::glam::Vec3;
use flight::grasp::throw;
use flight::pilot::unit;
use flight::{Dragon, Limb, Mode};

use crate::births::Remover;
use crate::breath::Breath;
use crate::components::{Needs, SheepEntity};
use crate::hunt::{Hunt, Hunting, Loose};
use crate::sheep::Sheep;
use crate::{Body, Id, Land, Wish};

pub(crate) fn run(
    (hunting, diet, land): (Res<Hunting>, Res<Diet>, Res<Land>),
    mut gone: Remover<SheepEntity>,
    mut dragons: Query<(&Id, &Wish, &mut Body, &mut Hunt, &mut Needs, &Breath)>,
    mut sheep: Query<(Entity, &Id, &mut Sheep), Without<Body>>,
) {
    // In a fixed order, or a save would decide who is first.
    let mut dragons: Vec<_> = dragons.iter_mut().collect();
    dragons.sort_by_key(|dragon| dragon.0.0);
    let mut flock: Vec<_> = sheep.iter_mut().collect();
    flock.sort_by_key(|(_, id, _)| id.0);
    // First they all move, like the dragons did, or at full speed one would grab a tick beside them.
    for (entity, _, sheep) in &mut flock {
        let Some(loose) = &mut sheep.loose else { continue };
        if let Some((by, _)) = loose.held {
            // Its dragon has left.
            if dragons.binary_search_by(|dragon| dragon.0.0.cmp(&by)).is_err() {
                let velocity = loose.velocity;
                loose.let_go(velocity);
            }
            continue;
        }
        if loose.lies > hunting.lies {
            gone.remove(*entity);
            continue;
        }
        sheep.fall(&land, &hunting);
    }

    for (id, wish, body, hunt, needs, breath) in &mut dragons {
        let id = id.0;
        let Body { anatomy, dragon, .. } = &mut **body;
        let hunt = &mut **hunt;
        if hunt.hunts
            && let Some((_, _, sheep)) = flock.iter_mut().find(|(_, id, _)| Some(id.0) == hunt.prey)
            && sheep.held().is_none()
            && sheep.loose.as_ref().is_none_or(|loose| loose.lies <= hunting.lies)
            && let Some((limb, gap)) = dragon.catches(anatomy, &sheep.prey(&land, &hunting))
        {
            let new = Loose::new(sheep);
            let loose = sheep.loose.get_or_insert(new);
            loose.held = Some((id, limb));
            loose.off = dragon.hold(anatomy, limb).1.inverse() * gap;
            (loose.by, loose.since, loose.lies) = (Some(id), 0.0, 0.0);
            (hunt.kept, hunt.eats, hunt.spent, hunt.pressed) = (hunt.wish.then_some(0.0), false, true, false);
        }

        // The key.
        let has = |limb: Limb, dragon: &Dragon| dragon.grasp.holds(limb);
        let paw = [Limb::Right, Limb::Left].into_iter().find(|&limb| has(limb, dragon));
        // Whoever presses it during a toss already means the catch after that.
        let holds = paw.is_some() || has(Limb::Jaws, dragon) && !dragon.grasp.tosses();
        hunt.kept = hunt.kept.filter(|_| hunt.wish && holds).map(|kept| kept + TICK as f32);
        hunt.eats = holds && (hunt.eats || hunt.pressed || hunt.kept.is_some_and(|kept| kept > hunting.eats));
        hunt.spent |= hunt.wish && holds;
        if !dragon.grasp.tosses() {
            hunt.pressed = false;
        }
        if std::mem::take(&mut hunt.drops) && holds {
            if let Some(paw) = paw {
                dragon.grasp.free(paw);
            } else if dragon.grasp.eats() && dragon.grasp.swallowed(anatomy)[1] < 0.2 {
                dragon.grasp.free(Limb::Jaws);
            } else {
                dragon.grasp.toss(anatomy);
            }
            (hunt.eats, hunt.kept) = (false, None);
        }
        // For fire, and for a landing on all four feet, it takes what a paw has into its mouth.
        let brings = paw.is_some() && !has(Limb::Jaws, dragon) && (breath.wish || dragon.mode == Mode::Air && wish.0.up < -0.1);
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

        for (entity, _, sheep) in &mut flock {
            let Some((_, limb)) = sheep.held().filter(|held| held.0 == id) else { continue };
            let middle = sheep.middle();
            let mass = hunting.weighs(sheep.kind);
            let toasted = sheep.toasted;
            let Some(loose) = &mut sheep.loose else { continue };
            if passes == Some(limb) {
                let (at, turn) = dragon.hold(anatomy, Limb::Jaws);
                loose.held = Some((id, Limb::Jaws));
                loose.off = turn.inverse() * ((middle - dragon.position).as_vec3() - at);
            } else if tossed && limb == Limb::Jaws {
                loose.let_go(throw(anatomy, dragon.velocity));
                // It turns over in the air.
                loose.spin = dragon.turn * Vec3::X * 5.0;
            } else if !dragon.grasp.holds(limb) {
                let velocity = loose.velocity.clamp_length_max(dragon.velocity.length() + 2.0 * unit(anatomy));
                loose.let_go(velocity);
            } else if limb == Limb::Jaws && dragon.grasp.swallowed(anatomy)[1] >= 1.0 {
                dragon.grasp.done();
                needs.eat(&diet, anatomy, mass, toasted);
                hunt.eats = false;
                gone.remove(*entity);
            } else {
                sheep.hang(&hunting, dragon, anatomy);
            }
        }
    }
}
