//! Dragons that hold each other move together, after all others have moved.

use bevy_ecs::prelude::*;
use defs::{Changeable, Clawing, Grappling, Healing};
use dragon_core::TICK;
use flight::grapple::{Side, rides};

use crate::body::Body;
use crate::combat::weighs;
use crate::components::{Effects, Fighter, Hunt, Intent};
use crate::grapple::{Grip, Wrestler, part, place, rake, sorted};
use crate::{Id, Land, Moves};

// fixed: how hard they push each other off, and the moment in which both bodies find to each other
pub(crate) fn run(
    (rules, claws, healing): (Res<Grappling>, Res<Clawing>, Res<Healing>),
    (land, moves): (Res<Land>, Res<Moves>),
    mut all: Query<(&Id, &Intent, &mut Body, &mut Fighter, &mut Grip, &mut Hunt)>,
    mut on: Query<(&Id, &mut Effects)>,
) {
    if all.iter().all(|(.., grip, _)| grip.hold.is_none()) {
        return;
    }
    let dt = TICK as f32;
    let mut list = sorted(all.iter_mut());
    for i in 0..list.len() {
        let Some(mut hold) = list[i].grip.hold.take() else { continue };
        let Ok(j) = list.binary_search_by_key(&hold.whom, |one| one.id) else {
            list[i].grip.hold = Some(hold);
            continue;
        };
        let Ok([own, other]) = list.get_disjoint_mut([i, j]) else { continue };
        hold.since += dt;
        let threw = |one: &Wrestler| one.body.dragon.fight.threw(&moves.0.dodging, &one.body.anatomy);
        let jerks = [threw(own), threw(other)];
        let around = place(&land, own.body.dragon.position);
        let touches;
        let spent;
        let mut tears = false;
        if let Some(knot) = &mut hold.knot {
            let stands = knot.stands;
            let goals = [own.pulls(stands), other.pulls(stands)];
            knot.pass(&rules, [own.one(), other.one()], [&goals[0], &goals[1]], &around);
            let hits = [0, 1].map(|which| {
                let (one, two) = if which == 0 { (&mut *own, &*other) } else { (&mut *other, &*own) };
                let Body { anatomy, dragon, .. } = &mut *one.body;
                let berth = knot.berth(which, anatomy, &around);
                dragon.clings(&rules, anatomy, &moves.0, &around, &berth, two.one())
            });
            let Body { anatomy, dragon, .. } = &mut *own.body;
            dragon.clutches(anatomy, other.one(), Some((knot, 0)), &around);
            let Body { anatomy, dragon, .. } = &mut *other.body;
            dragon.clutches(anatomy, own.one(), Some((knot, 1)), &around);
            touches = hits[0] || hits[1];
            hold.torn += rules.wrestle_tears * f32::from(jerks[1]) + rules.wrestle_tears * f32::from(jerks[0]);
            spent = hold.torn + hold.since / rules.wrestles_seconds >= 1.0;
        } else {
            let heavier = (other.body.anatomy.mass / own.body.anatomy.mass)
                .powf(healing.weight_counts)
                .clamp(healing.weight_least, healing.weight_most);
            let berth = rides(own.one(), other.one(), &around);
            let Body { anatomy, dragon, .. } = &mut *own.body;
            touches = dragon.clings(&rules, anatomy, &moves.0, &around, &berth, other.one());
            dragon.clutches(anatomy, other.one(), None, &around);
            // It costs strength to hang on, and more when the other one throws itself about. Whoever draws its paws back for a
            // rake has given the strength for that already. Only a jerk still throws it off then, if nothing more is left.
            let rakes = dragon.fight.rake.both();
            let costs = if rakes { 0.0 } else { rules.cling_drains * dt } + rules.cling_tears * f32::from(jerks[1]);
            dragon.reserve = (dragon.reserve - costs * heavier).max(0.0);
            spent = dragon.reserve <= 0.0 && (!rakes || jerks[1]);
            tears = dragon.fight.rake.tears(anatomy);
        }
        for (one, jerks) in [&mut *own, &mut *other].into_iter().zip(jerks) {
            one.grip.jerks += u32::from(jerks);
        }
        let front = hold.side == Side::Front;
        let since = hold.since;
        own.grip.hold = Some(hold);
        // They hit the land with all the speed that they have. What happens then is the business of their bodies.
        if tears {
            let times = |who, what| on.iter().find(|(id, _)| id.0 == who).map_or(1.0, |(_, effects)| effects.times(what));
            let much = times(own.id, Changeable::HarmDealt) * times(other.id, Changeable::HarmTaken);
            rake((&rules, &claws, &healing), much, own, other);
            if let Some((_, mut effects)) = on.iter_mut().find(|(id, _)| id.0 == other.id) {
                effects.gets(&claws.rake_gives, weighs(&healing, own.body.anatomy.mass, other.body.anatomy.mass));
            }
        } else if touches && since > 0.25 {
            part(&rules, own, other, if front { 0.0 } else { 0.5 });
        } else if spent {
            part(&rules, own, other, 1.3);
        }
    }
}
