//! Every animal goes where it wants to, around what is in its way, and remembers the way home.

use std::f32::consts::TAU;

use bevy_ecs::prelude::*;
use defs::{Creature, Every, Form, Region, Temperament, Wildlife};
use dragon_core::glam::{DVec2, Vec2, Vec3Swizzles};
use dragon_core::{TICK, lerp, smoothstep};
use protocol::animal::{Doing, turn};

use crate::components::{Breed, Clock, Handling, Mood, Pastures, Route, Stand};
use crate::herd::{Mate, NEXT, ahead, free, heading, home, step, straight};
use crate::{Id, Land};

pub(crate) fn run(
    (land, clock): (Res<Land>, Res<Clock>),
    (wild, lives): (Res<Wildlife>, Res<Every<Temperament>>),
    (creatures, regions, pastures): (Res<Every<Creature>>, Res<Every<Region>>, Res<Pastures>),
    mut all: Query<(&Id, &Breed, &mut Stand, &mut Mood, &mut Route, &Handling)>,
) {
    let mates = Mate::all(all.iter().map(|(id, is, stand, mood, _, handling)| (id, is, stand, mood, handling)));
    for (id, is, mut stand, mut mood, mut route, _) in all.iter_mut().filter(|(.., handling)| handling.loose.is_none()) {
        let looks = (clock.tick + id.0.0).is_multiple_of(wild.look_ticks.into());
        let mates: Vec<&Mate> = mates.iter().filter(|mate| mate.herd == is.herd && mate.id != id.0).collect();
        let home = home(&pastures, &regions, is, stand.position.xz());
        let life = is.life(&creatures, &lives);
        remember(&land, (&wild, life), &stand, &mut mood, &mut route, home, looks);
        go(&land, life, is.body(&creatures), &mut stand, &mut mood, &mut route, home, &mates, looks);
    }
}

/// One tick on its way. `looks` says whether it looks for a way now.
#[expect(clippy::too_many_arguments)]
fn go(
    land: &Land,
    life: &Temperament,
    body: &Form,
    stand: &mut Stand,
    mood: &mut Mood,
    route: &mut Route,
    home: (DVec2, f64),
    mates: &[&Mate],
    looks: bool,
) {
    let dt = TICK as f32;
    // Where to, and how fast.
    let here = stand.position.xz();
    let steep = if route.tries > 1 && mood.doing == Doing::Walk { life.moves.climb_slope_at_most } else { life.moves.climb_slope };
    let (wish, pace, far) = match mood.doing {
        Doing::Graze | Doing::Watch => (stand.yaw, 0.0, 0.0),
        Doing::Walk => {
            let to = route.goal - here;
            let far = to.length() as f32;
            // fixed: metres, close enough to be there
            if far < 0.3 && route.trail.is_empty() {
                mood.left = 0.0;
            }
            let pace = if far > life.moves.trots_beyond || route.trail.len() > 4 {
                life.moves.trot_speed
            } else {
                life.moves.walk_speed * body.walks_faster
            };
            // fixed: it slows down over the last metres, and never quite stands before it is there
            (heading(to.as_vec2()), pace.min(0.25 + far), f64::from(far.clamp(0.5, 5.0)))
        }
        Doing::Flee => {
            let run = life.moves.run_speed * body.runs_faster;
            let tired = lerp(1.0, life.moves.tired_speed, smoothstep(0.5, 1.0, mood.tired));
            (flight(life, stand, mood, mates, home), run * tired, 16.0) // fixed: metres that it looks ahead for a free way
        }
    };
    if pace > 0.0 && looks {
        route.way = free(land, stand.position, wish, far, steep);
    } else if pace == 0.0 {
        route.way = stand.yaw;
    }

    // Fast ones turn in a wide bow, and nobody runs well uphill.
    let flees = mood.doing == Doing::Flee;
    mood.tired = (mood.tired
        + if flees { dt / life.moves.tire_seconds } else { -dt / (life.moves.rests_slower * life.moves.tire_seconds) })
    .clamp(0.0, 1.0);
    let left = turn(stand.yaw, route.way);
    let most = if flees { life.moves.steer_fleeing } else { life.moves.steer_calm } * dt;
    stand.yaw = (stand.yaw + left.clamp(-most, most)).rem_euclid(TAU);
    let (_, [east, south]) = land.island.height_and_rise(here.x, here.y);
    let uphill = Vec2::new(east, south).dot(ahead(stand.yaw).as_vec2()).clamp(0.0, 0.8); // fixed: steeper than it can go
    let pace = pace * left.cos().max(0.15) * (1.0 - life.moves.uphill_costs * uphill); // fixed: it goes on a little while it turns around
    let change = if flees { life.moves.start_fleeing } else { life.moves.start_calm } * dt;
    let now = stand.pace;
    stand.pace += (pace - now).clamp(-change.max(now * 2.0 * dt), change);

    // Whoever is too close pushes.
    let mut push = DVec2::ZERO;
    for mate in mates {
        let off = here - mate.at;
        let apart = off.length();
        // fixed: from the same place there is no way apart
        let beside = apart > 1e-6;
        if apart < life.herds.touch_metres && beside {
            push += off / apart * (life.herds.touch_metres - apart) * life.herds.push_speed;
        }
    }
    let own = ahead(stand.yaw) * f64::from(stand.pace);
    let from = stand.position;
    let there = |way: DVec2| {
        step(land, from, here + way.normalize_or_zero() * NEXT, steep)?;
        step(land, from, here + way * TICK, steep)
    };
    if own + push != DVec2::ZERO {
        match there(own + push).or_else(|| there(own)) {
            Some(there) => stand.position = there,
            None => {
                stand.pace *= 0.8; // fixed: it stops within a few ticks
                route.way = free(land, stand.position, wish, far.max(1.0), steep);
                // fixed: it stands
                if mood.doing == Doing::Walk && stand.pace < 0.1 {
                    mood.left = 0.0;
                }
            }
        }
    }
}

/// Keeps the way that it flees in mind, and goes back on it.
// fixed: how near a point of its way is reached, so that it neither turns back nor cuts a corner into the water
fn remember(
    land: &Land,
    (wild, life): (&Wildlife, &Temperament),
    stand: &Stand,
    mood: &mut Mood,
    route: &mut Route,
    (home, roam): (DVec2, f64),
    looks: bool,
) {
    let here = stand.position.xz();
    if here.distance(home) < roam {
        if !route.trail.is_empty() && mood.doing == Doing::Walk {
            mood.left = 0.0;
        }
        route.trail.clear();
        route.tries = 0;
        return;
    }
    match mood.doing {
        Doing::Flee => {
            // Where it has been before, a loop ends.
            if let Some(i) = route.trail.iter().position(|p| p.distance(here) < wild.trail_metres * 0.7) {
                route.trail.truncate(i + 1);
            } else if route.trail.len() < wild.trail_points as usize
                && route.trail.last().is_none_or(|p| p.distance(here) > wild.trail_metres)
            {
                route.trail.push(here);
            }
        }
        Doing::Walk => {
            while let Some(last) = route.trail.last().copied() {
                let next = route.trail.len().checked_sub(2).map(|i| route.trail[i]);
                let shorter = || looks && next.is_some_and(|next| straight(land, stand.position, next, life.moves.climb_slope));
                if last.distance(here) > 1.5 && !shorter() {
                    route.goal = last;
                    break;
                }
                route.trail.pop();
                route.tries = 0;
                route.goal = next.unwrap_or(home);
                if last.distance(here) > 1.5 {
                    break;
                }
            }
        }
        _ => {}
    }
}

/// Where it runs: away from the danger, with the others, and round its pasture instead of off it.
// fixed: at which distances each of these counts, from the size of an animal and of a pasture
fn flight(life: &Temperament, stand: &Stand, mood: &Mood, mates: &[&Mate], (home, roam): (DVec2, f64)) -> f32 {
    let here = stand.position.xz();
    let away = (here - mood.danger).as_vec2();
    // With a dragon right above, every way is as good as the one it already has.
    let mut wish = if away.length() > 4.0 { away.normalize() } else { ahead(stand.yaw).as_vec2() * 0.8 };
    let near: Vec<_> = mates.iter().filter(|mate| mate.at.distance(here) < life.fears.alarm_metres).collect();
    if !near.is_empty() {
        let count = near.len() as f64;
        let middle = near.iter().map(|mate| mate.at).sum::<DVec2>() / count;
        let same = near.iter().map(|mate| ahead(mate.yaw)).sum::<DVec2>() / count;
        wish += ((middle - here) / 25.0).as_vec2().clamp_length_max(life.herds.stays_together) + same.as_vec2() * life.herds.runs_along;
        for mate in near {
            let off = here - mate.at;
            let apart = off.length().max(0.1);
            if apart < 2.5 {
                wish += (off / apart * (0.5 * (1.0 - apart / 2.5))).as_vec2();
            }
        }
    }
    let out = ((here - home) / roam).as_vec2();
    let (far, out) = (out.length(), out.normalize_or(Vec2::X));
    let along = out.perp() * out.perp().dot(ahead(stand.yaw).as_vec2()).signum();
    let leaves = wish.dot(out).max(0.0) * smoothstep(0.35, 0.9, far);
    wish += along * leaves - out * (leaves + 1.5 * smoothstep(0.7, 1.4, far));
    heading(wish)
}
