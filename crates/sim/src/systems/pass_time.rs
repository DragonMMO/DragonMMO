//! A tick passes, and the day goes on.

use bevy_ecs::prelude::*;
use dragon_core::TICK;

use crate::{Clock, Sky};

pub(crate) fn run(mut clock: ResMut<Clock>, sky: Res<Sky>) {
    clock.tick += 1;
    let day = f64::from(sky.0.day_minutes.max(0.1)) * 60.0;
    clock.hour = (clock.hour + 24.0 * TICK / day).rem_euclid(24.0);
}
