//! How a dragon throws a ball of fire: its head draws back and stays there while the fire grows between the jaws. When
//! its player lets go, it darts forward and throws. If that is too early, the fire goes out.
//!
//! What that ball does afterwards is the business of the simulation. Times are in the pace of the dragon and lengths
//! in its sizes, as in [`crate::strike`].

use dragon_core::glam::{Vec3, Vec3A};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{Anatomy, CHEST, NECK};
use crate::dragon::{Dragon, Mode};
use crate::grasp::arrive;
use crate::strike::REACHES;
use crate::tree::Places;

/// How much of the way forward is left when the ball leaves. The ontology never makes that way shorter.
const LEAVES: f32 = 0.12; // fixed: the head is the fastest there
const RESTS: f32 = 1.0;
/// How far in front of where the neck begins the head waits for a small ball and for a full one, how far above that, and
/// how far it darts, as a share of how far it reaches.
const COILS: [f32; 2] = [1.85, 1.60]; // fixed: follows from the neck of the model
const RAISES: f32 = 0.80; // fixed: follows from the neck of the model
const DARTS: f32 = 0.95; // fixed: follows from the neck of the model

/// How long after its player lets go the ball leaves, once the head is all the way back. `throws` is how long the way
/// forward takes, and both are in the pace of the dragon.
pub fn late(throws: f32) -> f32 {
    throws - LEAVES
}

/// What a dragon that wants to throw one needs to know.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Throw {
    /// Where to.
    pub way: Vec3,
    /// Seconds until the ball is as large as it gets, and the share of that from which on it can be thrown.
    pub charges: f32,
    pub least: f32,
    /// Seconds from when one leaves to when the next one can begin.
    pub again: f32,
    /// How long the head takes at least to draw back, and how long the way forward takes, in its pace.
    pub winds: f32,
    pub throws: f32,
    /// Seconds that a full ball takes to go out.
    pub fades: f32,
    /// How far it can throw to the side of where its body points, in radians.
    pub aside: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum State {
    #[default]
    Rests,
    /// The head is drawn back since so many seconds.
    Winds(f32),
    /// It is all the way out in so many seconds. The second one says whether the ball has left.
    Throws(f32, bool),
    /// It goes back for so many seconds.
    Returns(f32),
}

/// What a dragon remembers of its throw from tick to tick.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hurl {
    state: State,
    /// Seconds until the next one.
    waits: f32,
    /// What its player wanted last.
    wish: Throw,
    way: Vec3,
    /// How much fire is between the jaws, from 0 to 1.
    charge: f32,
    /// Where the head goes, as the chest sees it, and how fast it gets there.
    to: Vec3,
    with: Vec3,
    /// The ball that left in this tick, from 0 to 1.
    looses: Option<f32>,
}

impl Hurl {
    /// Whether a ball grows between its jaws.
    pub fn holds(&self) -> bool {
        matches!(self.state, State::Winds(_) | State::Throws(_, false))
    }

    /// Whether the head has something to do with a throw.
    pub(crate) fn busy(&self) -> bool {
        self.state != State::Rests && !matches!(self.state, State::Returns(_))
    }

    /// How full the ball was that left in this tick, from 0 to 1, if one did.
    pub fn looses(&self) -> Option<f32> {
        self.looses
    }

    /// Whether more fire flows into the ball.
    pub fn fills(&self) -> bool {
        matches!(self.state, State::Winds(_)) && self.charge < 1.0
    }

    /// How much fire is between its jaws, from 0 to 1. That is also so for a moment while it goes out.
    pub fn grown(&self) -> f32 {
        self.charge
    }

    /// The fire goes out, and nothing is thrown.
    pub fn drops(&mut self, anatomy: &Anatomy) {
        if self.holds() {
            self.state = State::Returns(RESTS * anatomy.pace);
        }
    }

    /// Where it throws.
    pub fn way(&self) -> Vec3 {
        self.way
    }

    /// Seconds until the next one.
    pub fn waits(&self) -> f32 {
        self.waits
    }

    /// How far it is with getting ready for the next one, from 0 to 1, if there are `again` seconds between them.
    // fixed: so that nothing divides by zero
    pub fn ready(&self, again: f32) -> f32 {
        1.0 - (self.waits / again.max(0.01)).clamp(0.0, 1.0)
    }

    /// How its jaws speed up, seen from the chest. `rest` is where they would be without it.
    // fixed: springs that move the head without a jolt
    pub(crate) fn jaws(&self, anatomy: &Anatomy, at: Vec3, speed: Vec3, rest: Vec3) -> Option<Vec3> {
        let pace = anatomy.pace;
        let follow = |to: Vec3, quick: f32, calm: f32| (to - at) * (quick / pace).powi(2) - speed * (2.0 * calm * quick / pace);
        match self.state {
            State::Rests => None,
            State::Winds(_) => Some(follow(self.to, 8.5, 0.85)),
            State::Throws(left, _) if left > 0.0 => Some(arrive(at, speed, self.to, self.with, left)),
            State::Throws(..) => Some(-speed * (6.0 / pace)),
            State::Returns(left) if left > 0.3 * pace => Some(follow(rest, lerp(4.0, 2.0, left / (RESTS * pace)), 1.0)),
            State::Returns(_) => None,
        }
    }

    /// How far the mouth is open for it, and how quickly it gets there.
    // fixed: how wide the jaws of the model open around a ball
    pub(crate) fn gape(&self, anatomy: &Anatomy) -> Option<(f32, f32)> {
        match self.state {
            // Wider as the ball grows.
            State::Winds(_) => Some((lerp(0.30, 0.80, smoothstep(0.0, 0.9, self.charge)), 9.0)),
            State::Throws(..) => Some((1.0, 14.0)),
            State::Returns(left) if left > 0.6 * RESTS * anatomy.pace => Some((0.45, 5.0)),
            _ => None,
        }
    }
}

impl Dragon {
    /// Turns the wish to throw a ball of fire into the next step of that. It grows while there is one, and flies as soon
    /// as there is none any more. `free` says whether the jaws have nothing else to do.
    // fixed: how the head comes to rest after a throw, and how fast it goes through the place where the ball leaves
    pub(crate) fn hurls(&mut self, anatomy: &Anatomy, places: &Places, wish: Option<Throw>, free: bool) {
        let (dt, pace, size) = (TICK as f32, anatomy.pace, anatomy.size);
        let (ahead, wet) = (self.ahead(), self.mode == Mode::Water);
        let hurl = &mut self.fight.hurl;
        hurl.waits = (hurl.waits - dt).max(0.0);
        hurl.looses = None;
        hurl.wish = wish.unwrap_or(hurl.wish);
        if let Some(way) = wish.and_then(|wish| wish.way.try_normalize()).filter(|_| hurl.holds() || free) {
            let off = way.angle_between(ahead);
            hurl.way = if off > hurl.wish.aside { ahead.rotate_towards(way, hurl.wish.aside) } else { way };
        }
        hurl.state = match hurl.state {
            _ if !free => State::Rests,
            State::Rests | State::Returns(_) if hurl.waits <= 0.0 && wish.is_some() => State::Winds(0.0),
            State::Rests => State::Rests,
            // Too little of it doesn't hold together.
            State::Winds(_) if wish.is_none() && hurl.charge < hurl.wish.least => State::Returns(RESTS * pace),
            State::Winds(since) if wish.is_some() || since < hurl.wish.winds * pace => State::Winds(since + dt),
            State::Winds(_) => State::Throws(hurl.wish.throws * pace, false),
            State::Throws(left, false) if left <= LEAVES * pace => {
                (hurl.looses, hurl.waits) = (Some(hurl.charge), hurl.wish.again);
                hurl.charge = 0.0;
                State::Throws(left - dt, true)
            }
            State::Throws(left, _) if left <= -0.10 * pace => State::Returns(RESTS * pace),
            State::Throws(left, gone) => State::Throws(left - dt, gone),
            State::Returns(left) if left <= 0.0 => State::Rests,
            State::Returns(left) => State::Returns(left - dt),
        };
        if hurl.fills() && wish.is_some() {
            hurl.charge = (hurl.charge + dt / hurl.wish.charges.max(dt)).min(1.0);
        } else if !hurl.holds() {
            hurl.charge = (hurl.charge - dt / hurl.wish.fades.max(dt)).max(0.0);
        }
        if wet {
            hurl.charge = 0.0;
        }
        let (state, way, charge, throws) = (hurl.state, Vec3A::from(hurl.way), hurl.charge, hurl.wish.throws);
        let chest = places.turn[CHEST];
        let seen = |p: Vec3A| Vec3::from(chest.transpose() * (p - places.at[CHEST]));
        let (to, with) = match state {
            State::Winds(_) => {
                let up = (chest.y_axis - way * chest.y_axis.dot(way)).normalize_or_zero();
                (way * (lerp(COILS[0], COILS[1], charge) * size) + up * (RAISES * size), Vec3A::ZERO)
            }
            State::Throws(left, _) if left > 0.0 => (way * (DARTS * REACHES * size), way * (2.2 * size / (throws * pace))),
            _ => return,
        };
        let to = self.within(anatomy, places, seen(places.at[NECK] + to)).0;
        (self.fight.hurl.to, self.fight.hurl.with) = (to, Vec3::from(chest.transpose() * with));
    }
}
