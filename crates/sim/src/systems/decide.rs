//! Opponents decide what their dragons want, as players do for theirs.

use bevy_ecs::prelude::*;
use defs::{Biting, Clawing, FlightFeel, Hunting, OpponentMind};
use dragon_core::glam::{Quat, Vec3};
use dragon_core::{EntityId, TICK};
use flight::{Mode, Steer};

use crate::births::Remover;
use crate::body::Body;
use crate::components::{DragonEntity, Fighter, Hunt, Intent};
use crate::grapple::Grip;
use crate::minds::{Plan, Rival, Seen, front};
use crate::place::Place;
use crate::{Id, Land};

/// How far it turns away from where it flies while nobody is there, in radians.
const ROUND: f32 = 0.4; // fixed: a wide bow

pub(crate) fn run(
    (rules, biting, clawing): (Res<OpponentMind>, Res<Biting>, Res<Clawing>),
    (hunting, feel, land): (Res<Hunting>, Res<FlightFeel>, Res<Land>),
    mut gone: Remover<DragonEntity>,
    mut all: Query<(Entity, &Id, &Body, &Grip, &mut Intent, &mut Fighter, &mut Hunt, Option<&mut Rival>)>,
) {
    if all.iter().all(|(.., mind)| mind.is_none()) {
        return;
    }
    let mut others: Vec<(EntityId, Seen, bool)> = all
        .iter()
        .map(|(_, id, body, _, intent, fighter, _, mind)| {
            let dragon = &body.dragon;
            let flies = dragon.mode == Mode::Air;
            let bites = dragon.fight.winds() || dragon.fight.lunges();
            let swipes = dragon.fight.rake.winds(&body.anatomy) || dragon.fight.rake.cuts(&body.anatomy);
            let (at, winds) = (dragon.throat(&body.anatomy), bites || swipes);
            let caved = land.island.in_cave(dragon.position);
            let down = fighter.beaten || dragon.mode == Mode::Water || caved;
            let front = front(
                &land,
                rules.shows_ahead,
                at,
                body.anatomy.size,
                if intent.steer.aim.is_finite() { intent.steer.aim } else { Vec3::ZERO },
                dragon.ahead(),
            );
            let seen = Seen { at, velocity: dragon.velocity, ahead: dragon.ahead(), winds, down, flies, front };
            (id.0, seen, mind.is_some_and(|mind| mind.leaves))
        })
        .collect();
    others.sort_by_key(|(id, ..)| *id);
    let mut found: Vec<(EntityId, EntityId)> = Vec::new();
    for (entity, id, body, grip, mut intent, mut fighter, mut hunt, mind) in &mut all {
        let Some(mut mind) = mind else { continue };
        let Body { anatomy, dragon, .. } = body;
        let place = dragon.throat(anatomy);
        let around = Place { island: &land.island, trunks: &land.trunks, at: dragon.position, caved: land.island.in_cave(dragon.position) };
        let far = |seen: &Seen| (seen.at - place).length();
        let now = mind.foe.and_then(|foe| others.iter().find(|(id, ..)| *id == foe));
        if now.is_none_or(|(_, seen, _)| far(seen) > rules.mind_sees) {
            // The nearest one that didn't give up.
            let fights = others.iter().filter(|(other, seen, leaves)| *other != id.0 && !leaves && far(seen) < rules.mind_sees);
            let foe = fights.min_by(|a, b| far(&a.1).total_cmp(&far(&b.1))).map(|(id, ..)| *id);
            if mind.foe != foe {
                mind.foe = foe;
                mind.seen.clear();
                (mind.turns, mind.before) = (Vec3::ZERO, Vec3::ZERO);
                mind.plans(Plan::Show);
            }
        }
        let now = mind.foe.and_then(|foe| others.iter().find(|(id, ..)| *id == foe)).copied();
        if mind.leaves && !mind.stays && now.is_none_or(|(_, seen, _)| far(&seen) > rules.gone_beyond) {
            gone.remove(entity);
            continue;
        }
        let Some((foe, seen, _)) = now else {
            // Nobody is there, so it glides around.
            let circles = Quat::from_rotation_y(ROUND * mind.side) * dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z);
            // fixed: a wide bow that keeps its height
            intent.steer = Steer { aim: circles + Vec3::Y * 0.05, ahead: 1.0, ..Default::default() };
            mind.wary.past(&feel, dragon, anatomy, &around, &mut intent.steer);
            fighter.press(false);
            fighter.swipe(false);
            intent.hunts = false;
            continue;
        };
        if fighter.foe != Some(foe) {
            fighter.foe = Some(foe);
        }
        if far(&seen) < rules.mind_sees && !mind.leaves {
            found.push((foe, id.0));
        }
        mind.seen.push_back(seen);
        let late = (rules.reacts_seconds / TICK as f32).round() as usize;
        while mind.seen.len() > late + 1 {
            mind.seen.pop_front();
        }
        let grabs = if grip.with().is_some() {
            mind.clinches(&rules, anatomy, dragon, grip, &mut intent.steer, &mut fighter)
        } else {
            mind.fly(&rules, (&biting, &clawing), anatomy, dragon, &mut intent.steer, &mut fighter);
            mind.wary.past(&feel, dragon, anatomy, &around, &mut intent.steer);
            mind.wants(&rules, dragon, grip, &seen)
        };
        if grabs && !intent.hunts {
            hunt.press(&hunting);
        }
        intent.hunts = grabs;
    }
    // Whoever is hunted notices that.
    found.sort_unstable();
    for (_, id, _, _, _, mut fighter, ..) in &mut all {
        if fighter.foe.is_none()
            && let Some((_, by)) = found.iter().find(|(foe, _)| *foe == id.0)
        {
            fighter.foe = Some(*by);
        }
    }
}
