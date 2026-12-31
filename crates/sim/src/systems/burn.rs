//! Fire creeps on, and drops light what they touch.

use bevy_ecs::prelude::*;
use dragon_core::EntityId;
use rayon::prelude::*;
use world::burns::Lit;
use world::trunks::Crown;

use crate::body::Body;
use crate::breath::{Breath, Drop, Spray};
use crate::burn::{Fire, TURNS, crowns};
use crate::components::Clock;
use crate::{Id, Land};

pub(crate) fn run(land: Res<Land>, spray: Res<Spray>, clock: Res<Clock>, mut fire: ResMut<Fire>, all: Query<(&Id, &Body, &Breath)>) {
    let tick = clock.tick;
    let fire = &mut *fire;
    fire.lit = Lit::default();
    for (square, heat) in fire.later.remove(&tick).unwrap_or_default() {
        fire.light(&land, &spray, square, heat, true, tick);
    }
    fire.warm.retain(|_, warm| {
        *warm -= 0.01;
        *warm > 0.0
    });
    // Always in the same order, also after a save was read.
    let mut dragons: Vec<(EntityId, f32, &[Drop])> = all
        .iter()
        .map(|(id, body, breath)| (id.0, body.anatomy.growth, &breath.jet.drops[..]))
        .filter(|dragon| !dragon.2.is_empty())
        .collect();
    dragons.sort_by_key(|dragon| dragon.0);
    // Where trees are never changes, so all dragons can look at once.
    let look = |(i, drop): (usize, &Drop)| {
        // Most of a jet on a meadow has no tree around it.
        let around = (drop.age > 0.05).then(|| crowns(&land, drop.at)).into_iter().flatten().collect();
        (i, *drop, around)
    };
    let touches = |drops: &[Drop]| -> Vec<(usize, Drop, Vec<&Crown>)> {
        let turn = drops.iter().enumerate().filter(|(i, _)| (*i as u64 + tick).is_multiple_of(TURNS));
        turn.filter(|(_, drop)| !land.island.in_cave(drop.at)).map(look).collect()
    };
    let touches: Vec<_> = dragons.par_iter().with_min_len(4).map(|(.., drops)| touches(drops)).collect();
    for ((id, size, _), touches) in dragons.into_iter().zip(touches) {
        for (i, drop, around) in touches {
            fire.touch(&land, &spray, &drop, size, (id.0 as i32) << 12 | i as i32, tick);
            fire.warm(&land, &spray, around.into_iter(), drop.at, TURNS as f32 / 60.0, tick);
        }
    }
    fire.burns.cool(tick);
}
