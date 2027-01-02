//! What dragons do that others want to know of. The form of it is [`deeds::Deed`].
//!
//! Nearly all of it shows from outside. So the systems that do it need not know that anybody is interested: the first system
//! after the orders, `notice`, remembers how everybody is, and the last one, `tell`, sees what has become of that. Only what nobody can
//! see afterwards is written down by the system that knows it: who has lit some land, and what was swallowed.

use ::deeds::Deed;
use defs::{CrashHarm, DeedName, Tag};
use dragon_core::EntityId;
use dragon_core::glam::{DVec3, Vec3Swizzles};
use flight::Mode;
use protocol::animal::Doing;
use serde::{Deserialize, Serialize};

use crate::Simulation;
use crate::body::Body;
use crate::combat::crashes;
use crate::components::{Breed, Deeds, Effects, Fighter, Fireballs, Handling, Mood, Stand, Thirst, Toasted};
use crate::grapple::Grip;

/// Everybody, sorted by their ids.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Before {
    dragons: Vec<(EntityId, WasDragon)>,
    animals: Vec<(EntityId, WasAnimal)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct WasDragon {
    mode: Mode,
    beaten: bool,
    burns: bool,
    drinks: bool,
    calls: u32,
    blows: u32,
    grabs: Option<EntityId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct WasAnimal {
    held: Option<EntityId>,
    done: bool,
    flees: bool,
}

impl WasDragon {
    pub fn new(body: &Body, fighter: &Fighter, effects: &Effects, thirst: &Thirst, grip: &Grip) -> Self {
        Self {
            mode: body.dragon.mode,
            beaten: fighter.beaten,
            burns: effects.is(Tag::Burning),
            drinks: thirst.drinks,
            calls: fighter.calls,
            blows: fighter.blow.map_or(0, |blow| blow.count),
            grabs: grip.hold.as_ref().map(|hold| hold.whom),
        }
    }
}

impl WasAnimal {
    pub fn new(mood: &Mood, handling: &Handling, toasted: &Toasted) -> Self {
        let flees = mood.doing == Doing::Flee && handling.loose.is_none();
        Self { held: handling.held().map(|(by, _)| by), done: toasted.toasted >= 1.0, flees }
    }
}

impl Before {
    pub fn new(dragons: impl Iterator<Item = (EntityId, WasDragon)>, animals: impl Iterator<Item = (EntityId, WasAnimal)>) -> Self {
        let (mut dragons, mut animals): (Vec<_>, Vec<_>) = (dragons.collect(), animals.collect());
        dragons.sort_unstable_by_key(|(id, _)| *id);
        animals.sort_unstable_by_key(|(id, _)| *id);
        Self { dragons, animals }
    }

    /// What a dragon has done since then, and what was done to it. Nothing, if it wasn't there yet.
    pub fn dragon(
        &self,
        id: EntityId,
        (body, fighter, effects, thirst, grip): (&Body, &Fighter, &Effects, &Thirst, &Grip),
        (crash, balls): (&CrashHarm, &Fireballs),
    ) -> Vec<Deed> {
        let Ok(place) = self.dragons.binary_search_by_key(&id, |(id, _)| *id) else { return Vec::new() };
        let (was, now) = (self.dragons[place].1, WasDragon::new(body, fighter, effects, thirst, grip));
        let (dragon, at) = (&body.dragon, body.dragon.position);
        let own = |deed: DeedName| Deed::new(deed, id, at);
        let mut deeds: Vec<Deed> = Vec::new();
        deeds.extend(match (was.mode, now.mode) {
            (Mode::Air, Mode::Ground) => Some(own(DeedName::Lands)),
            (Mode::Ground | Mode::Water, Mode::Air) => Some(own(DeedName::TakesOff)),
            (Mode::Ground | Mode::Air, Mode::Water) => Some(own(DeedName::Splashes)),
            _ => None,
        });
        if crashes(crash, dragon.crash.blow, dragon.mode == Mode::Water) > 0.0 {
            deeds.push(Deed { much: dragon.hit, ..own(DeedName::Crashes) });
        }
        deeds.extend((now.calls > was.calls).then(|| own(DeedName::Roars)));
        deeds.extend((now.drinks && !was.drinks).then(|| own(DeedName::Drinks)));
        if let Some(whom) = now.grabs.filter(|_| now.grabs != was.grabs) {
            deeds.push(Deed { to: Some(whom), ..own(DeedName::Grabs) });
        }
        // What others did to it.
        let suffers = |deed: DeedName, who: Option<EntityId>, much: f32| Deed { who, to: Some(id), much, ..own(deed) };
        if let Some(blow) = fighter.blow.filter(|_| now.blows > was.blows) {
            // If two hit it in the same tick, only the last one is known.
            let deed = match blow.scratch {
                Some(_) => DeedName::Claws,
                None if balls.blasts.iter().any(|blast| blast.by == blow.by) => DeedName::Blasts,
                None => DeedName::Bites,
            };
            deeds.push(suffers(deed, Some(blow.by), blow.harm));
        }
        deeds.extend((now.burns && !was.burns).then(|| suffers(DeedName::Kindles, fighter.harmed_by, 0.0)));
        deeds.extend((now.beaten && !was.beaten).then(|| suffers(DeedName::Beats, fighter.harmed_by, 0.0)));
        deeds
    }

    /// What was done to an animal since then. `near` says which dragon is where it runs from.
    pub fn animal(
        &self,
        id: EntityId,
        (is, stand, mood, handling, toasted): (&Breed, &Stand, &Mood, &Handling, &Toasted),
        near: impl Fn(DVec3) -> Option<EntityId>,
    ) -> Vec<Deed> {
        let Ok(place) = self.animals.binary_search_by_key(&id, |(id, _)| *id) else { return Vec::new() };
        let (was, now) = (self.animals[place].1, WasAnimal::new(mood, handling, toasted));
        if was == now {
            return Vec::new();
        }
        let done = |deed: DeedName, who: EntityId| Deed {
            to: Some(id),
            creature: Some((is.creature, is.form)),
            toasted: toasted.toasted,
            ..Deed::new(deed, who, stand.position)
        };
        let mut deeds = Vec::new();
        if was.held != now.held {
            deeds.extend(was.held.map(|by| done(DeedName::LetsGo, by)));
            deeds.extend(now.held.map(|by| done(DeedName::Catches, by)));
        }
        deeds.extend(toasted.by.filter(|_| now.done && !was.done).map(|by| done(DeedName::Toasts, by)));
        let sees = now.flees && !was.flees && mood.saw;
        let danger = DVec3::new(mood.danger.x, stand.position.y, mood.danger.y);
        deeds.extend(sees.then(|| near(danger)).flatten().map(|by| done(DeedName::Scares, by)));
        deeds
    }
}

/// The dragon that is at a place on the map. An animal runs from where it saw one in this tick, so it is nobody if that is
/// burning grass.
pub(crate) fn at<'a>(dragons: impl Iterator<Item = (EntityId, &'a Body)>, place: DVec3) -> Option<EntityId> {
    const SAME: f64 = 0.5; // fixed: metres, only for what moved it since then
    let far = |body: &Body| body.dragon.position.xz().distance(place.xz());
    dragons.filter(|(_, body)| far(body) < SAME).map(|(id, _)| id).min()
}

impl Deeds {
    /// Adds what a dragon burned. One that does it with its breath and with a ball in the same tick has done it once.
    pub fn burned(&mut self, who: EntityId, at: DVec3, metres: f32) {
        if metres <= 0.0 {
            return;
        }
        match self.now.iter_mut().find(|deed| deed.deed == DeedName::Burns && deed.who == Some(who)) {
            Some(deed) => (deed.at, deed.much) = (at, deed.much + metres),
            None => self.now.push(Deed { much: metres, ..Deed::new(DeedName::Burns, who, at) }),
        }
    }
}

impl Simulation {
    /// What dragons did in the last tick. For whoever wants to know it from outside, such as tests and tools.
    pub fn deeds(&self) -> &[Deed] {
        &self.world.resource::<Deeds>().now
    }
}
