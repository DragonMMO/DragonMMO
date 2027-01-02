//! Fire hurts and pushes the dragons that it hits, and they burn for a while.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use defs::{Changeable, FireHarm, Healing};
use dragon_core::{EntityId, TICK};
use flight::{Mode, Part};

use crate::Id;
use crate::body::Body;
use crate::breath::Jet;
use crate::combat::{harm, soft, weighs};
use crate::components::{Effects, Fighter};
use crate::splash::Contact;

/// Ticks of the fire that each drop does the damage of.
const HOT: f32 = 0.8; // fixed: two drops come in a tick, and never all of them hit
/// How hard a drop pushes what it hits, compared with a bite. The tail is thin, and lashes about in the jet anyway.
const PUSHES: f32 = 0.16; // fixed: how a body moves in a jet, which only has to look right
const LASHES: f32 = 0.035; // fixed: how a body moves in a jet, which only has to look right

pub(crate) fn run(
    (rules, healing): (Res<FireHarm>, Res<Healing>),
    fires: Query<(&Id, &Jet)>,
    mut all: Query<(&Id, &mut Body, &mut Fighter, &mut Effects)>,
) {
    let mut hits: Vec<(EntityId, &Contact)> = fires.iter().flat_map(|(id, jet)| jet.hits.iter().map(move |hit| (id.0, hit))).collect();
    if hits.is_empty() {
        return;
    }
    // Whoever hits the same one keeps the order of its drops.
    hits.sort_by_key(|(from, hit)| (hit.on, *from));
    let fierce =
        |(id, body, _, effects): (&Id, &Body, &Fighter, &Effects)| (id.0, (body.anatomy.mass, effects.times(Changeable::HarmDealt)));
    let from_whom: HashMap<EntityId, (f32, f32)> = all.iter().map(fierce).collect();
    all.par_iter_mut().for_each(|(id, mut body, mut fighter, mut effects)| {
        let first = hits.partition_point(|(_, hit)| hit.on < id.0);
        let own = hits[first..].iter().take_while(|(_, hit)| hit.on == id.0);
        if own.clone().next().is_none() {
            return;
        }
        let Body { anatomy, dragon, .. } = &mut *body;
        let places = dragon.places(anatomy);
        for (from, hit) in own {
            let way = hit.velocity.normalize_or_zero().into();
            let much = if hit.part == Part::Tail { LASHES } else { PUSHES };
            dragon.recoils(anatomy, &places, hit.body, hit.at.into(), way, much);
            if fighter.beaten || dragon.mode == Mode::Water {
                continue;
            }
            let (mass, dealt) = from_whom.get(from).copied().unwrap_or((anatomy.mass, 1.0));
            let harm = harm(&healing, dealt * rules.fire_damage * soft(&healing, hit.part), mass, anatomy.mass);
            fighter.hurt(harm * effects.times(Changeable::HarmTaken) * HOT * TICK as f32);
            (fighter.foe, fighter.harmed_by) = (Some(*from), Some(*from));
            effects.gets(&rules.fire_gives, weighs(&healing, mass, anatomy.mass));
        }
    });
}
