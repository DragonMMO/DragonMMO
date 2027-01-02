//! Breath: a dragon sprays two liquids that burn as soon as they meet. The drops fly, fall, and slide
//! over what they hit, until they have burned up. On other dragons most of them stay, see [`crate::splash`].
//!
//! Snapshots only say how hard and where to a dragon breathes. Whoever wants the drops, such as a client
//! that draws them, lets a [`Jet`] follow the snapshots, and gets the same ones as the simulation.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use defs::FireBreath;
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, TICK, lerp};
use flight::anatomy::{GRAVITY, MOUTH, ROOT, SKULL};
use flight::{Anatomy, Pose};
use protocol::Snapshot;
use serde::{Deserialize, Serialize};
use world::trunks::{About, Nearby};

use crate::Land;
use crate::components::BreathReserve;
use crate::place::Place;
use crate::splash::{Contact, Met, Others, Target, around, carried, close, hits};
use crate::together::change_together;

/// A drop of burning liquid.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drop {
    pub at: DVec3,
    pub velocity: Vec3,
    /// From 0 when it leaves the mouth to 1 when it has burned up.
    pub age: f32,
    pub met: Met,
}

/// Where a jet begins and how it moves.
#[derive(Clone, Copy, Debug)]
pub struct Mouth {
    pub at: DVec3,
    /// Where it points.
    pub ahead: Vec3,
    /// Speed of the dragon.
    pub velocity: Vec3,
}

impl Mouth {
    pub fn new(pose: &Pose, anatomy: &Anatomy, velocity: Vec3) -> Self {
        let places = pose.places(anatomy);
        let from = (MOUTH - ROOT) * anatomy.size - anatomy.hinges[SKULL].at;
        Self { at: pose.position + Vec3::from(places.point(SKULL, from)).as_dvec3(), ahead: places.turn[SKULL] * Vec3::NEG_Z, velocity }
    }
}

/// All drops that one dragon has in the air and on the ground.
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Jet {
    pub drops: Vec<Drop>,
    /// How many there were so far. Their small differences follow from it.
    count: u32,
    /// Whom it has hit in this tick.
    #[serde(skip)]
    pub hits: Vec<Contact>,
}

/// The way to breathe that hits something that moves, and the share of their time that the drops need to
/// get there.
// fixed: it only keeps the logarithm finite for what is out of reach
pub(crate) fn meets(fire: &FireBreath, anatomy: &Anatomy, mouth: &Mouth, at: DVec3, velocity: Vec3) -> (Vec3, f32) {
    let pace = anatomy.growth.sqrt();
    let (fast, drag) = (fire.drop_speed * pace, fire.drop_drag / pace);
    let to = (at - mouth.at).as_vec3();
    let longest = fire.drop_burns_seconds * pace;
    let (mut way, mut left) = (to, (to.length() / fast).min(longest));
    for _ in 0..4 {
        // The air slows them down, and they fall.
        let slowed = (1.0 - (-drag * left).exp()) / drag;
        way = to + velocity * left - mouth.velocity * slowed + Vec3::Y * (GRAVITY * (left - slowed) / drag);
        left = -(1.0 - drag * way.length() / fast).max(0.05).ln() / drag;
        left = left.min(longest);
    }
    (way.normalize_or(mouth.ahead), left / longest)
}

/// A number from -1 to 1 that always belongs to the same drop.
fn luck(count: u32, which: u32) -> f32 {
    let mut x = count.wrapping_mul(4).wrapping_add(which).wrapping_mul(0x9e37_79b9);
    x = (x ^ x >> 15).wrapping_mul(0x85eb_ca6b);
    x = (x ^ x >> 13).wrapping_mul(0xc2b2_ae35);
    (x ^ x >> 16) as f32 / u32::MAX as f32 * 2.0 - 1.0
}

/// Drops that left the mouth one after the other are close together, so this many look at once who is in their way.
const GROUP: usize = 16;

// fixed: how thick the fire around a drop is
/// How far around a drop somebody gets hit, in sizes. Around older ones there is more fire.
fn room(age: f32) -> f32 {
    0.12 + 0.6 * age
}

impl Jet {
    /// Goes one tick on. The length of `breath` says how hard the dragon breathes, from 0 to 1.
    pub fn step(&mut self, fire: &FireBreath, land: &Land, others: Others, anatomy: &Anatomy, mouth: &Mouth, breath: Vec3) {
        self.hits.clear();
        if self.drops.is_empty() && breath == Vec3::ZERO {
            return;
        }
        let dt = TICK as f32;
        // Everything about a smaller dragon is as fast as things fall next to it.
        let pace = anatomy.growth.sqrt();
        let place = Place::new(&land.island, &land.trunks, mouth.at);
        let slows = (-fire.drop_drag / pace * dt).exp();
        // Twice in a tick, so half of it each time.
        let slides = (-fire.drop_slides / pace * dt).exp().sqrt();
        let near = others.near(&self.drops);
        for (group, drops) in self.drops.chunks_mut(GROUP).enumerate() {
            // Where each of them was, if it flies.
            let mut from = [None; GROUP];
            let (mut low, mut high, mut fastest) = (DVec3::MAX, DVec3::MIN, 0.0f32);
            for (drop, from) in drops.iter_mut().zip(&mut from) {
                drop.age += dt / (fire.drop_burns_seconds * pace);
                if drop.clings() {
                    if !carried(drop, &near) {
                        drop.age = 1.0;
                    }
                    continue;
                }
                *from = Some(drop.at);
                drop.velocity.y -= GRAVITY * dt;
                drop.velocity *= slows;
                let next = drop.at + (drop.velocity * dt).as_dvec3();
                (low, high) = (low.min(drop.at).min(next), high.max(drop.at).max(next));
                fastest = fastest.max(drop.velocity.length_squared());
            }
            if from.iter().all(Option::is_none) {
                continue;
            }
            let size = fire.drop_size * anatomy.size;
            let around = place.nearby([low, high], size + reach(fastest.sqrt(), dt));
            for (drop, _) in drops.iter_mut().zip(from).filter(|(_, from)| from.is_some()) {
                drop.fly(&place, around.as_ref(), size, slides, dt);
                (low, high) = (low.min(drop.at), high.max(drop.at));
            }
            // Few of them have anybody in their way.
            let oldest = drops.iter().map(|drop| drop.age).fold(0.0, f32::max);
            let close: Vec<&Target> = close(&near, [low, high], room(oldest) * anatomy.size).collect();
            if close.is_empty() {
                continue;
            }
            for (i, (drop, from)) in drops.iter_mut().zip(from).enumerate() {
                let Some(from) = from else { continue };
                let lucky = 0.5 + 0.5 * luck(self.count.wrapping_add((group * GROUP + i) as u32), 1);
                self.hits.extend(hits(drop, from, &close, room(drop.age) * anatomy.size, lucky));
            }
        }
        self.drops.retain(|drop| drop.age < 1.0);

        let strength = breath.length();
        if strength < fire.opens_at {
            return;
        }
        let ahead = breath / strength;
        for i in 0..fire.drops_each_tick {
            let part = (i as f32 + 0.5) / fire.drops_each_tick as f32;
            let off = Vec3::new(luck(self.count, 0), luck(self.count, 1), luck(self.count, 2)) * fire.drop_spread;
            // It comes in gushes, and never backwards.
            let gush = (1.0 + fire.gushes * luck(self.count / 7, 3) + fire.sputters * luck(self.count, 3)).max(0.1); // fixed: only for numbers that are far off
            let fast = fire.drop_speed * pace * gush * lerp(fire.slowest_share, 1.0, strength);
            let velocity = (ahead + off).normalize_or(ahead) * fast + mouth.velocity;
            let at = mouth.at + ((velocity - mouth.velocity) * dt * part).as_dvec3();
            self.drops.push(Drop { at, velocity, age: dt * part / (fire.drop_burns_seconds * pace), met: Met::Nobody });
            self.count = self.count.wrapping_add(1);
        }
    }
}

// fixed: as much as a trunk leans and gets thicker on so small a step
/// How far around the middle of its way a drop needs to know of trunks, for its speed.
fn reach(fast: f32, dt: f32) -> f32 {
    0.5 * fast * dt + 0.1
}

impl Drop {
    /// Moves it, and keeps it out of everything solid. `room` is how far it stays away, and `slides` the
    /// share of its speed that it keeps while it touches something. `around` is what is near its way, if that is known.
    fn fly(&mut self, place: &Place, around: Option<&Nearby>, room: f32, slides: f32, dt: f32) {
        // Half a step at a time, or it would fly through thin trunks. Most drops have none near both places, or near the one
        // where they slide to from the ground.
        let half = self.velocity * dt * 0.5;
        let middle = self.at + half.as_dvec3() * 1.5; // fixed: the middle between both places
        let wide = half.length();
        let mut about = around.map_or(About::Trunks, |around| around.about(middle, room + reach(self.velocity.length(), dt)));
        if about == About::Air {
            self.at += half.as_dvec3();
            self.at += half.as_dvec3();
            return;
        }
        for _ in 0..2 {
            self.at += (self.velocity * dt * 0.5).as_dvec3();
            if about == About::Trunks
                && let Some((far, out)) = place.wall_within(self.at, room)
                && far < room
            {
                self.touch((out * (room - far)).as_dvec3(), out, slides);
            }
            let below = place.below(self.at);
            let water = below.water.unwrap_or(f64::MIN);
            let floor = below.floor.max(water) + f64::from(room);
            if self.at.y < floor {
                let up = if water + f64::from(room) >= floor { Vec3::Y } else { place.up(self.at, &below) };
                self.touch(DVec3::Y * (floor - self.at.y), up, slides);
                // It goes somewhere else from here.
                let next = self.at + (self.velocity * dt * 0.5).as_dvec3();
                if next.distance_squared(middle) > f64::from(wide * wide) {
                    about = About::Trunks;
                }
            }
        }
    }

    fn touch(&mut self, back: DVec3, out: Vec3, slides: f32) {
        self.at += back;
        self.velocity -= out * self.velocity.dot(out).min(0.0);
        self.velocity *= slides;
    }
}

/// The drops of all dragons, made again from snapshots.
#[derive(Default)]
pub struct Jets(HashMap<EntityId, (Anatomy, Jet)>);

impl Jets {
    /// Call it once for each snapshot, in their order.
    pub fn follow(&mut self, fire: &FireBreath, land: &Land, now: &Snapshot) {
        let all: HashMap<EntityId, &protocol::Dragon> = now.dragons.iter().map(|dragon| (dragon.id, dragon)).collect();
        self.0.retain(|id, _| all.contains_key(id));
        for dragon in &now.dragons {
            let own = self.0.entry(dragon.id).or_insert_with(|| (Anatomy::new(dragon.mass), Jet::default()));
            if own.0.mass != dragon.mass {
                own.0 = Anatomy::new(dragon.mass);
            }
        }
        let jets: Vec<_> = self.0.iter().filter_map(|(id, (_, jet))| Some((*id, around(&jet.drops)?))).collect();
        let targets = if jets.is_empty() {
            Vec::new()
        } else {
            let who = |dragon: &&protocol::Dragon| (dragon.id, &self.0[&dragon.id].0, dragon.pose.clone(), dragon.velocity);
            Target::all(&jets, all.values().map(who).collect())
        };
        let mut alive: Vec<(&protocol::Dragon, &Anatomy, &mut Jet)> = (self.0.iter_mut())
            .map(|(id, (anatomy, jet))| (all[id], &*anatomy, jet))
            .filter(|(dragon, _, jet)| !jet.drops.is_empty() || !jet.hits.is_empty() || dragon.breath != Vec3::ZERO)
            .collect();
        // Each jet only depends on where the dragons are.
        change_together(&mut alive, 4, |(dragon, anatomy, jet)| {
            let mouth = Mouth::new(&dragon.pose, anatomy, dragon.velocity);
            jet.step(fire, land, Others { me: dragon.id, all: &targets }, anatomy, &mouth, dragon.breath);
        });
    }

    pub fn of(&self, id: EntityId) -> &[Drop] {
        self.0.get(&id).map_or(&[], |(_, jet)| &jet.drops)
    }

    /// Whom the fire of a dragon has hit in the last tick.
    pub fn hits(&self, id: EntityId) -> &[Contact] {
        self.0.get(&id).map_or(&[], |(_, jet)| &jet.hits)
    }

    /// The drops of a dragon some seconds before the last snapshot, for pictures in between. The body of
    /// the simulation always has the shape of an adult, so they get a new way from the `lips` that are drawn.
    pub fn shown(&self, fire: &FireBreath, dragon: &protocol::Dragon, before: f32, lips: DVec3) -> Vec<Drop> {
        let Some((anatomy, jet)) = self.0.get(&dragon.id) else { return Vec::new() };
        let mouth = Mouth::new(&dragon.pose, anatomy, dragon.velocity).at;
        let earlier = before / (fire.drop_burns_seconds * anatomy.growth.sqrt());
        let shift = |drop: &Drop| {
            let at = drop.at - (drop.velocity * before).as_dvec3();
            let near = (-at.distance(mouth) / f64::from(12.0 * anatomy.growth)).exp(); // fixed: metres until the drawn jet is where the real one is
            Drop { at: at + (lips - mouth) * near, age: drop.age - earlier, ..*drop }
        };
        jet.drops.iter().map(shift).filter(|drop| drop.age >= 0.0).collect()
    }
}

impl BreathReserve {
    pub fn full() -> Self {
        Self { fuel: 1.0, ran_dry: false, flame: Vec3::ZERO, bends: Vec3::ZERO }
    }

    /// A partially filled reserve only blocks fire if it ran dry first.
    pub fn recharging(&self, fire: &FireBreath) -> bool {
        if self.ran_dry { self.fuel < fire.restarts_at } else { self.fuel <= 0.0 }
    }
}

/// `way`, or the nearest direction that is no more than `most` radians away from `ahead`.
pub(crate) fn within(way: Vec3, ahead: Vec3, most: f32) -> Vec3 {
    if way.angle_between(ahead) <= most { way } else { ahead.rotate_towards(way, most) }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::{Arc, OnceLock};

    use defs::{Definitions, NewDragon};
    use dragon_core::PlayerId;
    use flight::Mind;
    use flight::anatomy::{ADULT, HATCHLING};
    use protocol::{Command, Order, Steer};
    use world::island::Island;
    use world::nature::Nature;
    use world::trunks::Trunks;

    use super::*;
    use crate::{Reflexes, Simulation};

    #[test]
    fn the_jet_stays_near_where_the_head_points() {
        let near = within(Vec3::new(0.1, 0.0, -1.0).normalize(), Vec3::NEG_Z, 0.45);
        assert!((near.x - 0.0995).abs() < 1e-3);
        for way in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(-1.0, 0.3, 0.8).normalize()] {
            let turned = within(way, Vec3::NEG_Z, 0.45);
            assert!((turned.length() - 1.0).abs() < 1e-3, "{turned}");
            assert!((turned.angle_between(Vec3::NEG_Z) - 0.45).abs() < 1e-3, "{turned}");
        }
    }

    fn assets() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
    }

    fn fire() -> FireBreath {
        defs::Definitions::read(&assets().join("data")).unwrap().fire_breath
    }

    fn land() -> Land {
        static LAND: OnceLock<Land> = OnceLock::new();
        let read = || {
            let island = Arc::new(Island::load(&assets().join("island")).expect("make it with `tools island`"));
            let nature = Nature::read(&assets().join("data")).unwrap();
            Land { trunks: Arc::new(Trunks::new(&island, &nature)), island }
        };
        LAND.get_or_init(read).clone()
    }

    /// Most drops never ask for trunks, because all of a group know that none is near. They still have to hit each one.
    #[test]
    fn drops_that_know_what_is_near_fly_as_those_that_always_look() {
        let land = land();
        let (size, slides, dt) = (0.1, 0.9, TICK as f32);
        let (mut trunks, mut ground) = (0, 0);
        for (i, place) in land.island.info.places.iter().cycle().take(600).enumerate() {
            let some = |which: u32| luck(i as u32, which);
            let off = Vec3::new(some(0), 0.0, some(1)) * 150.0;
            let at = (Vec3::from(place.at) + off).as_dvec3();
            let at = at.with_y(land.island.floor(at + DVec3::Y * 900.0).max(0.0) + 2.0 + 2.0 * f64::from(some(2)));
            let place = Place::new(&land.island, &land.trunks, at);
            let way = Vec3::new(some(3), 0.3 * luck(i as u32 + 7000, 0), luck(i as u32 + 7000, 1)) * 30.0;
            let drop = |k: u32| {
                let velocity = way + Vec3::new(luck(k, 0), luck(k, 1), luck(k, 2)) * 3.0;
                Drop { at, velocity, age: 0.0, met: Met::Nobody }
            };
            let mut drops: Vec<Drop> = (0..GROUP as u32).map(drop).collect();
            for _ in 0..60 {
                drops.iter_mut().for_each(|drop| drop.velocity.y -= GRAVITY * dt);
                let ways = || drops.iter().flat_map(|drop| [drop.at, drop.at + (drop.velocity * dt).as_dvec3()]);
                let around = ways().fold([drops[0].at; 2], |[low, high], p| [low.min(p), high.max(p)]);
                let fastest = drops.iter().map(|drop| drop.velocity.length()).fold(0.0, f32::max);
                let near = place.nearby(around, size + reach(fastest, dt));
                for drop in &mut drops {
                    let (mut looks, free) = (*drop, drop.at + (drop.velocity * dt).as_dvec3());
                    looks.fly(&place, None, size, slides, dt);
                    drop.fly(&place, near.as_ref(), size, slides, dt);
                    assert_eq!(*drop, looks, "near {at}");
                    if near.is_some() && drop.at.distance(free) > 1e-6 {
                        let low = drop.at.y < place.below(drop.at).floor + 0.3;
                        *if low { &mut ground } else { &mut trunks } += 1;
                    }
                }
            }
        }
        assert!(ground > 50_000 && trunks > 20, "{ground} on the ground and {trunks} at a trunk say too little");
    }

    const ME: PlayerId = PlayerId(1);

    fn order(command: Command) -> Order {
        Order { player: ME, command }
    }

    /// A dragon that stands or flies somewhere.
    fn simulation(mass: f32, at: DVec3) -> Simulation {
        let data = assets().join("data");
        let mind = Reflexes(Arc::new(Mind::load(data.join("flight.mind")).unwrap()));
        let mut numbers = Definitions::read(&data).unwrap();
        numbers.regions.clear();
        numbers.new_dragon = NewDragon { new_mass: mass, appears_at: "meadow".into() };
        let mut sim = Simulation::new(land(), mind, numbers);
        sim.step(&[order(Command::Join), order(Command::Move(at))]);
        sim
    }

    fn drops(sim: &mut Simulation) -> Vec<Drop> {
        let mut all = sim.world.query::<&Jet>();
        all.single(&sim.world).unwrap().drops.clone()
    }

    fn above(name: &str, high: f64) -> DVec3 {
        let island = land().island;
        let place = island.place(name).unwrap();
        place.with_y(island.floor(place + DVec3::Y * 3.0) + high)
    }

    #[test]
    fn it_breathes_until_the_reserve_is_empty_and_waits_for_more() {
        let mut sim = simulation(ADULT, above("meadow", 4.0));
        let breath = |sim: &mut Simulation, orders: &[Order]| {
            sim.step(orders);
            let dragon = sim.snapshot().of(ME).unwrap().clone();
            (dragon.breath.length(), dragon.fuel)
        };
        assert_eq!(breath(&mut sim, &[]), (0.0, 1.0));
        let lasts = (fire().fuel_seconds * 60.0) as usize;
        let mut on = 0;
        sim.step(&[order(Command::Breathe(true))]);
        while breath(&mut sim, &[]).0 > 0.0 {
            on += 1;
            assert!(on < lasts * 2, "it never runs out");
        }
        assert!(on.abs_diff(lasts) < lasts / 10, "{on} ticks");
        assert!(sim.snapshot().of(ME).unwrap().recharging);
        // It has to wait, although it still wants to.
        let mut wait = 0;
        while breath(&mut sim, &[]).0 == 0.0 {
            wait += 1;
            assert!(wait < 3600, "it never begins again");
        }
        let least = fire().restarts_at * fire().refill_seconds * 60.0;
        assert!(!sim.snapshot().of(ME).unwrap().recharging);
        assert!((wait as f32 - least).abs() < 30.0, "{wait} ticks and not {least}");
        for _ in 0..30 {
            breath(&mut sim, &[order(Command::Breathe(false))]);
        }
        assert_eq!(breath(&mut sim, &[]).0, 0.0);
        for _ in 0..(fire().drop_burns_seconds * 60.0) as usize + 2 {
            sim.step(&[]);
        }
        assert!(drops(&mut sim).is_empty());
    }

    #[test]
    fn drops_fly_ahead_and_stay_out_of_everything_solid() {
        let island = land().island;
        for (name, mass, down) in [("meadow", ADULT, 0.25), ("summit", ADULT, 0.6), ("beach", HATCHLING, 0.3), ("lake", ADULT, 0.4)] {
            let mut sim = simulation(mass, above(name, 4.0));
            let mut reach = 0.0f32;
            for i in 0..400 {
                let turn = i as f32 / 400.0 * std::f32::consts::TAU;
                let aim = Vec3::new(turn.sin(), -down, -turn.cos());
                sim.step(&[order(Command::Steer(Steer { aim, ..Default::default() })), order(Command::Breathe(true))]);
                let mouth = sim.snapshot().of(ME).unwrap().pose.position;
                for drop in drops(&mut sim) {
                    let floor = island.floor(drop.at + DVec3::Y);
                    assert!(drop.at.y > floor - 0.05, "{name}: {} is below {floor}", drop.at);
                    if let Some(level) = island.water(drop.at.x, drop.at.z) {
                        assert!(drop.at.y > f64::from(level) - 0.05, "{name}: {} is under water", drop.at);
                    }
                    reach = reach.max(drop.at.distance(mouth) as f32);
                }
            }
            let size = flight::anatomy::size_of(mass) / flight::anatomy::SCALE;
            assert!(reach > 18.0 * size && reach < 90.0 * size, "{name}: {reach} m");
        }
    }

    #[test]
    fn a_client_finds_the_same_drops_from_snapshots_that_were_bytes() {
        let mut sim = simulation(0.4 * ADULT, above("cliffs", 60.0));
        let mut jets = Jets::default();
        for i in 0..300 {
            let aim = Vec3::new((i as f32 * 0.03).sin(), -0.2, -1.0);
            let steer = Steer { aim, ahead: 1.0, ..Default::default() };
            sim.step(&[order(Command::Steer(steer)), order(Command::Breathe(i % 100 < 70))]);
            let snapshot = protocol::through_bytes(&sim.snapshot()).unwrap();
            jets.follow(&fire(), &land(), &snapshot);
            let id = snapshot.of(ME).unwrap().id;
            assert_eq!(jets.of(id), drops(&mut sim), "tick {i}");
        }
        assert!(jets.0.values().all(|(_, jet)| jet.drops.len() > 50));
    }

    #[test]
    fn a_save_in_the_middle_of_a_breath_continues_exactly() {
        let mut sim = simulation(ADULT, above("meadow", 4.0));
        for _ in 0..50 {
            sim.step(&[order(Command::Breathe(true))]);
        }
        let bytes = sim.save().to_bytes();
        let mut other = simulation(ADULT, above("beach", 4.0));
        other.load(&crate::Save::from_bytes(&bytes).unwrap());
        for _ in 0..30 {
            sim.step(&[]);
            other.step(&[]);
        }
        assert!(!drops(&mut sim).is_empty());
        assert_eq!((sim.snapshot(), drops(&mut sim)), (other.snapshot(), drops(&mut other)));
    }

    #[test]
    fn luck_is_spread_evenly() {
        let all: Vec<f32> = (0..4000).map(|i| luck(i, i % 4)).collect();
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        let wide = all.iter().map(|x| x * x).sum::<f32>() / all.len() as f32;
        assert!(mean.abs() < 0.04 && (wide - 1.0 / 3.0).abs() < 0.03, "{mean} {wide}");
    }
}
