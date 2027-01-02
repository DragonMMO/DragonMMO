//! Every animal decides what to do: graze, walk, watch a dragon, or run from it with the others.

use std::f32::consts::TAU;

use bevy_ecs::prelude::*;
use defs::{Creature, Every, FormName, Region, Temperament, Wildlife};
use dragon_core::glam::{DVec2, DVec3, Vec3, Vec3Swizzles};
use dragon_core::{TICK, lerp};
use flight::anatomy::SCALE;
use protocol::animal::Doing;

use crate::body::Body;
use crate::components::{Breed, Burning, Clock, Handling, Luck, Mood, Pastures, Route, Stand};
use crate::herd::{Mate, ahead, burning, home, random, step};
use crate::{Id, Land};

/// The nearest dragon.
struct Threat {
    at: DVec3,
    /// Metres that an adult would be away that is as frightening.
    near: f32,
}

pub(crate) fn run(
    (land, clock, fire): (Res<Land>, Res<Clock>, Res<Burning>),
    (wild, lives): (Res<Wildlife>, Res<Every<Temperament>>),
    (creatures, regions, pastures): (Res<Every<Creature>>, Res<Every<Region>>, Res<Pastures>),
    dragons: Query<(&Id, &Body)>,
    mut all: Query<(&Id, &Breed, &Stand, &mut Mood, &mut Route, &mut Luck, &Handling)>,
) {
    let mates = Mate::all(all.iter().map(|(id, is, stand, mood, _, _, handling)| (id, is, stand, mood, handling)));
    // Everyone sees the others as they were before this tick.
    all.par_iter_mut().for_each(|(id, is, stand, mut mood, mut route, mut luck, handling)| {
        if handling.loose.is_some() {
            return;
        }
        let life = is.life(&creatures, &lives);
        let threat = |(id, body): (&Id, &Body)| {
            let to = (stand.position - body.dragon.position).as_vec3();
            let far = to.length();
            let toward = body.dragon.velocity.dot(to / far.max(1.0)).max(0.0);
            let large = 0.5 + 0.5 * body.anatomy.size / SCALE;
            (id.0, Threat { at: body.dragon.position, near: (far - toward * life.fears.expect_seconds) / large })
        };
        let threat = dragons.iter().map(threat).min_by(|a, b| a.1.near.total_cmp(&b.1.near).then(a.0.cmp(&b.0))).map(|(_, threat)| threat);
        // Nothing is worse than burning grass.
        let looks = (clock.tick + id.0.0).is_multiple_of(wild.look_ticks.into());
        let burns = if looks { burning(&fire, stand.position, clock.tick) } else { None };
        let threat = burns.map(|at| Threat { at, near: 0.0 }).or(threat);
        let mates: Vec<&Mate> = mates.iter().filter(|mate| mate.herd == is.herd && mate.id != id.0).collect();
        let mut luck = || random(&mut luck, id.0);

        mood.left -= TICK as f32;
        fear(life, stand, &mut mood, &mut luck, &mates, threat.as_ref());
        if mood.left <= 0.0 {
            let home = home(&pastures, &regions, is, stand.position.xz());
            choose(&land, life, (is, stand, home), &mut mood, &mut route, &mut luck, &mates);
        }
    });
}

/// Whether a dragon, or the fright of another one, changes what it does.
fn fear(life: &Temperament, stand: &Stand, mood: &mut Mood, luck: &mut impl FnMut() -> f32, mates: &[&Mate], threat: Option<&Threat>) {
    let dt = TICK as f32;
    let near = threat.map_or(f32::MAX, |threat| threat.near);
    let flees = mood.doing == Doing::Flee;
    // Whoever is out of breath is content with less.
    let far = lerp(if flees && mood.saw { life.fears.stays_afraid } else { 1.0 }, life.fears.tired_afraid, mood.tired);
    if let Some(threat) = threat.filter(|_| near < life.fears.flee_metres * far) {
        (mood.doing, mood.saw, mood.danger, mood.gaze) = (Doing::Flee, true, threat.at.xz(), Vec3::ZERO);
        mood.left = mood.left.max(2.0);
        return;
    }
    // Only those that still see it warn the others, or they would frighten each other forever.
    mood.saw = false;
    let here = stand.position.xz();
    let warned = mates.iter().filter(|mate| mate.at.distance(here) < life.fears.alarm_metres).find_map(|mate| mate.danger);
    if let Some(danger) = warned {
        // It takes a moment until all of them run.
        if flees || luck() < life.fears.alarm_chance {
            (mood.doing, mood.danger, mood.gaze) = (Doing::Flee, danger, Vec3::ZERO);
            mood.left = mood.left.max(1.5); // fixed: seconds, so that it runs a little even if the others stop at once
        }
        return;
    }
    if flees {
        return;
    }

    // It looks at a dragon that is new, and gets used to one that stays where it is.
    let seen = near < life.fears.notice_metres;
    mood.used = (mood.used + if seen { dt / life.watches.used_to_seconds } else { -dt / life.watches.forget_seconds }).clamp(0.0, 1.0);
    let calm = near > life.fears.flee_metres * life.fears.calm_factor;
    let looks_up = life.watches.look_up_chance * (1.0 - mood.used).powi(2) + life.watches.used_look_up_chance;
    if mood.doing != Doing::Watch && seen && (!calm || luck() < looks_up) {
        mood.doing = Doing::Watch;
        mood.left = life.watches.watch_seconds + life.watches.watch_seconds_more * luck();
    }
    if mood.doing == Doing::Watch {
        // fixed: it still sees a little farther than where it noticed the dragon, so that it doesn't look away at once
        let to = threat.filter(|_| near < life.fears.notice_metres * 1.3).map(|threat| (threat.at - stand.position).as_vec3());
        mood.gaze = to.unwrap_or(Vec3::ZERO).normalize_or_zero();
        if !calm {
            mood.left = mood.left.max(1.0);
        }
    }
}

/// What it does next, when it has done the last thing for long enough.
fn choose(
    land: &Land,
    life: &Temperament,
    (is, stand, (home, roam)): (&Breed, &Stand, (DVec2, f64)),
    mood: &mut Mood,
    route: &mut Route,
    luck: &mut impl FnMut() -> f32,
    mates: &[&Mate],
) {
    let here = stand.position.xz();
    let before = std::mem::replace(&mut mood.doing, Doing::Graze);
    mood.gaze = Vec3::ZERO;
    if before == Doing::Flee {
        mood.doing = Doing::Watch;
        mood.left = life.fears.calm_seconds * (0.6 + 0.8 * luck()); // fixed: not all of them at the same time
        return;
    }
    let chance = luck();
    if before == Doing::Graze && chance > 1.0 - life.watches.glance_chance {
        mood.doing = Doing::Watch;
        mood.left = life.watches.glance_seconds + life.watches.glance_seconds_more * luck();
        return;
    }
    mood.left = life.grazes.graze_seconds + life.grazes.graze_seconds_more * luck();
    let lost = here.distance(home) > roam;
    if before == Doing::Walk && !lost {
        return;
    }

    // A few steps to the next grass, back to the pasture, or after a female.
    let females = mates.iter().filter(|mate| mate.form == FormName::Female);
    let mother = females.map(|mate| mate.at).min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
    for _ in 0..8 {
        let (side, far) = (luck(), f64::from(luck()));
        if lost && let Some(last) = route.trail.last() {
            route.goal = *last;
            mood.doing = Doing::Walk;
            mood.left = 30.0 + 30.0 * side; // fixed: seconds until it tries another way home
            route.tries += 1;
            return;
        }
        let goal = match mother {
            // fixed: metres, a few lengths of an animal
            Some(mother) if is.form == FormName::Young && mother.distance(here) > 5.0 && !lost => mother + ahead(side * TAU) * (1.5 + far),
            _ if lost => home + ahead(side * TAU) * (roam * 0.6 * far.sqrt()), // fixed: well inside of its pasture
            _ => here + ahead(stand.yaw + (side - 0.5) * 2.6) * (0.8 + 4.0 * far), // fixed: some steps, to the next grass
        };
        let taken = mates.iter().any(|mate| mate.at.distance(goal) < life.herds.room_metres);
        let way = goal.distance(here);
        if taken || (!lost && (goal.distance(home) > roam || step(land, stand.position, goal, life.moves.climb_slope).is_none())) {
            continue;
        }
        route.goal = goal;
        mood.doing = Doing::Walk;
        // If something is in the way, it doesn't try forever.
        mood.left = way as f32 / life.moves.walk_speed * 1.6 + 3.0; // fixed: more time than it needs
        return;
    }
}
