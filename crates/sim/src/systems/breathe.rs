//! Dragons breathe, and their drops fly on.

use bevy_ecs::prelude::*;
use dragon_core::glam::Vec3;
use dragon_core::{TICK, smoothstep};

use crate::Land;
use crate::body::Body;
use crate::breath::{Breath, EASE, Mouth, Spray, within};
use crate::components::Intent;
use crate::hunt::Hunt;

pub(crate) fn run(land: Res<Land>, spray: Res<Spray>, mut all: Query<(&Intent, &Body, &Hunt, &mut Breath)>) {
    all.par_iter_mut().for_each(|(intent, body, hunt, mut breath)| {
        let breath = &mut *breath;
        let dt = TICK as f32;
        let mouth = Mouth::new(&body.dragon.pose(), &body.anatomy, body.dragon.velocity);
        // Nobody spits fire under water.
        let island = &land.island;
        let dry = island.in_cave(mouth.at) || island.water(mouth.at.x, mouth.at.z).is_none_or(|level| mouth.at.y > f64::from(level));
        breath.empty = breath.recharging(spray.least);
        let wants = intent.breathes && dry && !breath.empty;

        let pace = body.anatomy.growth.sqrt();
        let step = dt / (EASE * pace);
        let strength = (breath.now.length() + if wants { step } else { -step }).clamp(0.0, 1.0);
        let change = if wants { -strength / spray.lasts } else { 1.0 / spray.refills };
        breath.reserve = (breath.reserve + change * dt / pace).clamp(0.0, 1.0);
        let aim = if intent.steer.aim.is_finite() { intent.steer.aim.normalize_or(mouth.ahead) } else { mouth.ahead };
        // It bends towards the sheep that the player looks at.
        let bends = hunt.sees.map_or(Vec3::ZERO, |(at, velocity)| {
            let (way, left) = spray.meets(&body.anatomy, &mouth, at, velocity);
            // The middle of the picture is a little lower than the way the dragon goes.
            let off = way.angle_between((aim - 0.1 * Vec3::Y).normalize_or(aim));
            (way - aim) * smoothstep(0.42, 0.24, off) * smoothstep(1.0, 0.8, left)
        });
        breath.bends += (bends - breath.bends) * (1.0 - (-7.0 / pace * dt).exp());
        let aim = (aim + breath.bends).normalize_or(aim);
        breath.now = within(aim, mouth.ahead, spray.cone) * strength;
        breath.jet.step(&spray, &land, &body.anatomy, &mouth, breath.now);
    });
}
