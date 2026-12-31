//! Every sheep does what the ground, its flock and the dragons make it do.

use bevy_ecs::prelude::*;
use dragon_core::glam::Vec3Swizzles;
use flight::anatomy::SCALE;
use protocol::sheep::Doing;

use crate::body::Body;
use crate::burn::Fire;
use crate::components::Clock;
use crate::sheep::{Flocks, LOOKS, Mate, Sheep, Threat, burning};
use crate::{Id, Land};

pub(crate) fn run(
    land: Res<Land>,
    flocks: Res<Flocks>,
    clock: Res<Clock>,
    fire: Res<Fire>,
    dragons: Query<&Body>,
    mut all: Query<(&Id, &mut Sheep), Without<Body>>,
) {
    // Everyone sees the others as they were before this tick. In a fixed order, sums come out the same after a save.
    let mut mates: Vec<Mate> = (all.iter())
        .filter(|(_, sheep)| sheep.loose.is_none())
        .map(|(id, sheep)| Mate {
            id: id.0,
            kind: sheep.kind,
            flock: sheep.flock,
            at: sheep.position.xz(),
            yaw: sheep.yaw,
            danger: (sheep.saw && sheep.doing == Doing::Flee).then_some(sheep.danger),
        })
        .collect();
    mates.sort_by_key(|mate| mate.id);
    for (id, mut sheep) in all.iter_mut().filter(|(_, sheep)| sheep.loose.is_none()) {
        let threat = |body: &Body| {
            let to = (sheep.position - body.dragon.position).as_vec3();
            let far = to.length();
            let toward = body.dragon.velocity.dot(to / far.max(1.0)).max(0.0);
            let large = 0.5 + 0.5 * body.anatomy.size / SCALE;
            Threat { at: body.dragon.position, near: (far - toward * flocks.ahead) / large }
        };
        let threat = dragons.iter().map(threat).min_by(|a, b| a.near.total_cmp(&b.near));
        let looks = (clock.tick + id.0.0).is_multiple_of(LOOKS);
        // Nothing is worse than burning grass.
        let threat = if looks { burning(&fire, &sheep, clock.tick) } else { None }.or(threat);
        let near = || mates.iter().filter(|mate| mate.flock == sheep.flock && mate.id != id.0);
        let mates: Vec<&Mate> = near().collect();
        sheep.live(id.0, &land, &flocks, &mates, threat.as_ref(), looks);
    }
}
