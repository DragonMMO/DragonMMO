//! Fire toasts what it touches, and nobody survives much of it. Burning grass does it more slowly.

use bevy_ecs::prelude::*;
use defs::FireBreath;
use dragon_core::{TICK, smoothstep};
use flight::Limb;

use crate::body::Body;
use crate::breath::Jet;
use crate::components::{BreathReserve, Burning, Clock};
use crate::hunt::{GLOWS, Hunting, Loose};
use crate::sheep::Sheep;
use crate::{Id, Land};

pub(crate) fn run(
    (hunting, fire, clock, land, ground): (Res<Hunting>, Res<FireBreath>, Res<Clock>, Res<Land>, Res<Burning>),
    dragons: Query<(&Id, &Body, &BreathReserve, &Jet)>,
    mut sheep: Query<&mut Sheep, Without<Body>>,
) {
    let mut fires: Vec<_> = dragons.iter().filter(|(.., jet)| !jet.drops.is_empty()).collect();
    fires.sort_by_key(|(id, ..)| id.0);
    sheep.par_iter_mut().for_each(|mut sheep| {
        let middle = sheep.middle();
        let mut heat = 0.0;
        for (id, body, breath, jet) in &fires {
            let reach = f64::from(0.45 * sheep.size() + 0.75 * body.anatomy.growth);
            if middle.distance(body.dragon.position) > 160.0 {
                continue;
            }
            if sheep.held() == Some((id.0, Limb::Jaws)) {
                // Between its own teeth, behind where the jet begins.
                heat += 0.9 * smoothstep(fire.opens_at, 1.0, breath.flame.length());
                continue;
            }
            let near = jet.drops.iter().filter(|drop| drop.at.distance_squared(middle) < reach * reach);
            heat += near.map(|drop| 1.0 - drop.age).sum::<f32>();
        }
        let above = (middle.y - f64::from(land.island.height(middle.x, middle.z))) as f32;
        // That alone doesn't burn a meal.
        if sheep.toasted < 1.0
            && (-0.5..1.5 * sheep.size()).contains(&above)
            && ground.burns.burning(middle, 0.8 * sheep.size(), clock.tick)
        {
            heat += GLOWS;
        }
        if heat <= 0.0 {
            return;
        }
        let hot = 1.0 - (-heat / 1.5).exp();
        sheep.toasted = (sheep.toasted + hot * TICK as f32 / hunting.roasts).min(2.0);
        if sheep.toasted > 0.3 {
            let new = Loose::new(&sheep);
            sheep.loose.get_or_insert(new).alive = false;
        }
    });
}
