//! Every now and then another sheep joins a flock that lost some, while no dragon is there to see it.

use bevy_ecs::prelude::*;
use defs::{Every, Flock, SheepLife};
use dragon_core::TICK;
use dragon_core::glam::{DVec2, Vec3Swizzles};
use protocol::sheep::Kind;

use crate::births::Spawner;
use crate::body::Body;
use crate::components::{Clock, Handling, NextId, SheepEntity, SheepIs, Stand};
use crate::sheep::{appear, pasture};
use crate::{Id, Land};

pub(crate) fn run(
    (land, life, flocks, clock): (Res<Land>, Res<SheepLife>, Res<Every<Flock>>, Res<Clock>),
    mut next: ResMut<NextId>,
    mut born: Spawner<SheepEntity>,
    dragons: Query<&Body>,
    all: Query<(&Id, &SheepIs, &Stand, &Handling)>,
) {
    let every = (f64::from(life.return_seconds) / TICK) as u64;
    for (number, flock) in (0..).zip(&flocks.0) {
        // Not all flocks in the same tick.
        if !(clock.tick + u64::from(number) * 97).is_multiple_of(every) {
            continue;
        }
        let at = pasture(flock);
        let sees = f64::from(life.notice_metres) + flock.roam_metres;
        if dragons.iter().any(|body| body.dragon.position.xz().distance(at) < sees) {
            continue;
        }
        let own = || all.iter().filter(|(_, is, _, handling)| is.flock == number && handling.loose.is_none());
        let has = |kind: Kind| own().filter(|(_, is, ..)| is.kind == kind).count() as u32;
        let missing = [(Kind::Ewe, flock.ewes), (Kind::Lamb, flock.lambs), (Kind::Ram, flock.rams), (Kind::Deer, flock.deer)];
        let Some((kind, _)) = missing.into_iter().find(|&(kind, count)| has(kind) < count) else { continue };
        let taken: Vec<DVec2> = own().map(|(_, _, stand, _)| stand.position.xz()).collect();
        if let Some(sheep) = appear(&land, &life, (flock, number), kind, flock.roam_metres, &taken, clock.tick as i32) {
            born.spawn((Id(next.take()), sheep));
        }
    }
}
