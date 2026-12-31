//! What others can see of a fight: who is about to bite, how well someone is, and the last bite that it took.

use dragon_core::EntityId;
use dragon_core::glam::Vec3;
pub use flight::Part;
pub use flight::grapple::Side;
use serde::{Deserialize, Serialize};

/// What the jaws are doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bite {
    #[default]
    Rest,
    /// The head is drawn back.
    Winds,
    /// The jaws are on their way.
    Lunges,
}

/// What the claws of its front paws are doing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Claws {
    /// The same as for jaws.
    pub bite: Bite,
    /// How far it is with getting ready for the next time, from 0 to 1.
    pub ready: f32,
    /// The share of its strength that this will cost.
    pub costs: f32,
}

/// The state of a dragon in a fight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fight {
    /// The share of its health that is left, from 0 to 1.
    pub life: f32,
    /// It gave up, and nobody hurts it any more until it is better.
    pub beaten: bool,
    /// Fire hit it a moment ago, and goes on hurting it.
    pub burns: bool,
    pub bite: Bite,
    /// How far it is with getting ready for the next bite, from 0 to 1.
    pub ready: f32,
    pub claws: Claws,
    /// Whether it could throw itself aside now.
    pub snaps: bool,
    /// How far it is with getting ready for that, from 0 to 1.
    pub rested: f32,
    /// Where it is about to throw a ball of fire. The length says how much of that is between its jaws, from 0 to 1.
    pub hurls: Vec3,
    /// How far it is with getting ready for a full one, from 0 to 1.
    pub loads: f32,
    /// Whom it fights.
    pub foe: Option<EntityId>,
    /// How many times it roared at somebody.
    pub calls: u32,
    /// The last bite or blow that it took.
    pub blow: Option<Blow>,
    /// Whom it holds, or who holds it.
    pub clinch: Option<Clinch>,
}

/// Two dragons that hold on to each other, as one of them sees it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clinch {
    pub with: EntityId,
    /// Whether this is the one who took hold.
    pub holds: bool,
    /// From where that was.
    pub side: Side,
    /// Seconds since then.
    pub since: f32,
    /// How much of the hold is left, from 0 to 1.
    pub left: f32,
    /// How often this one has thrown itself about in a hold so far.
    pub jerks: u32,
}

impl Default for Fight {
    fn default() -> Self {
        Self {
            life: 1.0,
            beaten: false,
            burns: false,
            bite: Bite::Rest,
            ready: 1.0,
            claws: Claws { bite: Bite::Rest, ready: 1.0, costs: 0.0 },
            snaps: true,
            rested: 1.0,
            hurls: Vec3::ZERO,
            loads: 1.0,
            foe: None,
            calls: 0,
            blow: None,
            clinch: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Blow {
    /// How many that dragon took so far.
    pub count: u32,
    /// Whoever did it.
    pub by: EntityId,
    pub part: Part,
    /// From the position of the dragon.
    pub at: Vec3,
    /// The share of its health that it took.
    pub harm: f32,
    /// If claws did it.
    pub scratch: Option<Scratch>,
}

/// How claws went over the skin of a dragon.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scratch {
    /// The body that they caught on, as in [`flight::strike::Piece`].
    pub body: u8,
    /// Which way they went.
    pub along: Vec3,
    /// Whether that was a rake with both paws along its back.
    pub both: bool,
}
