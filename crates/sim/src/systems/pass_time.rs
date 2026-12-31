//! A tick passes, and the day goes on.

use bevy_ecs::prelude::*;
use defs::Weather;
use dragon_core::TICK;

use crate::components::Clock;

pub(crate) fn run(mut clock: ResMut<Clock>, weather: Res<Weather>) {
    clock.tick += 1;
    // fixed: seconds in a minute and hours in a day
    clock.hour = (clock.hour + 24.0 * TICK / (f64::from(weather.day_minutes) * 60.0)).rem_euclid(24.0);
}
