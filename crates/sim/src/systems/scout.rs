//! Lets the land ahead of dragons load, and lets go of what nobody needs any more. What happens doesn't depend on it.

use bevy_ecs::prelude::*;

use crate::Land;
use crate::body::Body;
use crate::components::Clock;

pub(crate) fn run(land: Res<Land>, clock: Res<Clock>, all: Query<&Body>) {
    if !clock.tick.is_multiple_of(15) {
        return;
    }
    for body in &all {
        let ahead = body.dragon.position + body.dragon.velocity.as_dvec3() * 2.0;
        // fixed: metres, so that it is there before anyone gets to it
        land.island.tiles.expect(ahead.x, ahead.z, 220.0);
    }
    land.island.tiles.rest();
}
