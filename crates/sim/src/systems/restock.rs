//! Every now and then another animal joins a herd that lost some, while no dragon is there to see it. A herd that is all
//! gone begins again somewhere else in its region.

use bevy_ecs::prelude::*;
use defs::{Creature, Every, FormName, Habitat, Region, Temperament, Wildlife};
use dragon_core::TICK;
use dragon_core::glam::{DVec2, Vec3Swizzles};

use crate::births::Spawner;
use crate::body::Body;
use crate::components::{AnimalEntity, Breed, Clock, Handling, NextId, Pastures, Stand, WorldSeed};
use crate::herd::{appear, life};
use crate::pasture::Ground;
use crate::{Id, Land};

pub(crate) fn run(
    (land, clock, seed): (Res<Land>, Res<Clock>, Res<WorldSeed>),
    (wild, lives): (Res<Wildlife>, Res<Every<Temperament>>),
    (creatures, regions, habitats): (Res<Every<Creature>>, Res<Every<Region>>, Res<Every<Habitat>>),
    (mut next, mut pastures): (ResMut<NextId>, ResMut<Pastures>),
    mut born: Spawner<AnimalEntity>,
    dragons: Query<&Body>,
    all: Query<(&Id, &Breed, &Stand, &Handling)>,
) {
    let every = (f64::from(wild.return_seconds) / TICK) as u64;
    for number in 0..pastures.grazed.len() as u32 {
        // Not all herds in the same tick.
        if !(clock.tick + u64::from(number) * 97).is_multiple_of(every) {
            continue;
        }
        let Some(herd) = pastures.grazed[number as usize].resident(&regions.0) else { continue };
        let likes = (life(herd.creature, &creatures, &lives), &habitats.0[creatures.0[herd.creature as usize].habitat as usize]);
        let sees = f64::from(likes.0.fears.notice_metres) + herd.roam_metres;
        let dragons = || dragons.iter().map(|body| body.dragon.position.xz());
        if !all.iter().any(|(_, is, ..)| is.herd == number) {
            let ground = Ground {
                land: &land,
                wild: &wild,
                creatures: &creatures.0,
                habitats: &habitats.0,
                fish: &[],
                waters: &[],
                regions: &regions.0,
                seed: seed.begins_with,
            };
            let taken: Vec<(DVec2, f64)> = dragons().map(|at| (at, sees)).collect();
            // Only a few places each time, because a tick may have to wait for the land there.
            let tries = (wild.return_tries, clock.tick);
            let found = ground.find(&pastures.grazed[number as usize], &pastures.grazed, &taken, tries);
            let Some((_, at)) = found.filter(|(good, _)| *good >= wild.good_ground) else { continue };
            pastures.grazed[number as usize].at = at;
        }
        let at = pastures.grazed[number as usize].at;
        if dragons().any(|dragon| dragon.distance(at) < sees) {
            continue;
        }
        let own = || all.iter().filter(|(_, is, _, handling)| is.herd == number && handling.loose.is_none());
        let has = |form: FormName| own().filter(|(_, is, ..)| is.form == form).count() as u32;
        let missing = [(FormName::Female, herd.females), (FormName::Young, herd.young), (FormName::Male, herd.males)];
        let Some((form, _)) = missing.into_iter().find(|&(form, count)| has(form) < count) else { continue };
        let taken: Vec<DVec2> = own().map(|(_, _, stand, _)| stand.position.xz()).collect();
        let luck = clock.tick as i32 ^ seed.begins_with as i32;
        if let Some(animal) = appear(&land, likes, (at, number, herd.creature), form, herd.roam_metres, &taken, luck) {
            born.spawn((Id(next.take()), animal));
        }
    }
}
