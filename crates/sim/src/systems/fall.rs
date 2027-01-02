//! Animals that nobody holds any more fall, slide and lie there. Those that lived through it get up and run, and the dead rot.

use bevy_ecs::prelude::*;
use defs::{Carcass, Creature, Every};

use crate::births::Remover;
use crate::body::Body;
use crate::carcass::fall;
use crate::components::{AnimalEntity, Breed, Handling, Mood, Route, Stand};
use crate::{Id, Land};

pub(crate) fn run(
    (rules, creatures, land): (Res<Carcass>, Res<Every<Creature>>, Res<Land>),
    mut gone: Remover<AnimalEntity>,
    dragons: Query<&Id, With<Body>>,
    mut animals: Query<(Entity, &Breed, &mut Stand, &mut Mood, &mut Route, &mut Handling)>,
) {
    for (entity, is, mut stand, mut mood, mut route, mut handling) in &mut animals {
        let Some(loose) = &handling.loose else { continue };
        let velocity = loose.velocity;
        if let Some((by, _)) = loose.held {
            // Its dragon has left.
            if !dragons.iter().any(|id| id.0 == by)
                && let Some(loose) = &mut handling.loose
            {
                loose.let_go(velocity);
            }
            continue;
        }
        if loose.lies > rules.rot_seconds {
            gone.remove(entity);
            continue;
        }
        fall((&land, &rules), is.body(&creatures), &mut stand, &mut mood, &mut route, &mut handling);
    }
}
