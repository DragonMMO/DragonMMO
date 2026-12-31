//! Sheep live in flocks, and deer in smaller ones just like them. They graze, stay together, look up at dragons, and run from those that come too
//! close. What happens to one that a dragon catches is in [`crate::hunt`].

use std::f32::consts::{PI, TAU};

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec2, DVec3, Vec2, Vec3, Vec3Swizzles};
use dragon_core::{EntityId, TICK, lerp, smoothstep};
use flight::anatomy::SCALE;
use protocol::sheep::{Doing, Kind, turn};
use serde::{Deserialize, Serialize};
use world::noise::{hash, unit};

use crate::burn::Fire;
use crate::hunt::{Hunting, Loose};
use crate::{Body, Clock, Id, Land, NextId};

const SEED: u32 = 0x5EE9;
/// Ticks between two looks at the ground ahead.
const LOOKS: u64 = 8;
/// Metres in which the fright of one sheep is that of all others in its flock.
const HEARD: f64 = 45.0;
/// Metres between the middles of two sheep that touch.
const TOUCH: f64 = 0.9;
/// Metres ahead that must be free. A single tick is too short to tell a slope from a wall.
const NEXT: f64 = 0.7;
/// Metres between two points of the way that it remembers, and the most of them.
const TRAIL: (f64, usize) = (3.0, 1000);
/// Metres up for each metre ahead that it climbs, and what it can do if there is no other way.
const STEEP: [f64; 2] = [0.75, 2.5];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flock {
    /// Metres to the east and to the south.
    pub at: (f64, f64),
    pub roam: f64,
    #[serde(default)]
    pub rams: u32,
    #[serde(default)]
    pub ewes: u32,
    #[serde(default)]
    pub lambs: u32,
    #[serde(default)]
    pub deer: u32,
}

/// The numbers in `assets/data/sheep.ron`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Resource)]
#[serde(deny_unknown_fields)]
pub struct Flocks {
    pub flocks: Vec<Flock>,
    pub walk: f32,
    pub trot: f32,
    pub run: f32,
    pub tires: f32,
    pub room: f64,
    pub notice: f32,
    pub flee: f32,
    pub ahead: f32,
    pub calm: f32,
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Sheep {
    pub(crate) kind: Kind,
    /// Its place in the list of flocks.
    pub(crate) flock: u32,
    pub(crate) position: DVec3,
    pub(crate) yaw: f32,
    pub(crate) pace: f32,
    pub(crate) doing: Doing,
    pub(crate) gaze: Vec3,
    /// The heading that it chose when it last looked at the ground ahead.
    pub(crate) way: f32,
    /// Where it walks to.
    pub(crate) goal: DVec2,
    /// The way that it fled from its pasture, for going back. Straight home there may be water or a cliff.
    pub(crate) trail: Vec<DVec2>,
    /// How often it gave up on its way back since the last point of the trail.
    pub(crate) tries: u32,
    /// Seconds until it does something else.
    pub(crate) left: f32,
    /// What it runs from, and whether it saw that itself.
    pub(crate) danger: DVec2,
    pub(crate) saw: bool,
    /// How used it is to the dragon that is near, from 0 to 1.
    pub(crate) used: f32,
    /// How far it is out of breath, from 0 to 1.
    pub(crate) tired: f32,
    /// How often it was up to luck so far.
    pub(crate) luck: u32,
    /// What happens to it while it is not on its own feet.
    pub(crate) loose: Option<Loose>,
    /// 0 is raw, 1 well done and 2 burnt.
    pub(crate) toasted: f32,
}

/// What a sheep knows about another one of its flock.
struct Mate {
    id: EntityId,
    kind: Kind,
    flock: u32,
    at: DVec2,
    yaw: f32,
    /// What it saw and runs from.
    danger: Option<DVec2>,
}

/// The nearest dragon.
struct Threat {
    at: DVec3,
    /// Metres that an adult would be away that is as frightening.
    near: f32,
}

/// North is 0, and east a quarter turn.
pub(crate) fn heading(way: Vec2) -> f32 {
    way.x.atan2(-way.y)
}

pub(crate) fn ahead(yaw: f32) -> DVec2 {
    Vec2::new(yaw.sin(), -yaw.cos()).as_dvec2()
}

/// Where a sheep comes to stand that goes from one point to another one nearby, unless there is water, a tree or
/// a steep step in the way.
fn step(land: &Land, from: DVec3, to: DVec2, steep: f64) -> Option<DVec3> {
    let island = &land.island;
    let at = DVec3::new(to.x, island.floor(DVec3::new(to.x, from.y + 1.0, to.y)), to.y);
    let (rise, long) = (at.y - from.y, from.xz().distance(to));
    let wet = island.water(to.x, to.y).is_some_and(|level| f64::from(level) > at.y + 0.12);
    let tree = || land.trunks.near(at + DVec3::Y * 0.5).is_some_and(|(far, _)| far < 0.45);
    // What it can run down it can also climb, or it would never come home.
    (!wet && rise.abs() < 0.12 + steep * long && !tree()).then_some(at)
}

/// Whether a straight line is free.
fn straight(land: &Land, from: DVec3, to: DVec2) -> bool {
    let steps = (from.xz().distance(to) / 1.5).ceil().max(1.0) as u32;
    let mut p = Some(from);
    for i in 1..=steps {
        p = p.and_then(|p| step(land, p, from.xz().lerp(to, f64::from(i) / f64::from(steps)), STEEP[0]));
    }
    p.is_some()
}

/// The heading nearest to `wish` that is free for some metres, or free for the longest way.
fn free(land: &Land, from: DVec3, wish: f32, far: f64, steep: f64) -> f32 {
    let clear = |yaw: f32| {
        let (mut p, mut long) = (from, NEXT);
        loop {
            match step(land, p, from.xz() + ahead(yaw) * long, steep) {
                Some(_) if long >= far => return 1.0,
                Some(next) => p = next,
                None => return ((long - NEXT) / far) as f32,
            }
            long += 2.0;
        }
    };
    let mut best = (f32::MIN, wish);
    for turned in [0.0, 0.35, -0.35, 0.7, -0.7, 1.1, -1.1, 1.6, -1.6, 2.2, -2.2, PI] {
        let score = turned.cos() + 2.5 * clear(wish + turned);
        if score > best.0 {
            best = (score, wish + turned);
        }
        if turned == 0.0 && score > 3.4 {
            break;
        }
    }
    best.1
}

/// A new sheep in a flock, at a place where there is room, if there is one within `wide` metres of the middle.
/// Each `seed` has a luck of its own.
fn appear(land: &Land, flocks: &Flocks, flock: u32, kind: Kind, wide: f64, taken: &[DVec2], seed: i32) -> Option<Sheep> {
    let middle = DVec2::from(flocks.flocks[flock as usize].at);
    let mut luck = 0;
    let mut random = || {
        luck += 1;
        unit(hash(seed, luck, SEED + 1))
    };
    let position = (0..60).find_map(|_| {
        let (far, side) = (f64::from(random().sqrt()) * wide, random() * TAU);
        let at = middle + ahead(side) * far;
        let high = land.island.height(at.x, at.y);
        let good = land.island.normal(at.x, at.y).y > 0.85 && taken.iter().all(|other| other.distance(at) > flocks.room);
        step(land, DVec3::new(at.x, high.into(), at.y), at, STEEP[0]).filter(|_| good)
    })?;
    let yaw = random() * TAU;
    Some(Sheep {
        kind,
        flock,
        position,
        yaw,
        pace: 0.0,
        doing: Doing::Graze,
        gaze: Vec3::ZERO,
        way: yaw,
        goal: position.xz(),
        trail: Vec::new(),
        tries: 0,
        left: random() * 15.0,
        danger: position.xz(),
        saw: false,
        used: 0.0,
        tired: 0.0,
        luck: 0,
        loose: None,
        toasted: 0.0,
    })
}

/// Puts all flocks on their pastures.
pub(crate) fn settle(world: &mut World) {
    let (land, flocks) = (world.resource::<Land>().clone(), world.resource::<Flocks>().clone());
    for (number, flock) in (0..).zip(&flocks.flocks) {
        let count = flock.rams + flock.ewes + flock.lambs + flock.deer;
        let wide = (f64::from(count).sqrt() * 4.5).min(flock.roam);
        let mut taken: Vec<DVec2> = Vec::new();
        for i in 0..count {
            let kind = match i {
                i if i < flock.ewes => Kind::Ewe,
                i if i < flock.ewes + flock.rams => Kind::Ram,
                i if i < flock.ewes + flock.rams + flock.lambs => Kind::Lamb,
                _ => Kind::Deer,
            };
            // There may be no room for more.
            let new = appear(&land, &flocks, number, kind, wide, &taken, (number * 1000 + i) as i32);
            let Some(sheep) = new else { continue };
            taken.push(sheep.position.xz());
            let id = &mut world.resource_mut::<NextId>().0;
            let new = EntityId(*id);
            *id += 1;
            world.spawn((Id(new), sheep));
        }
    }
}

/// Every now and then another one joins a flock that lost some, while no dragon is there to see it.
pub(crate) fn restock(
    (land, flocks, hunting, clock): (Res<Land>, Res<Flocks>, Res<Hunting>, Res<Clock>),
    mut next: ResMut<NextId>,
    mut commands: Commands,
    dragons: Query<&Body>,
    all: Query<&Sheep>,
) {
    let every = (f64::from(hunting.returns.max(1.0)) / TICK) as u64;
    for (number, flock) in (0..).zip(&flocks.flocks) {
        if !(clock.tick + u64::from(number) * 97).is_multiple_of(every) {
            continue;
        }
        let at = DVec2::from(flock.at);
        if dragons.iter().any(|body| body.dragon.position.xz().distance(at) < f64::from(flocks.notice) + flock.roam) {
            continue;
        }
        let own = || all.iter().filter(|sheep| sheep.flock == number && sheep.loose.is_none());
        let has = |kind: Kind| own().filter(|sheep| sheep.kind == kind).count() as u32;
        let missing = [(Kind::Ewe, flock.ewes), (Kind::Lamb, flock.lambs), (Kind::Ram, flock.rams), (Kind::Deer, flock.deer)];
        let Some((kind, _)) = missing.into_iter().find(|&(kind, count)| has(kind) < count) else { continue };
        let taken: Vec<DVec2> = own().map(|sheep| sheep.position.xz()).collect();
        if let Some(sheep) = appear(&land, &flocks, number, kind, flock.roam, &taken, clock.tick as i32) {
            commands.spawn((Id(EntityId(next.0)), sheep));
            next.0 += 1;
        }
    }
}

/// The fire around a sheep that it runs from.
fn burning(fire: &Fire, sheep: &Sheep, tick: u64) -> Option<Threat> {
    let mut ways = [DVec3::NEG_Z, DVec3::X, DVec3::Z, DVec3::NEG_X].into_iter().map(|way| sheep.position + way * 3.5);
    let at = ways.find(|&at| fire.burns.burning(at, 2.0, tick))?;
    Some(Threat { at, near: 0.0 })
}

/// Every sheep does what the ground, its flock and the dragons make it do.
pub(crate) fn graze(
    land: Res<Land>,
    flocks: Res<Flocks>,
    clock: Res<Clock>,
    fire: Res<Fire>,
    dragons: Query<&Body>,
    mut all: Query<(&Id, &mut Sheep), Without<Body>>,
) {
    // Everyone sees the others as they were before this tick. In a fixed order, sums come out the same after a save.
    let mut mates: Vec<Mate> = (all.iter())
        .filter(|(_, sheep)| sheep.loose.is_none())
        .map(|(id, sheep)| Mate {
            id: id.0,
            kind: sheep.kind,
            flock: sheep.flock,
            at: sheep.position.xz(),
            yaw: sheep.yaw,
            danger: (sheep.saw && sheep.doing == Doing::Flee).then_some(sheep.danger),
        })
        .collect();
    mates.sort_by_key(|mate| mate.id);
    for (id, mut sheep) in all.iter_mut().filter(|(_, sheep)| sheep.loose.is_none()) {
        let threat = |body: &Body| {
            let to = (sheep.position - body.dragon.position).as_vec3();
            let far = to.length();
            let toward = body.dragon.velocity.dot(to / far.max(1.0)).max(0.0);
            let large = 0.5 + 0.5 * body.anatomy.size / SCALE;
            Threat { at: body.dragon.position, near: (far - toward * flocks.ahead) / large }
        };
        let threat = dragons.iter().map(threat).min_by(|a, b| a.near.total_cmp(&b.near));
        let looks = (clock.tick + id.0.0).is_multiple_of(LOOKS);
        // Nothing is worse than burning grass.
        let threat = if looks { burning(&fire, &sheep, clock.tick) } else { None }.or(threat);
        let near = || mates.iter().filter(|mate| mate.flock == sheep.flock && mate.id != id.0);
        let mates: Vec<&Mate> = near().collect();
        sheep.live(id.0, &land, &flocks, &mates, threat.as_ref(), looks);
    }
}

impl Sheep {
    pub(crate) fn shown(&self, id: EntityId) -> protocol::Sheep {
        let Self { kind, position, yaw, pace, doing, gaze, toasted, .. } = *self;
        let loose = self.loose.as_ref().map(Loose::shown);
        protocol::Sheep { id, kind, position, yaw, pace, doing, gaze, loose, toasted }
    }

    fn random(&mut self, id: EntityId) -> f32 {
        self.luck = self.luck.wrapping_add(1);
        unit(hash(id.0 as i32, self.luck as i32, SEED))
    }

    /// The middle of its pasture, and how far it may be from there.
    fn home(&self, flocks: &Flocks) -> (DVec2, f64) {
        flocks.flocks.get(self.flock as usize).map_or((self.position.xz(), 20.0), |flock| (flock.at.into(), flock.roam))
    }

    /// One tick of its life. `looks` says whether it looks for a way now.
    fn live(&mut self, id: EntityId, land: &Land, flocks: &Flocks, mates: &[&Mate], threat: Option<&Threat>, looks: bool) {
        let dt = TICK as f32;
        self.left -= dt;
        self.mind(id, flocks, mates, threat);
        if self.left <= 0.0 {
            self.choose(id, land, flocks, mates);
        }

        // Where to, and how fast.
        let here = self.position.xz();
        self.remember(land, flocks, looks);
        let steep = STEEP[usize::from(self.tries > 1 && self.doing == Doing::Walk)];
        let lamb = self.kind == Kind::Lamb;
        let (wish, pace, far) = match self.doing {
            Doing::Graze | Doing::Watch => (self.yaw, 0.0, 0.0),
            Doing::Walk => {
                let to = self.goal - here;
                let far = to.length() as f32;
                if far < 0.3 && self.trail.is_empty() {
                    self.left = 0.0;
                }
                let pace = if far > 25.0 || self.trail.len() > 4 { flocks.trot } else { flocks.walk * if lamb { 1.4 } else { 1.0 } };
                (heading(to.as_vec2()), pace.min(0.25 + far), f64::from(far.clamp(0.5, 5.0)))
            }
            Doing::Flee => {
                let run = flocks.run * if lamb { 0.94 } else { 1.0 };
                (self.flight(mates, self.home(flocks)), run * lerp(1.0, 0.55, smoothstep(0.5, 1.0, self.tired)), 16.0)
            }
        };
        if pace > 0.0 && looks {
            self.way = free(land, self.position, wish, far, steep);
        } else if pace == 0.0 {
            self.way = self.yaw;
        }

        // Fast ones turn in a wide bow, and nobody runs well uphill.
        let flees = self.doing == Doing::Flee;
        self.tired = (self.tired + if flees { dt / flocks.tires } else { -dt / (3.0 * flocks.tires) }).clamp(0.0, 1.0);
        let left = turn(self.yaw, self.way);
        let most = if flees { 4.5 } else { 1.8 } * dt;
        self.yaw = (self.yaw + left.clamp(-most, most)).rem_euclid(TAU);
        let (_, [east, south]) = land.island.height_and_rise(here.x, here.y);
        let uphill = Vec2::new(east, south).dot(ahead(self.yaw).as_vec2()).clamp(0.0, 0.8);
        let pace = pace * left.cos().max(0.15) * (1.0 - 0.6 * uphill);
        let change = if flees { 7.0 } else { 1.5 } * dt;
        self.pace += (pace - self.pace).clamp(-change.max(self.pace * 2.0 * dt), change);

        // Whoever is too close pushes.
        let mut push = DVec2::ZERO;
        for mate in mates {
            let off = here - mate.at;
            let apart = off.length();
            if apart < TOUCH && apart > 1e-6 {
                push += off / apart * (TOUCH - apart) * 6.0;
            }
        }
        let own = ahead(self.yaw) * f64::from(self.pace);
        let go = |way: DVec2| {
            step(land, self.position, here + way.normalize_or_zero() * NEXT, steep)?;
            step(land, self.position, here + way * TICK, steep)
        };
        if own + push != DVec2::ZERO {
            match go(own + push).or_else(|| go(own)) {
                Some(there) => self.position = there,
                None => {
                    self.pace *= 0.8;
                    self.way = free(land, self.position, wish, far.max(1.0), steep);
                    if self.doing == Doing::Walk && self.pace < 0.1 {
                        self.left = 0.0;
                    }
                }
            }
        }
    }

    /// Keeps the way that it flees in mind, and goes back on it.
    fn remember(&mut self, land: &Land, flocks: &Flocks, looks: bool) {
        let here = self.position.xz();
        let (home, roam) = self.home(flocks);
        if here.distance(home) < roam {
            if !self.trail.is_empty() && self.doing == Doing::Walk {
                self.left = 0.0;
            }
            self.trail.clear();
            self.tries = 0;
            return;
        }
        match self.doing {
            Doing::Flee => {
                // Where it has been before, a loop ends.
                if let Some(i) = self.trail.iter().position(|p| p.distance(here) < TRAIL.0 * 0.7) {
                    self.trail.truncate(i + 1);
                } else if self.trail.len() < TRAIL.1 && self.trail.last().is_none_or(|p| p.distance(here) > TRAIL.0) {
                    self.trail.push(here);
                }
            }
            Doing::Walk => {
                while let Some(last) = self.trail.last().copied() {
                    let next = self.trail.len().checked_sub(2).map(|i| self.trail[i]);
                    let shorter = || looks && next.is_some_and(|next| straight(land, self.position, next));
                    if last.distance(here) > 1.5 && !shorter() {
                        self.goal = last;
                        break;
                    }
                    self.trail.pop();
                    self.tries = 0;
                    self.goal = next.unwrap_or(home);
                    if last.distance(here) > 1.5 {
                        break;
                    }
                }
            }
            _ => {}
        }
    }

    /// Whether a dragon, or the fright of another one, changes what it does.
    fn mind(&mut self, id: EntityId, flocks: &Flocks, mates: &[&Mate], threat: Option<&Threat>) {
        let dt = TICK as f32;
        let near = threat.map_or(f32::MAX, |threat| threat.near);
        let flees = self.doing == Doing::Flee;
        // Whoever is out of breath is content with less.
        let far = lerp(if flees && self.saw { 1.6 } else { 1.0 }, 0.65, self.tired);
        if let Some(threat) = threat.filter(|_| near < flocks.flee * far) {
            (self.doing, self.saw, self.danger, self.gaze) = (Doing::Flee, true, threat.at.xz(), Vec3::ZERO);
            self.left = self.left.max(2.0);
            return;
        }
        // Only those that still see it warn the others, or they would frighten each other forever.
        self.saw = false;
        let here = self.position.xz();
        let warned = mates.iter().filter(|mate| mate.at.distance(here) < HEARD).find_map(|mate| mate.danger);
        if let Some(danger) = warned {
            // It takes a moment until all of them run.
            if flees || self.random(id) < 0.07 {
                (self.doing, self.danger, self.gaze) = (Doing::Flee, danger, Vec3::ZERO);
                self.left = self.left.max(1.5);
            }
            return;
        }
        if flees {
            return;
        }

        // It looks at a dragon that is new, and gets used to one that stays where it is.
        let seen = near < flocks.notice;
        self.used = (self.used + if seen { dt / 25.0 } else { -dt / 60.0 }).clamp(0.0, 1.0);
        let calm = near > flocks.flee * 1.35;
        if self.doing != Doing::Watch && seen && (!calm || self.random(id) < 0.03 * (1.0 - self.used).powi(2) + 0.0008) {
            self.doing = Doing::Watch;
            self.left = 3.0 + 4.0 * self.random(id);
        }
        if self.doing == Doing::Watch {
            let to = threat.filter(|_| near < flocks.notice * 1.3).map(|threat| (threat.at - self.position).as_vec3());
            self.gaze = to.unwrap_or(Vec3::ZERO).normalize_or_zero();
            if !calm {
                self.left = self.left.max(1.0);
            }
        }
    }

    /// What it does next, when it has done the last thing for long enough.
    fn choose(&mut self, id: EntityId, land: &Land, flocks: &Flocks, mates: &[&Mate]) {
        let (home, roam) = self.home(flocks);
        let here = self.position.xz();
        let before = std::mem::replace(&mut self.doing, Doing::Graze);
        self.gaze = Vec3::ZERO;
        if before == Doing::Flee {
            self.doing = Doing::Watch;
            self.left = flocks.calm * (0.6 + 0.8 * self.random(id));
            return;
        }
        let luck = self.random(id);
        if before == Doing::Graze && luck > 0.86 {
            self.doing = Doing::Watch;
            self.left = 2.0 + 4.0 * self.random(id);
            return;
        }
        self.left = 5.0 + 14.0 * self.random(id);
        let lost = here.distance(home) > roam;
        if before == Doing::Walk && !lost {
            return;
        }

        // A few steps to the next grass, back to the pasture, or after an ewe.
        let ewes = mates.iter().filter(|mate| mate.kind == Kind::Ewe);
        let ewe = ewes.map(|mate| mate.at).min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        for _ in 0..8 {
            let (side, far) = (self.random(id), f64::from(self.random(id)));
            if lost && let Some(last) = self.trail.last() {
                self.goal = *last;
                self.doing = Doing::Walk;
                self.left = 30.0 + 30.0 * side;
                self.tries += 1;
                return;
            }
            let goal = match ewe {
                Some(ewe) if self.kind == Kind::Lamb && ewe.distance(here) > 5.0 && !lost => ewe + ahead(side * TAU) * (1.5 + far),
                _ if lost => home + ahead(side * TAU) * (roam * 0.6 * far.sqrt()),
                _ => here + ahead(self.yaw + (side - 0.5) * 2.6) * (0.8 + 4.0 * far),
            };
            let taken = mates.iter().any(|mate| mate.at.distance(goal) < flocks.room);
            let way = goal.distance(here);
            if taken || (!lost && (goal.distance(home) > roam || step(land, self.position, goal, STEEP[0]).is_none())) {
                continue;
            }
            self.goal = goal;
            self.doing = Doing::Walk;
            // If something is in the way, it doesn't try forever.
            self.left = way as f32 / flocks.walk.max(0.1) * 1.6 + 3.0;
            return;
        }
    }

    /// Where it runs: away from the danger, with the others, and round its pasture instead of off it.
    fn flight(&self, mates: &[&Mate], (home, roam): (DVec2, f64)) -> f32 {
        let here = self.position.xz();
        let away = (here - self.danger).as_vec2();
        // With a dragon right above, every way is as good as the one it already has.
        let mut wish = if away.length() > 4.0 { away.normalize() } else { ahead(self.yaw).as_vec2() * 0.8 };
        let near: Vec<_> = mates.iter().filter(|mate| mate.at.distance(here) < HEARD).collect();
        if !near.is_empty() {
            let count = near.len() as f64;
            let middle = near.iter().map(|mate| mate.at).sum::<DVec2>() / count;
            let same = near.iter().map(|mate| ahead(mate.yaw)).sum::<DVec2>() / count;
            wish += ((middle - here) / 25.0).as_vec2().clamp_length_max(0.5) + same.as_vec2() * 0.4;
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
        let along = out.perp() * out.perp().dot(ahead(self.yaw).as_vec2()).signum();
        let leaves = wish.dot(out).max(0.0) * smoothstep(0.35, 0.9, far);
        wish += along * leaves - out * (leaves + 1.5 * smoothstep(0.7, 1.4, far));
        heading(wish)
    }
}
