//! Dragons that are close take hold of each other, and let go.

use bevy_ecs::prelude::*;
use defs::Grappling;
use dragon_core::TICK;
use dragon_core::glam::Vec3;
use flight::Mode;
use flight::grapple::{Hide, Side, side};

use crate::body::Body;
use crate::components::{Fighter, Hunt, Intent};
use crate::grapple::{Grip, Load, Pull, STRETCHES, TORN, Wrestler, leave, part, seize, sorted};
use crate::together::together;
use crate::{Id, Land, Moves};

// fixed: how hard they push each other off, and how long a trunk is
pub(crate) fn run(
    (rules, land, moves): (Res<Grappling>, Res<Land>, Res<Moves>),
    mut all: Query<(&Id, &Intent, &mut Body, &mut Fighter, &mut Grip, &mut Hunt)>,
) {
    if all.iter().len() < 2 && all.iter().all(|(.., grip, _)| grip.with().is_none()) {
        for (_, _, mut body, _, mut grip, _) in &mut all {
            if grip.near.is_some() || grip.load.0.is_some() {
                (grip.near, grip.load) = (None, Pull(None));
                body.dragon.grasp.grabs = None;
            }
        }
        return;
    }
    let dt = TICK as f32;
    let mut list = sorted(all.iter_mut());
    for one in &mut list {
        let grip = &mut *one.grip;
        (grip.waits, grip.spared) = ((grip.waits - dt).max(0.0), (grip.spared - dt).max(0.0));
        (grip.near, grip.load) = (None, Pull(None));
        one.body.dragon.grasp.grabs = None;
    }

    // Who has to let go.
    for i in 0..list.len() {
        let Some(whom) = list[i].grip.hold.as_ref().map(|hold| hold.whom) else { continue };
        let Ok(j) = list.binary_search_by_key(&whom, |one| one.id) else {
            // The other one has left.
            leave(&rules, &mut list[i], Vec3::Y, 0.3);
            continue;
        };
        let Ok([own, other]) = list.get_disjoint_mut([i, j]) else { continue };
        let apart = (own.body.dragon.position - other.body.dragon.position).length() as f32;
        let torn = apart > TORN * (own.body.anatomy.size + other.body.anatomy.size) || other.grip.held.is_none_or(|(by, _)| by != own.id);
        // Once both paws are drawn back, they come down, even if the key for the hold is up by then.
        let stays = own.intent.hunts || own.grip.rides() && own.body.dragon.fight.rake.both();
        if !stays || !own.able() || !other.able() || torn {
            part(&rules, own, other, 0.8);
        }
    }
    for i in 0..list.len() {
        // Nobody holds it any more, however that came.
        if let Some((by, side)) = list[i].grip.held
            && !list.iter().any(|one| one.id == by && one.grip.hold.as_ref().is_some_and(|hold| hold.whom == list[i].id))
        {
            list[i].grip.held = None;
            if side == Side::Front {
                let Body { anatomy, dragon, .. } = &mut *list[i].body;
                dragon.lets_go(&rules, anatomy, Vec3::ZERO, 0.0);
            }
        }
    }

    // Who takes hold of whom.
    let looks = |own: &Wrestler| {
        let ready = own.grip.waits <= 0.0 && own.body.dragon.reserve >= rules.grab_least;
        ready && own.grip.with().is_none() && own.able() && own.free() && !land.island.in_cave(own.body.dragon.position)
    };
    // No trunk is longer than that.
    let gap = |own: &Wrestler, other: &Wrestler| {
        let off = (other.body.dragon.position - own.body.dragon.position).length() as f32;
        off - 4.0 * (own.body.anatomy.size + other.body.anatomy.size)
    };
    // The shapes of all that are close to somebody, which take the longest.
    let close = |one: &Wrestler| {
        let near = |other: &Wrestler| {
            other.id != one.id && gap(one, other) <= rules.grab_shows * one.body.anatomy.size.max(other.body.anatomy.size)
        };
        list.iter().any(near).then(|| Hide::new(one.one()))
    };
    let hides: Vec<Option<Hide>> = together(&list, 4, close);
    for i in 0..list.len() {
        let own = &list[i];
        if !looks(own) {
            continue;
        }
        let size = own.body.anatomy.size;
        let mut near: Option<(f32, usize, Vec3)> = None;
        for (j, other) in list.iter().enumerate() {
            let most = near.map_or(rules.grab_shows * size, |near| near.0);
            if j == i || gap(own, other) > most || other.grip.with().is_some() || !other.able() {
                continue;
            }
            let (Some(mine), Some(theirs)) = (&hides[i], &hides[j]) else { continue };
            if let Some((gap, way)) = mine.reach(theirs, most).filter(|(gap, _)| *gap < most) {
                near = Some((gap, j, way));
            }
        }
        let Some((gap, j, way)) = near else { continue };
        let wants = own.hunt.wants(own.intent);
        let flies = own.body.dragon.mode == Mode::Air;
        let reaches = if flies { rules.grab_reach } else { rules.grab_leap } * size;
        let free = list[j].grip.spared <= 0.0 && !list[j].body.dragon.fight.slips(&moves.0.dodging, &list[j].body.anatomy);
        let from = side(own.one(), list[j].one(), way).filter(|_| wants && free && gap < reaches);
        let whom = list[j].id;
        let own = &mut list[i];
        own.grip.near = Some(whom);
        if wants && flies && gap < STRETCHES * reaches {
            let throat = own.body.dragon.throat(&own.body.anatomy);
            own.body.dragon.grasp.grabs = Some((throat - own.body.dragon.position).as_vec3() + way);
        }
        if let Some(side) = from
            && let Ok([own, other]) = list.get_disjoint_mut([i, j])
        {
            seize(&rules, &land, own, other, side);
        }
    }

    // Whoever carries somebody feels that.
    for i in 0..list.len() {
        let Some(hold) = list[i].grip.hold.as_ref().filter(|hold| hold.side == Side::Back) else { continue };
        let Ok(j) = list.binary_search_by_key(&hold.whom, |one| one.id) else { continue };
        let Ok([own, other]) = list.get_disjoint_mut([i, j]) else { continue };
        // The one on top pulls as if it was its own body.
        let goal = own.intent.steer.goal(&other.body.dragon, &other.body.anatomy, &moves.0.feel);
        other.grip.load = Pull(Some(Load { goal, weight: own.body.anatomy.mass / other.body.anatomy.mass }));
    }
}
