//! Everything the client and the simulation say to each other.
//!
//! Commands say what a player wants, and snapshots say what is true. In one program they pass
//! through memory. Later they can cross a network without either side noticing.

pub mod animal;
pub mod combat;
pub mod effects;
pub mod fireball;
pub mod fish;

use std::collections::HashMap;

use defs::FlightFeel;
use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, PlayerId};
use flight::anatomy::{GRAVITY, size_of};
use flight::helm::glides;
pub use flight::{Limb, Mode, Pose, Steer, Style, Touch};
use looks::Look;
use serde::{Deserialize, Serialize};
use world::burns::Lit;

pub use animal::Animal;
pub use combat::Fight;
pub use effects::Effect;
pub use fireball::{Ball, Blast};
pub use fish::Fish;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// Asks for a dragon. It appears at the nest.
    Join,
    Leave,
    /// What it wants to do from now on, until the next one says otherwise.
    Steer(Steer),
    /// Whether it wants to breathe fire from now on.
    Breathe(bool),
    /// From now on a ball of fire for some place grows between the jaws. With no place, the dragon throws it at the last
    /// one. If that is too early, it goes out.
    Fireball(Option<DVec3>),
    /// Whether it wants to catch what it looks at, to eat what it holds, or to drink. One key does all that.
    Hunt(bool),
    /// Lets go of what it holds. The jaws toss it up.
    Drop,
    /// Whether it wants to bite where it looks, again and again as soon as it can.
    Bite(bool),
    /// Whether it wants to use its claws, again and again as soon as it can. On the back of another dragon it rakes that
    /// one with both, and gets away.
    Swipe(bool),
    /// Throws itself aside with one hard beat of its wings.
    Snap(Vec3),
    /// Roars, so that all others hear it.
    Roar,
    /// For testing only: calls an opponent of so many kilograms, or sends all of them away.
    Duel(Option<f32>),
    /// For testing only: whether a mind flies the dragon instead of the player.
    Auto(bool),
    /// For testing only: goes somewhere at once.
    Move(DVec3),
    /// For testing only: changes the hour, from 0 to 24.
    SetHour(f32),
    /// For testing only: grows or shrinks to a mass in kilograms.
    SetMass(f32),
    /// For testing only: what moves it in the air.
    SetStyle(Style),
    /// For testing only: looks like this one, or like any other.
    SetLook(Option<Look>),
}

/// A command and who sent it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub player: PlayerId,
    pub command: Command,
}

/// The state of the world after one tick, as far as clients need it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub tick: u64,
    /// From 0 to 24.
    pub hour: f32,
    /// Seconds since the world began. Clouds, waves and grass move with it.
    pub time: f64,
    pub dragons: Vec<Dragon>,
    pub animals: Vec<Animal>,
    pub fish: Vec<Fish>,
    /// The balls of fire in the air, and those that burst in this tick.
    pub balls: Vec<Ball>,
    pub blasts: Vec<Blast>,
    /// What caught fire in this tick. Whoever follows all snapshots with [`world::burns::Burns`] knows
    /// what burned.
    pub lit: Lit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dragon {
    pub id: EntityId,
    /// Nobody controls it if there is none.
    pub player: Option<PlayerId>,
    pub pose: Pose,
    pub velocity: Vec3,
    /// Speed into the hardest contact this tick, in metres per second.
    pub hit: f32,
    /// Where that is, or what it slides along.
    pub touch: Touch,
    /// It has no hold of itself after a crash.
    pub tumbles: bool,
    /// Phase of the paddling feet, in turns. Zero outside the water.
    pub paddle: f32,
    /// Kilograms.
    pub mass: f32,
    /// What is left of the strength for bursts, from 0 to 1.
    pub reserve: f32,
    /// Where it breathes fire. The length says how hard, from 0 to 1.
    pub breath: Vec3,
    /// What is left to breathe, from 0 to 1.
    pub fuel: f32,
    /// The fire reserve ran out and has not reached its restart threshold yet.
    pub recharging: bool,
    /// What it goes for, or could go for now.
    pub prey: Option<EntityId>,
    /// Whether it goes for that on foot, or its claws are open for it in the air.
    pub hunts: bool,
    /// The place on the water where it could drink, and whether it is on that.
    pub pool: Option<DVec3>,
    pub drinks: bool,
    /// How full its belly is, from 0 to 1.
    pub fed: f32,
    /// Hydration, from empty to full.
    pub water: f32,
    pub fight: Fight,
    /// What is on it for a while.
    pub effects: Vec<Effect>,
    /// What moves it in the air.
    pub style: Style,
    /// What it looks like, in all its traits.
    pub look: Look,
}

impl Dragon {
    /// What to ask for while nobody steers it: it brakes instead of gliding off, and then it stays in the air there.
    pub fn waits(&self, feel: &FlightFeel, aim: Vec3) -> Steer {
        let unit = (GRAVITY * size_of(self.mass)).sqrt();
        let flies = self.style == Style::Poses && self.pose.mode == Mode::Air && glides(feel, self.velocity, self.pose.ahead(), unit);
        Steer { aim, ahead: -f32::from(flies), ..Default::default() }
    }

    /// Where its lips touch the water, if it drinks.
    pub fn wet(&self, anatomy: &flight::Anatomy) -> Option<DVec3> {
        let level = self.pool.filter(|_| self.drinks)?.y;
        let lips = self.pose.position + self.pose.lips(anatomy).as_dvec3();
        (lips.y < level + 0.02 * f64::from(anatomy.size)).then(|| lips.with_y(level))
    }

    /// A change of age or a jump farther than it can fly in a tick resets motion and sound.
    pub fn jumped_from(&self, old: &Self) -> bool {
        self.mass != old.mass || self.pose.position.distance_squared(old.pose.position) > 400.0
    }
}

impl Snapshot {
    pub fn of(&self, player: PlayerId) -> Option<&Dragon> {
        self.dragons.iter().find(|dragon| dragon.player == Some(player))
    }

    /// The world between this snapshot and a later one. `t` runs from 0 to 1.
    pub fn blend(&self, later: &Self, t: f64) -> Self {
        let dragons = later.dragons.iter().map(|now| {
            let Some(old) = self.dragons.iter().find(|old| old.id == now.id) else {
                return now.clone();
            };
            // Something that jumps farther than it can fly was moved, so don't show the way.
            if now.jumped_from(old) {
                return now.clone();
            }
            Dragon { pose: old.pose.blend(&now.pose, t), velocity: old.velocity.lerp(now.velocity, t as f32), ..now.clone() }
        });
        let old = by_id(&self.animals, |animal| animal.id);
        let animals = later.animals.iter().map(|now| old.get(&now.id).map_or_else(|| now.clone(), |old| old.blend(now, t)));
        let old = by_id(&self.fish, |fish| fish.id);
        let fish = later.fish.iter().map(|now| old.get(&now.id).map_or_else(|| now.clone(), |old| old.blend(now, t)));
        let balls = self.balls.iter().filter_map(|old| {
            let now = later.balls.iter().find(|now| now.id == old.id).map(|now| old.blend(now, t));
            now.or_else(|| later.blasts.iter().find(|blast| blast.ball == old.id).map(|blast| old.ends(blast, t)))
        });
        // A new one is still between the jaws, and moves with them.
        let new = later.balls.iter().filter(|now| self.balls.iter().all(|old| old.id != now.id)).map(|now| {
            let velocity = later.dragons.iter().find(|dragon| dragon.id == now.by).map_or(Vec3::ZERO, |dragon| dragon.velocity);
            let left = (later.time - self.time) * (1.0 - t);
            Ball { at: now.at - velocity.as_dvec3() * left, ..now.clone() }
        });
        // Midnight lies between 24 and 0.
        let ahead = (later.hour - self.hour + 36.0).rem_euclid(24.0) - 12.0;
        let hour = if ahead.abs() < 0.5 { (self.hour + ahead * t as f32).rem_euclid(24.0) } else { later.hour };
        Self {
            tick: later.tick,
            hour,
            time: self.time + (later.time - self.time) * t,
            dragons: dragons.collect(),
            animals: animals.collect(),
            fish: fish.collect(),
            balls: balls.chain(new).collect(),
            blasts: Vec::new(),
            lit: Lit::default(),
        }
    }
}

/// To find each of many again, without a look at all others.
fn by_id<T>(all: &[T], id: impl Fn(&T) -> EntityId) -> HashMap<EntityId, &T> {
    all.iter().map(|one| (id(one), one)).collect()
}

/// Turns a message into bytes and back, which proves that a network could carry it.
pub fn through_bytes<T: Serialize + serde::de::DeserializeOwned>(message: &T) -> Result<T, postcard::Error> {
    postcard::from_bytes(&postcard::to_stdvec(message)?)
}

#[cfg(test)]
mod tests {
    use dragon_core::glam::Quat;

    use super::*;

    fn ball(x: f64) -> Ball {
        Ball { id: EntityId(10), by: EntityId(7), at: DVec3::X * x, velocity: Vec3::X * 60.0, size: 1.0, age: 0.2 }
    }

    fn blast(x: f64) -> Blast {
        let Ball { id, by, at, velocity, size, .. } = ball(x);
        Blast { ball: id, by, at, out: Vec3::Y, velocity, size, on: fireball::Struck::Dragon(EntityId(4)) }
    }

    fn snapshot(tick: u64, x: f64, hour: f32) -> Snapshot {
        Snapshot {
            tick,
            hour,
            time: tick as f64,
            dragons: vec![Dragon {
                id: EntityId(7),
                player: Some(PlayerId(1)),
                pose: flight::Dragon::flying(DVec3::new(x, 2.0, 3.0), Vec3::X, Quat::IDENTITY).pose(),
                velocity: Vec3::X,
                hit: 0.0,
                touch: Touch::default(),
                tumbles: false,
                paddle: 0.0,
                mass: 5.0,
                reserve: 1.0,
                breath: Vec3::ZERO,
                fuel: 1.0,
                recharging: false,
                prey: None,
                hunts: false,
                pool: None,
                drinks: false,
                fed: 1.0,
                water: 1.0,
                fight: Fight::default(),
                effects: Vec::new(),
                style: Style::Poses,
                look: Look::default(),
            }],
            animals: vec![Animal {
                id: EntityId(8),
                creature: 0,
                form: defs::FormName::Female,
                position: DVec3::new(x, 2.0, 4.0),
                yaw: if tick == 1 { 0.1 } else { 6.2 },
                pace: 1.0,
                doing: animal::Doing::Walk,
                gaze: Vec3::ZERO,
                loose: None,
                toasted: 0.0,
            }],
            fish: vec![Fish {
                fish: 0,
                id: EntityId(9),
                length: 0.4,
                position: DVec3::new(x, 1.0, 4.0),
                yaw: if tick == 1 { 0.1 } else { 6.2 },
                pitch: 0.0,
                pace: 0.5,
                doing: fish::Doing::Cruise,
                deep: 1.0,
            }],
            balls: if tick == 3 { Vec::new() } else { vec![ball(x)] },
            blasts: if tick == 3 { vec![blast(x)] } else { Vec::new() },
            lit: Lit { land: vec![(world::burns::Square(99), 5)], trees: Vec::new() },
        }
    }

    #[test]
    fn messages_survive_as_bytes() {
        let sent = snapshot(3, 1e5 + 0.001, 12.0);
        assert_eq!(through_bytes(&sent).unwrap(), sent);
        let order = Order { player: PlayerId(2), command: Command::Steer(Steer { aim: Vec3::Y, burst: true, ..Default::default() }) };
        assert_eq!(through_bytes(&order).unwrap(), order);
    }

    #[test]
    fn blending_goes_halfway_and_over_midnight() {
        let between = snapshot(1, 0.0, 23.9).blend(&snapshot(2, 1.0, 0.1), 0.5);
        assert_eq!(between.dragons[0].pose.position.x, 0.5);
        assert_eq!(between.animals[0].position.x, 0.5);
        for yaw in [between.animals[0].yaw, between.fish[0].yaw] {
            assert!(yaw.abs() < 0.1, "it turned the long way, to {yaw}");
        }
        assert!(between.hour < 0.01 || between.hour > 23.99, "{}", between.hour);
        assert_eq!(between.balls[0].at.x, 0.5);
        // A ball flies on to where it bursts.
        let last = snapshot(2, 1.0, 1.0).blend(&snapshot(3, 2.0, 1.0), 0.5);
        assert_eq!((last.balls.len(), last.balls[0].at.x), (1, 1.5));
        // A new one is there as soon as it has left the jaws.
        let first = snapshot(3, 1.0, 1.0).blend(&snapshot(4, 1.0, 1.0), 0.5);
        assert_eq!(first.balls.len(), 1);
        // A jump is not shown as a flight.
        let jump = snapshot(1, 0.0, 1.0).blend(&snapshot(2, 900.0, 1.0), 0.5);
        assert_eq!((jump.dragons[0].pose.position.x, jump.animals[0].position.x, jump.fish[0].position.x), (900.0, 900.0, 900.0));
    }
}
