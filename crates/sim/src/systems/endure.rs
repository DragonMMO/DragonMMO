//! What is on a dragon begins, goes on and ends, and whoever is hurt gets better.

use bevy_ecs::prelude::*;
use defs::{ChangeLimit, Changeable, Effect, Every, Healing, Pool};

use crate::Land;
use crate::body::Body;
use crate::components::{BreathReserve, Clock, Effects, Fighter, Needs};
use crate::effects::look;

pub(crate) fn run(
    (all, limits, healing): (Res<Every<Effect>>, Res<Every<ChangeLimit>>, Res<Healing>),
    (clock, land): (Res<Clock>, Res<Land>),
    mut dragons: Query<(&mut Body, &mut Effects, &mut Fighter, &mut Needs, &mut BreathReserve)>,
) {
    for (mut body, mut effects, mut fighter, mut needs, mut breath) in &mut dragons {
        let at = body.dragon.position;
        let height = (at.y - f64::from(land.island.height(at.x, at.z))) as f32;
        let flows = effects.go_on(&all.0, &limits.0, look(&body, &fighter, &needs, &breath, height, clock.hour));
        let mut harm = 0.0;
        let pour = |into: &mut f32, much: f32| *into = (*into + much).clamp(0.0, 1.0);
        for (pool, much) in Pool::ALL.into_iter().zip(flows) {
            match pool {
                Pool::Health => harm = -much,
                Pool::Strength => pour(&mut body.dragon.reserve, much),
                Pool::Food => pour(&mut needs.fed, much),
                Pool::Water => pour(&mut needs.water, much),
                Pool::Fire => pour(&mut breath.fuel, much),
            }
        }
        fighter.goes_on(&healing, harm, effects.times(Changeable::Healing));
    }
}
