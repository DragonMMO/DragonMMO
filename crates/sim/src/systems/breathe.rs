//! Dragons breathe fire or charge a ball of it, or get their reserve back.

use bevy_ecs::prelude::*;
use defs::{Act, Aiming, Changeable, FireBreath, Fireball};
use dragon_core::glam::Vec3;
use dragon_core::{TICK, smoothstep};

use crate::Land;
use crate::body::Body;
use crate::breath::{Mouth, meets, within};
use crate::components::{BreathReserve, Effects, Hunt, Intent};

pub(crate) fn run(
    (land, fire, ball, aiming): (Res<Land>, Res<FireBreath>, Res<Fireball>, Res<Aiming>),
    mut all: Query<(&Intent, &Body, &Hunt, &Effects, &mut BreathReserve)>,
) {
    all.par_iter_mut().for_each(|(intent, body, hunt, effects, mut breath)| {
        let dt = TICK as f32;
        let mouth = Mouth::new(&body.dragon.pose(), &body.anatomy, body.dragon.velocity);
        // Nobody spits fire under water.
        let island = &land.island;
        let dry = island.in_cave(mouth.at) || island.water(mouth.at.x, mouth.at.z).is_none_or(|level| mouth.at.y > f64::from(level));
        breath.ran_dry = breath.recharging(&fire);
        // A ball of fire grows between its jaws.
        let hurl = &body.dragon.fight.hurl;
        let wants = intent.breathes && dry && !breath.ran_dry && !hurl.holds() && !effects.stops(Act::Fire);

        let pace = body.anatomy.growth.sqrt();
        let step = dt / (fire.begins_seconds * pace);
        let strength = (breath.flame.length() + if wants { step } else { -step }).clamp(0.0, 1.0);
        let change = match hurl.holds() {
            // It flows into that, and a full one burns some of it all the time.
            true if hurl.fills() => -ball.ball_costs / ball.ball_fills_seconds,
            true => -ball.ball_feeds,
            false if wants => -strength / fire.fuel_seconds,
            false => effects.times(Changeable::FireReturns) / fire.refill_seconds,
        };
        breath.fuel = (breath.fuel + change * dt / pace).clamp(0.0, 1.0);
        let aim = if intent.steer.aim.is_finite() { intent.steer.aim.normalize_or(mouth.ahead) } else { mouth.ahead };
        // It bends towards the animal that the player looks at.
        let bends = hunt.sees.map_or(Vec3::ZERO, |(at, velocity)| {
            let (way, left) = meets(&fire, &body.anatomy, &mouth, at, velocity);
            // The middle of the picture is a little lower than the way the dragon goes.
            let off = way.angle_between((aim - aiming.looks_below_flight * Vec3::Y).normalize_or(aim));
            (way - aim) * smoothstep(fire.helps_within, fire.helps_fully_within, off) * smoothstep(1.0, fire.helps_until, left)
        });
        let bent = breath.bends;
        breath.bends += (bends - bent) * (1.0 - (-fire.bends_quickly / pace * dt).exp());
        let aim = (aim + breath.bends).normalize_or(aim);
        breath.flame = within(aim, mouth.ahead, fire.jet_cone) * strength;
    });
}
