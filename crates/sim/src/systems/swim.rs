//! Every fish does what the water, its shoal and the dragons make it do.

use bevy_ecs::prelude::*;
use defs::{Changeable, Every, Fish, Swimming};
use dragon_core::glam::{DVec3, Vec3, Vec3Swizzles};
use flight::anatomy::SCALE;
use protocol::fish::Doing;

use crate::body::Body;
use crate::components::{Clock, Effects, Pastures, Swimmer};
use crate::fish::{LOOKS, Mate, Pool, Threat, Waters, lively, needs};
use crate::{Id, Land};

pub(crate) fn run(
    (land, clock, pastures): (Res<Land>, Res<Clock>, Res<Pastures>),
    (lives, sorts): (Res<Every<Swimming>>, Res<Every<Fish>>),
    mut waters: ResMut<Waters>,
    dragons: Query<(&Id, &Body, &Effects)>,
    mut all: Query<(&Id, &mut Swimmer)>,
) {
    // Everyone sees the others as they were before this tick. In a fixed order, sums come out the same after a save.
    let mut mates: Vec<Mate> = (all.iter())
        .map(|(id, fish)| Mate {
            id: id.0,
            shoal: fish.shoal,
            at: fish.position.xz(),
            yaw: fish.yaw,
            doing: fish.doing,
            goal: fish.goal,
            danger: (fish.saw && fish.doing == Doing::Flee).then_some(fish.danger),
        })
        .collect();
    mates.sort_by_key(|mate| mate.id);
    let dragons: Vec<_> = (dragons.iter())
        // fixed: how much its size counts
        .map(|(id, body, effects)| {
            let large = (0.35 + 0.65 * body.anatomy.size / SCALE) * effects.times(Changeable::Noticed);
            (id.0, body.dragon.position, body.dragon.velocity, large)
        })
        .collect();
    for (id, mut fish) in &mut all {
        let life = &lives.0[sorts.0[fish.fish as usize].swims as usize];
        let mut pool = Pool { waters: &mut waters, island: &land.island, needs: needs(fish.length) };
        if (clock.tick + id.0.0).is_multiple_of(LOOKS) && !fish.air {
            let threat = |&(id, at, velocity, large): &(_, DVec3, Vec3, f32)| {
                let to = (fish.position - at).as_vec3();
                let far = to.length();
                let toward = velocity.dot(to / far.max(1.0)).max(0.0);
                let calm = velocity.length() < life.fish_still_speed;
                (Threat { at: at.xz(), near: (far - toward * life.fish_expect) / large, calm }, id)
            };
            // Of two that are as near, always the same one, also after a save.
            let nearest = dragons.iter().map(threat).min_by(|(a, one), (b, other)| a.near.total_cmp(&b.near).then(one.cmp(other)));
            let threat = nearest.map(|(threat, _)| threat);
            let near: Vec<&Mate> = mates.iter().filter(|mate| mate.shoal == fish.shoal && mate.id != id.0).collect();
            fish.look(id.0, &mut pool, (life, &pastures.swum), &near, threat.as_ref(), lively(life, clock.hour as f32), clock.tick);
        }
        if fish.doing == Doing::Leap { fish.leap(&mut pool) } else { fish.go(&mut pool) }
    }
}
