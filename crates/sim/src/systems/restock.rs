//! Every now and then another animal joins a herd that lost some, while no dragon is there to see it.

use bevy_ecs::prelude::*;
use defs::{Every, FormName, Herd, SheepLife};
use dragon_core::TICK;
use dragon_core::glam::{DVec2, Vec3Swizzles};

use crate::births::Spawner;
use crate::body::Body;
use crate::components::{AnimalEntity, Breed, Clock, Handling, NextId, Stand};
use crate::herd::{appear, pasture};
use crate::{Id, Land};

pub(crate) fn run(
    (land, life, herds, clock): (Res<Land>, Res<SheepLife>, Res<Every<Herd>>, Res<Clock>),
    mut next: ResMut<NextId>,
    mut born: Spawner<AnimalEntity>,
    dragons: Query<&Body>,
    all: Query<(&Id, &Breed, &Stand, &Handling)>,
) {
    let every = (f64::from(life.return_seconds) / TICK) as u64;
    for (number, herd) in (0..).zip(&herds.0) {
        // Not all herds in the same tick.
        if !(clock.tick + u64::from(number) * 97).is_multiple_of(every) {
            continue;
        }
        let at = pasture(herd);
        let sees = f64::from(life.notice_metres) + herd.roam_metres;
        if dragons.iter().any(|body| body.dragon.position.xz().distance(at) < sees) {
            continue;
        }
        let own = || all.iter().filter(|(_, is, _, handling)| is.herd == number && handling.loose.is_none());
        let has = |form: FormName| own().filter(|(_, is, ..)| is.form == form).count() as u32;
        let missing = [(FormName::Female, herd.females), (FormName::Young, herd.young), (FormName::Male, herd.males)];
        let Some((form, _)) = missing.into_iter().find(|&(form, count)| has(form) < count) else { continue };
        let taken: Vec<DVec2> = own().map(|(_, _, stand, _)| stand.position.xz()).collect();
        if let Some(animal) = appear(&land, &life, (herd, number), form, herd.roam_metres, &taken, clock.tick as i32) {
            born.spawn((Id(next.take()), animal));
        }
    }
}
