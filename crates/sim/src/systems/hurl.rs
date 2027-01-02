//! Balls of fire leave the jaws, fly in an arc, and burst on the first thing in their way.

use bevy_ecs::prelude::*;
use defs::{Changeable, Creature, Dodging, Every, FireHarm, Fireball, Healing};

use crate::body::Body;
use crate::breath::Mouth;
use crate::combat::Shape;
use crate::components::{Breed, Effects, Fighter, Fireballs, Handling, NextId, Stand};
use crate::fireball::{Ball, Blast, strikes, throws};
use crate::{Id, Land};

pub(crate) fn run(
    (rules, dodging, fire, healing): (Res<Fireball>, Res<Dodging>, Res<FireHarm>, Res<Healing>),
    (land, creatures): (Res<Land>, Res<Every<Creature>>),
    (mut next, mut fireballs): (ResMut<NextId>, ResMut<Fireballs>),
    mut all: Query<(Entity, &Id, &mut Body, &mut Fighter, &mut Effects)>,
    animals: Query<(&Id, &Breed, &Stand, &Handling)>,
) {
    let Fireballs { balls, blasts } = &mut *fireballs;
    blasts.clear();
    if !balls.is_empty() {
        let mut shapes: Vec<_> =
            all.iter().map(|(entity, id, body, fighter, _)| Shape::new(&dodging, entity, id.0, body, fighter.beaten)).collect();
        // In a fixed order, or a save would decide who is hit first.
        shapes.sort_by_key(|shape| shape.id);
        let mut herd: Vec<_> = animals
            .iter()
            .map(|(id, is, stand, handling)| (id.0, stand.middle(is.body(&creatures), handling), is.body(&creatures).size))
            .collect();
        herd.sort_by_key(|animal| animal.0);
        balls.retain_mut(|ball| {
            let Some((on, at, out, part)) = ball.fly(&rules, &land, &shapes, &herd) else { return true };
            let Ball { id, by, mass, oil, charge, velocity, .. } = *ball;
            blasts.push(Blast { ball: id, by, mass, oil, charge, at, out, velocity, on, part });
            false
        });
    }
    if !blasts.is_empty() {
        let dealt = |who| all.iter().find(|(_, id, ..)| id.0 == who).map_or(1.0, |(.., on)| on.times(Changeable::HarmDealt));
        let blasts: Vec<_> = blasts.iter().map(|blast| (blast, dealt(blast.by))).collect();
        for (_, id, mut body, mut fighter, mut on) in &mut all {
            for &blast in blasts.iter().filter(|(blast, _)| blast.by != id.0) {
                strikes((&rules, &fire, &healing), blast, id.0, &mut body, (&mut fighter, &mut on));
            }
        }
    }

    let mut new: Vec<_> = all.iter().filter(|(_, _, body, ..)| body.dragon.fight.hurl.looses().is_some()).collect();
    new.sort_by_key(|(_, id, ..)| id.0);
    for (_, id, body, fighter, _) in new {
        let Body { anatomy, dragon, .. } = body;
        let charge = dragon.fight.hurl.looses().unwrap_or(0.0);
        let oil = rules.ball_oil * charge * anatomy.growth.powi(3);
        let mouth = Mouth::new(&dragon.pose(), anatomy, dragon.velocity);
        let far = dragon.position + (dragon.fight.hurl.way() * 400.0).as_dvec3(); // fixed: metres, farther than any ball flies
        let velocity = throws(&rules, oil, &mouth, dragon.ahead(), fighter.throws_at.unwrap_or(far));
        let (id, by, mass, at) = (next.take(), id.0, anatomy.mass, mouth.at);
        balls.push(Ball { id, by, mass, oil, charge, at, velocity, age: 0.0, leaves: 0.0 });
    }
}
