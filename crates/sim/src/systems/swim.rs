//! Every trout does what the water, its shoal and the dragons make it do.

use bevy_ecs::prelude::*;
use defs::{Every, Shoal, TroutLife};
use dragon_core::glam::{DVec3, Vec3, Vec3Swizzles};
use flight::anatomy::SCALE;
use protocol::trout::Doing;

use crate::body::Body;
use crate::components::{Clock, Swimmer};
use crate::trout::{LOOKS, Mate, Pool, Threat, Waters, lively, needs};
use crate::{Id, Land};

pub(crate) fn run(
    (land, life, shoals, clock): (Res<Land>, Res<TroutLife>, Res<Every<Shoal>>, Res<Clock>),
    mut waters: ResMut<Waters>,
    dragons: Query<(&Id, &Body)>,
    mut all: Query<(&Id, &mut Swimmer)>,
) {
    // Everyone sees the others as they were before this tick. In a fixed order, sums come out the same after a save.
    let mut mates: Vec<Mate> = (all.iter())
        .map(|(id, trout)| Mate {
            id: id.0,
            shoal: trout.shoal,
            at: trout.position.xz(),
            yaw: trout.yaw,
            doing: trout.doing,
            goal: trout.goal,
            danger: (trout.saw && trout.doing == Doing::Flee).then_some(trout.danger),
        })
        .collect();
    mates.sort_by_key(|mate| mate.id);
    let dragons: Vec<_> = (dragons.iter())
        // fixed: how much its size counts
        .map(|(id, body)| (id.0, body.dragon.position, body.dragon.velocity, 0.35 + 0.65 * body.anatomy.size / SCALE))
        .collect();
    let lively = lively(&life, clock.hour as f32);
    for (id, mut trout) in &mut all {
        let mut pool = Pool { waters: &mut waters, island: &land.island, needs: needs(trout.length) };
        if (clock.tick + id.0.0).is_multiple_of(LOOKS) && !trout.air {
            let threat = |&(id, at, velocity, large): &(_, DVec3, Vec3, f32)| {
                let to = (trout.position - at).as_vec3();
                let far = to.length();
                let toward = velocity.dot(to / far.max(1.0)).max(0.0);
                let calm = velocity.length() < life.fish_still_speed;
                (Threat { at: at.xz(), near: (far - toward * life.fish_expect) / large, calm }, id)
            };
            // Of two that are as near, always the same one, also after a save.
            let nearest = dragons.iter().map(threat).min_by(|(a, one), (b, other)| a.near.total_cmp(&b.near).then(one.cmp(other)));
            let threat = nearest.map(|(threat, _)| threat);
            let near: Vec<&Mate> = mates.iter().filter(|mate| mate.shoal == trout.shoal && mate.id != id.0).collect();
            trout.look(id.0, &mut pool, (&life, &shoals.0), &near, threat.as_ref(), lively, clock.tick);
        }
        if trout.doing == Doing::Leap { trout.leap(&mut pool) } else { trout.go(&mut pool) }
    }
}
