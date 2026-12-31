//! How a dragon throws a ball of fire: its head draws back while the fire grows between the jaws, then it darts
//! forward and lets go.
//!
//! What that ball does afterwards is the business of the simulation. Times are in the pace of the dragon and lengths
//! in its sizes, as in [`crate::strike`].

use dragon_core::glam::{Vec3, Vec3A};
use dragon_core::{TICK, lerp, smoothstep};
use serde::{Deserialize, Serialize};

use crate::anatomy::{Anatomy, CHEST, NECK};
use crate::dragon::Dragon;
use crate::grasp::arrive;
use crate::strike::REACHES;
use crate::tree::Places;

/// How long the head draws back, how long the way forward takes, and how much of that is left when the ball leaves.
const WINDS: f32 = 0.62;
const THROWS: f32 = 0.30;
const LEAVES: f32 = 0.12;
const RESTS: f32 = 1.0;
/// How far in front of where the neck begins the head waits, how far above that, and how far it darts, as a share of
/// how far it reaches.
const COILS: f32 = 1.75;
const RAISES: f32 = 0.80;
const DARTS: f32 = 0.95;
/// How far it can throw to the side of where its body points, in radians. Its neck is long.
pub const ASIDE: f32 = 1.75;

/// What a dragon that wants to throw one needs to know.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throw {
    /// Where to.
    pub way: Vec3,
    /// Seconds from one ball to the next.
    pub again: f32,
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
    way: Vec3,
    /// Where the head goes, as the chest sees it, and how fast it gets there.
    to: Vec3,
    with: Vec3,
    /// The ball left in this tick.
    looses: bool,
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

    /// Whether the ball left in this tick.
    pub fn looses(&self) -> bool {
        self.looses
    }

    /// How far the ball between the jaws has grown, from 0 to 1.
    pub fn grown(&self, anatomy: &Anatomy) -> f32 {
        let whole = (WINDS + THROWS - LEAVES) * anatomy.pace;
        match self.state {
            State::Winds(since) => (since / whole).min(1.0),
            State::Throws(left, false) => ((WINDS + THROWS) * anatomy.pace - left).max(0.0) / whole,
            _ => 0.0,
        }
        .min(1.0)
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
    pub fn ready(&self, again: f32) -> f32 {
        1.0 - (self.waits / again.max(0.01)).clamp(0.0, 1.0)
    }

    /// How its jaws speed up, seen from the chest. `rest` is where they would be without it.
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
    pub(crate) fn gape(&self, anatomy: &Anatomy) -> Option<(f32, f32)> {
        match self.state {
            // Wider as the ball grows.
            State::Winds(_) => Some((lerp(0.30, 0.72, smoothstep(0.0, 0.8, self.grown(anatomy))), 9.0)),
            State::Throws(..) => Some((1.0, 14.0)),
            State::Returns(left) if left > 0.6 * RESTS * anatomy.pace => Some((0.45, 5.0)),
            _ => None,
        }
    }
}

impl Dragon {
    /// Turns the wish to throw a ball of fire into the next step of that. `free` says whether the jaws have nothing
    /// else to do.
    pub(crate) fn hurls(&mut self, anatomy: &Anatomy, places: &Places, wish: Option<Throw>, free: bool) {
        let (dt, pace, size) = (TICK as f32, anatomy.pace, anatomy.size);
        let ahead = self.ahead();
        let hurl = &mut self.fight.hurl;
        hurl.waits = (hurl.waits - dt).max(0.0);
        hurl.looses = false;
        if let Some(way) = wish.and_then(|wish| wish.way.try_normalize()).filter(|_| hurl.holds() || free) {
            let off = way.angle_between(ahead);
            hurl.way = if off > ASIDE { ahead.rotate_towards(way, ASIDE) } else { way };
        }
        hurl.state = match hurl.state {
            _ if !free => State::Rests,
            State::Rests | State::Returns(_) if hurl.waits <= 0.0 && wish.is_some() => {
                hurl.waits = wish.map_or(0.0, |wish| wish.again);
                State::Winds(0.0)
            }
            State::Rests => State::Rests,
            State::Winds(since) if since < WINDS * pace => State::Winds(since + dt),
            State::Winds(since) => State::Throws((WINDS + THROWS) * pace - since, false),
            State::Throws(left, false) if left <= LEAVES * pace => {
                hurl.looses = true;
                State::Throws(left - dt, true)
            }
            State::Throws(left, _) if left <= -0.10 * pace => State::Returns(RESTS * pace),
            State::Throws(left, gone) => State::Throws(left - dt, gone),
            State::Returns(left) if left <= 0.0 => State::Rests,
            State::Returns(left) => State::Returns(left - dt),
        };
        let (state, way) = (hurl.state, Vec3A::from(hurl.way));
        let chest = places.turn[CHEST];
        let seen = |p: Vec3A| Vec3::from(chest.transpose() * (p - places.at[CHEST]));
        let (to, with) = match state {
            State::Winds(_) => {
                let up = (chest.y_axis - way * chest.y_axis.dot(way)).normalize_or_zero();
                (way * (COILS * size) + up * (RAISES * size), Vec3A::ZERO)
            }
            State::Throws(left, _) if left > 0.0 => (way * (DARTS * REACHES * size), way * (2.2 * size / (THROWS * pace))),
            _ => return,
        };
        let to = self.within(anatomy, places, seen(places.at[NECK] + to)).0;
        (self.fight.hurl.to, self.fight.hurl.with) = (to, Vec3::from(chest.transpose() * with));
    }
}
