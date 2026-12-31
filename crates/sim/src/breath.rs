//! Breath: a dragon sprays two liquids that burn as soon as they meet. The drops fly, fall, and slide
//! over what they hit, until they have burned up. On other dragons most of them stay, see [`crate::splash`].
//!
//! Snapshots only say how hard and where to a dragon breathes. Whoever wants the drops, such as a client
//! that draws them, lets a [`Jet`] follow the snapshots, and gets the same ones as the simulation.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, TICK, smoothstep};
use flight::anatomy::{GRAVITY, MOUTH, ROOT, SKULL};
use flight::{Anatomy, Around, Pose};
use protocol::Snapshot;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::combat::Rules;
use crate::place::Place;
use crate::splash::{Contact, Met, Others, Target, around, carried, hits};
use crate::{Body, Hunt, Id, Land, Wish};

/// Drops that leave the mouth in a tick.
const DROPS: u32 = 2;
/// Seconds until the jet has its full strength, or none.
const EASE: f32 = 0.24;
/// Below this strength, the dragon only opens or shuts its mouth.
pub const OPEN: f32 = 0.5;

/// The numbers in `assets/data/breath.ron`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Resource)]
#[serde(deny_unknown_fields)]
pub struct Spray {
    pub speed: f32,
    pub drag: f32,
    pub spread: f32,
    pub burns: f32,
    pub slides: f32,
    pub cone: f32,
    pub lasts: f32,
    pub refills: f32,
    pub least: f32,
    pub creeps: f32,
    pub kindles: f32,
}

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
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Jet {
    pub drops: Vec<Drop>,
    /// How many there were so far. Their small differences follow from it.
    count: u32,
    /// Whom it has hit in this tick.
    #[serde(skip)]
    pub hits: Vec<Contact>,
}

impl Spray {
    /// The way to breathe that hits something that moves, and the share of their time that the drops need to
    /// get there.
    fn meets(&self, anatomy: &Anatomy, mouth: &Mouth, at: DVec3, velocity: Vec3) -> (Vec3, f32) {
        let pace = anatomy.growth.sqrt();
        let (fast, drag) = (self.speed * pace, self.drag / pace);
        let to = (at - mouth.at).as_vec3();
        let longest = self.burns * pace;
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
}

/// A number from -1 to 1 that always belongs to the same drop.
fn luck(count: u32, which: u32) -> f32 {
    let mut x = count.wrapping_mul(4).wrapping_add(which).wrapping_mul(0x9e37_79b9);
    x = (x ^ x >> 15).wrapping_mul(0x85eb_ca6b);
    x = (x ^ x >> 13).wrapping_mul(0xc2b2_ae35);
    (x ^ x >> 16) as f32 / u32::MAX as f32 * 2.0 - 1.0
}

impl Jet {
    /// Goes one tick on. The length of `breath` says how hard the dragon breathes, from 0 to 1.
    pub fn step(&mut self, spray: &Spray, land: &Land, others: Others, anatomy: &Anatomy, mouth: &Mouth, breath: Vec3) {
        self.hits.clear();
        if self.drops.is_empty() && breath == Vec3::ZERO {
            return;
        }
        let dt = TICK as f32;
        // Everything about a smaller dragon is as fast as things fall next to it.
        let pace = anatomy.growth.sqrt();
        let caved = land.island.in_cave(mouth.at);
        let place = Place { island: &land.island, trunks: &land.trunks, at: mouth.at, caved };
        let slows = (-spray.drag / pace * dt).exp();
        // Twice in a tick, so half of it each time.
        let slides = (-spray.slides / pace * dt).exp().sqrt();
        let near = others.near(&self.drops);
        for (i, drop) in self.drops.iter_mut().enumerate() {
            drop.age += dt / (spray.burns * pace);
            if drop.clings() {
                if !carried(drop, &near) {
                    drop.age = 1.0;
                }
                continue;
            }
            let from = drop.at;
            drop.velocity.y -= GRAVITY * dt;
            drop.velocity *= slows;
            drop.fly(&place, 0.17 * anatomy.size, slides, dt);
            if !near.is_empty() {
                let lucky = 0.5 + 0.5 * luck(self.count.wrapping_add(i as u32), 1);
                // Around older drops there is more fire.
                let room = (0.12 + 0.6 * drop.age) * anatomy.size;
                self.hits.extend(hits(drop, from, &near, room, lucky));
            }
        }
        self.drops.retain(|drop| drop.age < 1.0);

        let strength = breath.length();
        if strength < OPEN {
            return;
        }
        let ahead = breath / strength;
        for i in 0..DROPS {
            let part = (i as f32 + 0.5) / DROPS as f32;
            let off = Vec3::new(luck(self.count, 0), luck(self.count, 1), luck(self.count, 2)) * spray.spread;
            // It comes in gushes.
            let gush = 1.0 + 0.07 * luck(self.count / 7, 3) + 0.06 * luck(self.count, 3);
            let fast = spray.speed * pace * gush * (0.45 + 0.55 * strength);
            let velocity = (ahead + off).normalize_or(ahead) * fast + mouth.velocity;
            let at = mouth.at + ((velocity - mouth.velocity) * dt * part).as_dvec3();
            self.drops.push(Drop { at, velocity, age: dt * part / (spray.burns * pace), met: Met::Nobody });
            self.count = self.count.wrapping_add(1);
        }
    }
}

impl Drop {
    /// Moves it, and keeps it out of everything solid. `room` is how far it stays away, and `slides` the
    /// share of its speed that it keeps while it touches something.
    fn fly(&mut self, place: &Place, room: f32, slides: f32, dt: f32) {
        // Half a step at a time, or it would fly through thin trunks.
        for _ in 0..2 {
            self.at += (self.velocity * dt * 0.5).as_dvec3();
            if let Some((far, out)) = place.wall(self.at)
                && far < room
            {
                self.touch((out * (room - far)).as_dvec3(), out, slides);
            }
            let (floor, water) = place.floor_and_water(self.at);
            let water = water.unwrap_or(f64::MIN);
            let floor = floor.max(water) + f64::from(room);
            if self.at.y < floor {
                let up = if water + f64::from(room) >= floor { Vec3::Y } else { place.floor(self.at).up };
                self.touch(DVec3::Y * (floor - self.at.y), up, slides);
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
    pub fn follow(&mut self, spray: &Spray, land: &Land, now: &Snapshot) {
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
        alive.par_iter_mut().with_min_len(4).for_each(|(dragon, anatomy, jet)| {
            let mouth = Mouth::new(&dragon.pose, anatomy, dragon.velocity);
            jet.step(spray, land, Others { me: dragon.id, all: &targets }, anatomy, &mouth, dragon.breath);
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
    pub fn shown(&self, spray: &Spray, dragon: &protocol::Dragon, before: f32, lips: DVec3) -> Vec<Drop> {
        let Some((anatomy, jet)) = self.0.get(&dragon.id) else { return Vec::new() };
        let mouth = Mouth::new(&dragon.pose, anatomy, dragon.velocity).at;
        let earlier = before / (spray.burns * anatomy.growth.sqrt());
        let shift = |drop: &Drop| {
            let at = drop.at - (drop.velocity * before).as_dvec3();
            let near = (-at.distance(mouth) / f64::from(12.0 * anatomy.growth)).exp();
            Drop { at: at + (lips - mouth) * near, age: drop.age - earlier, ..*drop }
        };
        jet.drops.iter().map(shift).filter(|drop| drop.age >= 0.0).collect()
    }
}

/// What a dragon has left to breathe, and what it does with it.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Breath {
    /// Whether it wants to.
    pub wish: bool,
    /// What is left, from 0 to 1.
    pub reserve: f32,
    /// It ran out, and has to wait for some more.
    pub empty: bool,
    /// Where it breathes, and how hard. See [`protocol::Dragon::breath`].
    pub now: Vec3,
    /// How far it turns towards what the player looks at.
    bends: Vec3,
    pub jet: Jet,
}

impl Breath {
    /// A partially filled reserve only blocks fire if it ran dry first.
    pub(crate) fn recharging(&self, least: f32) -> bool {
        if self.empty { self.reserve < least } else { self.reserve <= 0.0 }
    }
}

impl Default for Breath {
    fn default() -> Self {
        Self { wish: false, reserve: 1.0, empty: false, now: Vec3::ZERO, bends: Vec3::ZERO, jet: Jet::default() }
    }
}

/// `way`, or the nearest direction that is no more than `most` radians away from `ahead`.
fn within(way: Vec3, ahead: Vec3, most: f32) -> Vec3 {
    if way.angle_between(ahead) <= most { way } else { ahead.rotate_towards(way, most) }
}

/// Dragons breathe, and their drops fly on.
pub(crate) fn breathe(land: Res<Land>, (spray, rules): (Res<Spray>, Res<Rules>), mut all: Query<(&Id, &Wish, &Body, &Hunt, &mut Breath)>) {
    let jets: Vec<_> = all.iter().filter_map(|(id, .., breath)| Some((id.0, around(&breath.jet.drops)?))).collect();
    let targets = if jets.is_empty() {
        Vec::new()
    } else {
        let bodies = all.iter().map(|(id, _, body, ..)| (id.0, &body.anatomy, body.dragon.pose(), body.dragon.velocity));
        Target::all(&jets, bodies.collect())
    };
    all.par_iter_mut().for_each(|(id, wish, body, hunt, mut breath)| {
        let breath = &mut *breath;
        let dt = TICK as f32;
        let mouth = Mouth::new(&body.dragon.pose(), &body.anatomy, body.dragon.velocity);
        // Nobody spits fire under water.
        let island = &land.island;
        let dry = island.in_cave(mouth.at) || island.water(mouth.at.x, mouth.at.z).is_none_or(|level| mouth.at.y > f64::from(level));
        breath.empty = breath.recharging(spray.least);
        // A ball of fire grows between its jaws.
        let busy = body.dragon.fight.hurl.holds();
        let wants = breath.wish && dry && !breath.empty && !busy;

        let pace = body.anatomy.growth.sqrt();
        let step = dt / (EASE * pace);
        let strength = (breath.now.length() + if wants { step } else { -step }).clamp(0.0, 1.0);
        let ball = &rules.fireball;
        let change = match busy {
            // It flows into that, and a full one burns some of it all the time.
            true if body.dragon.fight.hurl.fills() => -ball.costs / ball.charges.max(dt),
            true => -ball.feeds,
            false if wants => -strength / spray.lasts,
            false => 1.0 / spray.refills,
        };
        breath.reserve = (breath.reserve + change * dt / pace).clamp(0.0, 1.0);
        let aim = if wish.0.aim.is_finite() { wish.0.aim.normalize_or(mouth.ahead) } else { mouth.ahead };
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
        breath.jet.step(&spray, &land, Others { me: id.0, all: &targets }, &body.anatomy, &mouth, breath.now);
    });
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::{Arc, OnceLock};

    use dragon_core::PlayerId;
    use flight::Mind;
    use flight::anatomy::{ADULT, HATCHLING};
    use protocol::{Command, Order, Steer};
    use world::island::Island;
    use world::nature::Nature;
    use world::trunks::Trunks;

    use super::*;
    use crate::{Numbers, Reflexes, Simulation, Start};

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

    fn spray() -> Spray {
        world::read_text(assets().join("data/breath.ron")).unwrap()
    }

    fn land() -> Land {
        static LAND: OnceLock<Land> = OnceLock::new();
        let read = || {
            let island = Arc::new(Island::load(&assets().join("island")).expect("make it with `tools island`"));
            let nature: Nature = world::read_text(assets().join("data/nature.ron")).unwrap();
            Land { trunks: Arc::new(Trunks::new(&island, &nature)), island }
        };
        LAND.get_or_init(read).clone()
    }

    const ME: PlayerId = PlayerId(1);

    fn order(command: Command) -> Order {
        Order { player: ME, command }
    }

    /// A dragon that stands or flies somewhere.
    fn simulation(mass: f32, at: DVec3) -> Simulation {
        let data = assets().join("data");
        let mind = Reflexes(Arc::new(Mind::load(data.join("flight.mind")).unwrap()));
        let start = Start { mass, place: "meadow".into() };
        let numbers = Numbers { start, flocks: Default::default(), ..Numbers::read(&data).unwrap() };
        let mut sim = Simulation::new(land(), mind, numbers);
        sim.step(&[order(Command::Join), order(Command::Move(at))]);
        sim
    }

    fn drops(sim: &mut Simulation) -> Vec<Drop> {
        let mut all = sim.world.query::<&Breath>();
        all.single(&sim.world).unwrap().jet.drops.clone()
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
        let lasts = (spray().lasts * 60.0) as usize;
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
        let least = spray().least * spray().refills * 60.0;
        assert!(!sim.snapshot().of(ME).unwrap().recharging);
        assert!((wait as f32 - least).abs() < 30.0, "{wait} ticks and not {least}");
        for _ in 0..30 {
            breath(&mut sim, &[order(Command::Breathe(false))]);
        }
        assert_eq!(breath(&mut sim, &[]).0, 0.0);
        for _ in 0..(spray().burns * 60.0) as usize + 2 {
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
            jets.follow(&spray(), &land(), &snapshot);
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
