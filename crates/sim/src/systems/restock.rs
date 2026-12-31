//! Every now and then another one joins a flock that lost some, while no dragon is there to see it.

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec2, Vec3Swizzles};
use dragon_core::{EntityId, TICK};
use protocol::sheep::Kind;

use crate::births::Spawner;
use crate::components::SheepEntity;
use crate::hunt::Hunting;
use crate::sheep::{Flocks, Sheep, appear};
use crate::{Body, Clock, Id, Land, NextId};

pub(crate) fn run(
    (land, flocks, hunting, clock): (Res<Land>, Res<Flocks>, Res<Hunting>, Res<Clock>),
    mut next: ResMut<NextId>,
    mut born: Spawner<SheepEntity>,
    dragons: Query<&Body>,
    all: Query<&Sheep>,
) {
    let every = (f64::from(hunting.returns.max(1.0)) / TICK) as u64;
    for (number, flock) in (0..).zip(&flocks.flocks) {
        if !(clock.tick + u64::from(number) * 97).is_multiple_of(every) {
            continue;
        }
        let at = DVec2::from(flock.at);
        if dragons.iter().any(|body| body.dragon.position.xz().distance(at) < f64::from(flocks.notice) + flock.roam) {
            continue;
        }
        let own = || all.iter().filter(|sheep| sheep.flock == number && sheep.loose.is_none());
        let has = |kind: Kind| own().filter(|sheep| sheep.kind == kind).count() as u32;
        let missing = [(Kind::Ewe, flock.ewes), (Kind::Lamb, flock.lambs), (Kind::Ram, flock.rams)];
        let Some((kind, _)) = missing.into_iter().find(|&(kind, count)| has(kind) < count) else { continue };
        let taken: Vec<DVec2> = own().map(|sheep| sheep.position.xz()).collect();
        if let Some(sheep) = appear(&land, &flocks, number, kind, flock.roam, &taken, clock.tick as i32) {
            born.spawn((Id(EntityId(next.0)), sheep));
            next.0 += 1;
        }
    }
}
