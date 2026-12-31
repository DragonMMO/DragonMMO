//! The simulation: what is true in the world. It needs no window and no graphics card, and it does
//! not know which dragon belongs to whoever is watching.
//!
//! How dragons move is the business of the `flight` crate. This one gives them a place and wishes.

pub mod breath;
mod burn;
pub mod combat;
mod drink;
pub mod fireball;
pub mod grapple;
pub mod hunt;
pub mod minds;
pub mod needs;
mod numbers;
pub mod oil;
mod place;
mod save;
pub mod sheep;
pub mod splash;
pub mod trout;

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::schedule::SingleThreadedExecutor;
use bevy_tasks::{ComputeTaskPool, TaskPoolBuilder};
use dragon_core::glam::{DVec3, Quat, Vec3};
use dragon_core::{EntityId, PlayerId, TICK};
use flight::pilot::{CRUISE, unit};
use flight::{Anatomy, Dragon, Mind, Mode, Poses, Steer, Style};
use looks::{Catalogue, Look};
use protocol::{Command, Order, Snapshot};
use serde::{Deserialize, Serialize};
use world::burns::Burns;
use world::island::Island;
use world::trunks::Trunks;
use world::wind::Weather;

use breath::Breath;
pub use breath::Spray;
use combat::{Fighter, Rules};
use drink::Thirst;
use fireball::Fireballs;
use grapple::Grip;
use hunt::Hunt;
use minds::{Minds, Rival};
use needs::{Diet, Needs};
pub use numbers::Numbers;
use place::Place;
pub use save::{Save, SaveError};
pub use sheep::Flocks;
use sheep::Sheep;
pub use trout::Shoals;
use trout::{Trout, Waters};

/// The numbers in `assets/data/dragon.ron`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Resource)]
pub struct Start {
    /// Kilograms of a new dragon.
    pub mass: f32,
    /// The place of the island where it appears.
    pub place: String,
}

/// What dragons learned about flying, from `assets/data/flight.mind`.
#[derive(Clone, Resource)]
pub struct Reflexes(pub Arc<Mind>);

/// What dragons look like in the air, from `assets/data/poses.ron`.
#[derive(Resource)]
struct Looks(Poses);

/// The land and its trees. They never change, so many simulations can share them.
#[derive(Clone, Resource)]
pub struct Land {
    pub island: Arc<Island>,
    pub trunks: Arc<Trunks>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Resource)]
struct Clock {
    tick: u64,
    hour: f64,
}

#[derive(Resource)]
struct Sky(Weather);

/// What each trait of a dragon means, and what chance makes of them, from `assets/data/looks.ron`.
#[derive(Resource)]
struct Kinds(Catalogue);

/// What chance starts from in this world.
#[derive(Clone, Copy, Resource)]
struct Seed(u64);

/// The next number for something new.
#[derive(Resource)]
struct NextId(u64);

#[derive(Component)]
struct Id(EntityId);

/// Whoever controls it.
#[derive(Component)]
struct Pilot(PlayerId);

#[derive(Component, Default)]
struct Wish(Steer);

#[derive(Component)]
struct Body {
    /// Follows from its mass.
    anatomy: Anatomy,
    dragon: Dragon,
    style: Style,
}

/// What it looks like. That never changes while it lives.
#[derive(Component)]
struct Traits(Look);

pub struct Simulation {
    world: World,
    schedule: Schedule,
}

impl Simulation {
    pub fn new(land: Land, reflexes: Reflexes, numbers: Numbers) -> Self {
        let mut world = World::new();
        world.insert_resource(land);
        world.insert_resource(Clock { tick: 0, hour: numbers.weather.hour.into() });
        world.insert_resource(reflexes);
        world.insert_resource(NextId(1));
        world.insert_resource(Seed(0));
        world.insert_resource(burn::Fire::default());
        world.insert_resource(Fireballs::default());
        world.insert_resource(Waters::default());
        let mut schedule = Schedule::default();
        let lives = (pass_time, scout, needs::live, minds::think, grapple::choose, hunt::choose, drink::choose, combat::aim);
        let moves = (fly, grapple::wrestle, combat::meet, breath::breathe, fireball::hurl, combat::scorch, burn::burn, hunt::roast);
        schedule.add_systems((lives.chain(), moves.chain(), sheep::graze, hunt::grab, sheep::restock, trout::swim).chain());
        let mut simulation = Self { world, schedule };
        simulation.tune(numbers);
        sheep::settle(&mut simulation.world);
        trout::settle(&mut simulation.world);
        simulation
    }

    /// Gives this world its own luck. Dragons of another world look different.
    pub fn seed(&mut self, seed: u64) {
        self.world.insert_resource(Seed(seed));
    }

    /// The look of a new dragon. The same world always gives it the same one, whatever happened before.
    fn chance(&self, id: EntityId, turn: u64) -> Look {
        let seed = self.world.resource::<Seed>().0;
        let own = seed.rotate_left(17) ^ id.0.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ turn.wrapping_mul(0xd6e8_feb8_6659_fd93);
        self.world.resource::<Kinds>().0.any(own)
    }

    /// Keeps it on the thread that calls it, for whoever runs many of them at once. The world is the same.
    pub fn alone(mut self) -> Self {
        self.schedule.set_executor(SingleThreadedExecutor::new());
        // With a single thread in the pool, nothing goes there at all.
        ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(1).build());
        self
    }

    /// Takes changed numbers from the data files.
    pub fn tune(&mut self, numbers: Numbers) {
        let Numbers { weather, poses, start, spray, flocks, shoals, hunting, diet, rules, minds, looks } = numbers;
        self.world.insert_resource(Sky(weather));
        self.world.insert_resource(Looks(poses));
        self.world.insert_resource(start);
        self.world.insert_resource(spray);
        self.world.insert_resource(flocks);
        self.world.insert_resource(shoals);
        self.world.insert_resource(hunting);
        self.world.insert_resource(diet);
        self.world.insert_resource::<Rules>(rules);
        self.world.insert_resource::<Minds>(minds);
        self.world.insert_resource(Kinds(looks));
    }

    /// Follows the orders and goes one tick on.
    pub fn step(&mut self, orders: &[Order]) {
        for order in orders {
            self.follow(order);
        }
        self.schedule.run(&mut self.world);
    }

    fn follow(&mut self, order: &Order) {
        let mut pilots = self.world.query::<(Entity, &Pilot)>();
        let own = pilots.iter(&self.world).find(|(_, pilot)| pilot.0 == order.player).map(|(entity, _)| entity);
        match (&order.command, own) {
            (Command::Join, None) => {
                let start = self.world.resource::<Start>();
                let anatomy = Anatomy::new(start.mass);
                let island = &self.world.resource::<Land>().island;
                let at = island.place(&start.place).unwrap_or(DVec3::Y * 1000.0) + DVec3::Y * 1.5;
                let dragon = put(island, &anatomy, at, island.info.cave.out);
                let (new, _) = self.hatch(anatomy, dragon);
                self.world.entity_mut(new).insert(Pilot(order.player));
            }
            (Command::Leave, Some(own)) => {
                self.world.despawn(own);
            }
            // Nonsense and more than full effort are caught in `Steer::goal`.
            (Command::Steer(steer), Some(own)) => {
                if let Some(mut wish) = self.world.get_mut::<Wish>(own) {
                    wish.0 = *steer;
                }
            }
            (Command::Breathe(wish), Some(own)) => {
                if let Some(mut breath) = self.world.get_mut::<Breath>(own) {
                    breath.wish = *wish;
                }
            }
            (Command::Hunt(wish), Some(own)) => {
                if let Some(mut hunt) = self.world.get_mut::<Hunt>(own) {
                    hunt.press(*wish);
                }
            }
            (Command::Drop, Some(own)) => {
                if let Some(mut hunt) = self.world.get_mut::<Hunt>(own) {
                    hunt.let_go();
                }
            }
            (Command::Bite(wish), Some(own)) => {
                if let Some(mut fighter) = self.world.get_mut::<Fighter>(own) {
                    fighter.press(*wish);
                }
            }
            (Command::Fireball(at), Some(own)) => {
                if let Some(mut fighter) = self.world.get_mut::<Fighter>(own) {
                    fighter.hurl(*at);
                }
            }
            (Command::Snap(way), Some(own)) => {
                if let Some(mut fighter) = self.world.get_mut::<Fighter>(own) {
                    fighter.snap(*way);
                }
            }
            (Command::Duel(mass), Some(own)) => self.duel(own, *mass),
            (Command::Auto(on), Some(own)) => {
                let seed = self.world.get::<Id>(own).map_or(0, |id| id.0.0) + (self.world.resource::<Clock>().tick << 8);
                let mut own = self.world.entity_mut(own);
                if !on {
                    own.remove::<Rival>();
                } else if !own.contains::<Rival>() {
                    own.insert(Rival::new(seed, None, true));
                }
            }
            (Command::Move(to), Some(own)) if to.is_finite() => {
                let island = self.world.resource::<Land>().island.clone();
                if let Some(mut body) = self.world.get_mut::<Body>(own) {
                    body.dragon = put(&island, &body.anatomy, *to, body.dragon.ahead());
                }
            }
            (Command::SetMass(mass), Some(own)) if mass.is_finite() => {
                let island = self.world.resource::<Land>().island.clone();
                if let Some(mut body) = self.world.get_mut::<Body>(own) {
                    let anatomy = Anatomy::new(*mass);
                    let at = body.dragon.position;
                    let up = if island.in_cave(at) { 0.0 } else { (anatomy.stand - body.anatomy.stand).max(0.0) };
                    body.dragon = put(&island, &anatomy, at + DVec3::Y * f64::from(up), body.dragon.ahead());
                    body.anatomy = anatomy;
                }
            }
            (Command::SetStyle(style), Some(own)) => {
                if let Some(mut body) = self.world.get_mut::<Body>(own) {
                    body.style = *style;
                }
            }
            (Command::SetLook(look), Some(own)) => {
                let id = self.world.get::<Id>(own).map_or(EntityId(0), |id| id.0);
                let look = look.unwrap_or_else(|| self.chance(id, self.world.resource::<Clock>().tick + 1));
                self.world.entity_mut(own).insert(Traits(look));
            }
            (Command::SetHour(hour), _) if hour.is_finite() => {
                self.world.resource_mut::<Clock>().hour = f64::from(*hour).rem_euclid(24.0);
            }
            _ => {}
        }
    }

    /// A new dragon with everything that dragons have.
    fn hatch(&mut self, anatomy: Anatomy, dragon: Dragon) -> (Entity, EntityId) {
        let id = &mut self.world.resource_mut::<NextId>().0;
        let new = EntityId(*id);
        *id += 1;
        let body = Body { anatomy, dragon, style: Style::default() };
        let needs = Needs::new(self.world.resource::<Diet>());
        let own = (Breath::default(), Hunt::default(), needs, Thirst::default(), Fighter::default(), Grip::default());
        let traits = Traits(self.chance(new, 0));
        (self.world.spawn((Id(new), Wish::default(), body, traits, own)).id(), new)
    }

    /// Calls an opponent for a dragon, or sends all of them away.
    fn duel(&mut self, own: Entity, mass: Option<f32>) {
        let Some(mass) = mass.filter(|mass| mass.is_finite()) else {
            let minds = self.world.query_filtered::<Entity, (With<Rival>, Without<Pilot>)>().iter(&self.world).collect::<Vec<_>>();
            for entity in minds {
                self.world.despawn(entity);
            }
            return;
        };
        let (Some(body), Some(foe)) = (self.world.get::<Body>(own), self.world.get::<Id>(own).map(|id| id.0)) else { return };
        let look = self.world.get::<Wish>(own).map(|wish| wish.0.aim).filter(|aim| aim.is_finite()).unwrap_or_default();
        let island = self.world.resource::<Land>().island.clone();
        let anatomy = Anatomy::new(mass);
        // It comes from where the player looks, a little higher, so it is easy to see. In front of someone who flies it
        // flies along for a while. If the player is in the cave, it waits in front of that.
        let (from, ahead) = if island.in_cave(body.dragon.position) {
            (island.place("cliffs").unwrap_or(body.dragon.position), island.info.cave.out)
        } else {
            (body.dragon.position, if look.with_y(0.0).length() > 0.05 { look } else { body.dragon.ahead() })
        };
        let ahead = ahead.with_y(0.0).normalize_or(Vec3::NEG_Z);
        let size = anatomy.size.max(body.anatomy.size);
        // Not from behind a mountain, if there is another way.
        let rises = |way: &Vec3| {
            let along = |i: i32| from + (*way * (12.0 * size * i as f32)).as_dvec3();
            (1..=5).map(|i| island.floor(along(i).with_y(4000.0)) - from.y).fold(f64::MIN, f64::max)
        };
        let ways = [0.0, 0.35, -0.35, 0.7, -0.7].map(|turn| Quat::from_rotation_y(turn) * ahead);
        let clear = ways.iter().find(|way| rises(way) < f64::from(6.0 * size)).copied();
        let ahead = clear.unwrap_or(ahead);
        let speed = body.dragon.velocity.with_y(0.0).length();
        let along = body.dragon.mode == Mode::Air && speed > 3.0 * unit(&body.anatomy);
        let at = from + (ahead * (if along { 26.0 } else { 60.0 } * size)).as_dvec3();
        let ground = island.floor(at.with_y(4000.0)).max(island.water(at.x, at.z).map_or(f64::MIN, f64::from));
        let at = at.with_y((from.y + f64::from(6.0 * size)).max(ground + f64::from(9.0 * size)));
        let mut dragon = put(&island, &anatomy, at, if along { ahead } else { -ahead });
        // Slowly towards someone who stands there, so there is time to look at it.
        dragon.velocity *= if along { (speed / (CRUISE * unit(&anatomy))).clamp(0.6, 1.6) } else { 0.7 };
        let (new, id) = self.hatch(anatomy, dragon);
        // Nobody can learn one fight by heart, but the same world always goes on in the same way.
        let seed = id.0 + (self.world.resource::<Clock>().tick << 8);
        self.world.entity_mut(new).insert(Rival::new(seed, Some(foe), false));
    }

    /// What the minds of opponents have in mind, for whoever tunes them.
    pub fn plans(&mut self) -> Vec<(EntityId, minds::Plan)> {
        let mut all: Vec<_> = self.world.query::<(&Id, &Rival)>().iter(&self.world).map(|(id, mind)| (id.0, mind.plan)).collect();
        all.sort_by_key(|(id, _)| *id);
        all
    }

    /// Everything that has burned. Snapshots only say what caught fire just now.
    pub fn burns(&self) -> &Burns {
        &self.world.resource::<burn::Fire>().burns
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let clock = self.world.resource::<Clock>().clone();
        let rules = self.world.resource::<Rules>().clone();
        let least = self.world.resource::<Spray>().least;
        // Whoever is held shows the same as whoever holds it.
        let mut all = self.world.query::<(&Body, &Grip)>();
        let holds: Vec<_> = all.iter(&self.world).filter_map(|(body, grip)| grip.own(&rules, &body.dragon)).collect();
        let mut all = self.world.query::<(&Id, Option<&Pilot>, (&Body, &Traits), &Breath, &Hunt, (&Needs, &Thirst), (&Fighter, &Grip))>();
        let pose = |body: &Body, thirst: &Thirst| {
            let mut pose = body.dragon.pose();
            thirst.drink.show(&mut pose);
            pose
        };
        let mut dragons: Vec<protocol::Dragon> = all
            .iter(&self.world)
            .map(|(id, pilot, (body, traits), breath, hunt, (needs, thirst), (fighter, grip))| protocol::Dragon {
                id: id.0,
                player: pilot.map(|pilot| pilot.0),
                pose: pose(body, thirst),
                velocity: body.dragon.velocity,
                hit: body.dragon.hit,
                touch: body.dragon.touch,
                tumbles: body.dragon.crash.tumbles(),
                paddle: if body.dragon.mode == Mode::Water { body.dragon.legs.phase } else { 0.0 },
                mass: body.anatomy.mass,
                reserve: body.dragon.reserve,
                breath: breath.now,
                fuel: breath.reserve,
                recharging: breath.recharging(least),
                prey: hunt.prey,
                hunts: hunt.hunts,
                pool: thirst.spot,
                drinks: thirst.drinks,
                fed: needs.fed,
                water: needs.water,
                fight: fighter.shown(&rules, body, breath, least, grip.shown(id.0, &holds, &rules, &body.dragon)),
                style: body.style,
                look: traits.0,
            })
            .collect();
        dragons.sort_by_key(|dragon| dragon.id);
        let mut all = self.world.query::<(&Id, &Sheep)>();
        let mut sheep: Vec<protocol::Sheep> = all.iter(&self.world).map(|(id, sheep)| sheep.shown(id.0)).collect();
        sheep.sort_by_key(|sheep| sheep.id);
        let mut all = self.world.query::<(&Id, &Trout)>();
        let mut trout: Vec<protocol::Trout> = all.iter(&self.world).map(|(id, trout)| trout.shown(id.0)).collect();
        trout.sort_by_key(|trout| trout.id);
        let (balls, blasts) = self.world.resource::<Fireballs>().shown();
        let lit = self.world.resource::<burn::Fire>().lit.clone();
        let (tick, hour, time) = (clock.tick, clock.hour as f32, clock.tick as f64 * TICK);
        Snapshot { tick, hour, time, dragons, sheep, trout, balls, blasts, lit }
    }
}

/// Whether the cave has room for a dragon that stands there, from its head to the end of its tail, and
/// a little more to move.
fn fits(island: &Island, anatomy: &Anatomy, floor: DVec3, ahead: Vec3) -> bool {
    [(7.0, 4.5), (0.0, 3.5), (-7.5, 1.5)].into_iter().all(|(far, high)| {
        let p = (ahead * far + Vec3::Y * high) * anatomy.size;
        island.in_cave(floor + p.as_dvec3())
    })
}

/// A dragon at a place: on its feet if there is ground close below, and else in a glide.
fn put(island: &Island, anatomy: &Anatomy, at: DVec3, ahead: Vec3) -> Dragon {
    let ahead = ahead.with_y(0.0).normalize_or(Vec3::NEG_Z);
    let floor = island.floor(at);
    if island.in_cave(at) && !fits(island, anatomy, at.with_y(floor), ahead) {
        // Whoever has outgrown the nest is in the air in front of it.
        let out = island.info.cave.out;
        let outside = island.place("cliffs").unwrap_or(at + out.as_dvec3() * 140.0);
        return put(island, anatomy, outside, out);
    }
    let dry = island.in_cave(at) || island.water(at.x, at.z).is_none_or(|level| f64::from(level) < floor + 0.3);
    if dry && at.y - floor < f64::from(3.0 + anatomy.stand * 2.0) {
        return Dragon::standing(anatomy, at.with_y(floor), ahead);
    }
    let yaw = (-ahead.x).atan2(-ahead.z);
    Dragon::flying(at, ahead * CRUISE * unit(anatomy), Quat::from_rotation_y(yaw))
}

fn pass_time(mut clock: ResMut<Clock>, sky: Res<Sky>) {
    clock.tick += 1;
    let day = f64::from(sky.0.day_minutes.max(0.1)) * 60.0;
    clock.hour = (clock.hour + 24.0 * TICK / day).rem_euclid(24.0);
}

/// Lets the land ahead of dragons load, and lets go of what nobody needs any more. What happens doesn't depend on it.
fn scout(land: Res<Land>, clock: Res<Clock>, all: Query<&Body>) {
    if !clock.tick.is_multiple_of(15) {
        return;
    }
    for body in &all {
        let ahead = body.dragon.position + body.dragon.velocity.as_dvec3() * 2.0;
        land.island.tiles.expect(ahead.x, ahead.z, 220.0);
    }
    land.island.tiles.rest();
}

/// Every dragon does what its muscles, the air and the ground make of its wish.
fn fly(
    (land, clock): (Res<Land>, Res<Clock>),
    (reflexes, looks, diet, rules): (Res<Reflexes>, Res<Looks>, Res<Diet>, Res<Rules>),
    mut all: Query<(&Wish, &Hunt, &Needs, &Fighter, &Grip, &mut Thirst, &mut Body)>,
) {
    all.par_iter_mut().for_each(|(wish, hunt, needs, fighter, grip, mut thirst, mut body)| {
        let Body { anatomy, dragon, style } = &mut *body;
        let place = Place { island: &land.island, trunks: &land.trunks, at: dragon.position, caved: land.island.in_cave(dragon.position) };
        if grip.moved() {
            // Whoever holds somebody moves with that one, and after it.
            return dragon.fights(anatomy, &fighter.intent);
        }
        let mut goal = wish.0.goal(dragon, anatomy);
        grip.bend(&rules, dragon, anatomy, &mut goal);
        dragon.bears(anatomy, grip.weight());
        dragon.hunt(anatomy, &place, hunt.hunts, hunt.aim.as_ref(), &mut goal);
        if thirst.drinks || thirst.drink.busy() {
            let pool = thirst.spot.filter(|_| thirst.drinks);
            dragon.drink(anatomy, &mut thirst.drink, pool, &mut goal);
        }
        dragon.fights(anatomy, &fighter.intent);
        let strength = dragon.reserve;
        match style {
            Style::Poses => dragon.soar(anatomy, &looks.0, &place, &goal),
            Style::Reflexes => {
                // Reflexes decide 30 times a second.
                if dragon.mode == Mode::Air && clock.tick.is_multiple_of(2) {
                    reflexes.0.decide(dragon, anatomy, &goal);
                }
                dragon.step(anatomy, &place, &goal);
            }
        }
        // A hungry one gets its strength back slowly.
        dragon.reserve = strength + (dragon.reserve - strength) * if dragon.reserve > strength { diet.strength(needs.fed) } else { 1.0 };
        keep(&place, anatomy, dragon);
    });
}

/// How far from the middle of the world one can fly, in metres to the east and to the south.
const EDGE: f64 = 8192.0;

/// Nobody leaves the world, not through its edge and not through its ground.
fn keep(place: &Place, anatomy: &Anatomy, dragon: &mut Dragon) {
    let p = &mut dragon.position;
    *p = DVec3::new(p.x.clamp(-EDGE, EDGE), p.y.min(4000.0), p.z.clamp(-EDGE, EDGE));
    let island = place.island;
    if place.caved && !island.in_cave(*p) && f64::from(island.height(p.x, p.z)) > p.y + 0.5 {
        // Its middle went into the wall of the cave.
        *p = place.at;
        dragon.velocity *= 0.3;
    } else if !place.caved && p.y < f64::from(island.height(p.x, p.z)) {
        p.y = f64::from(island.height(p.x, p.z) + anatomy.stand * 0.5);
        dragon.velocity *= 0.5;
    }
}
