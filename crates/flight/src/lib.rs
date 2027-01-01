//! How dragons move. No clip of an animation exists.
//!
//! In the air, the path follows the keys ([`helm`]), and key poses that fit to it are blended ([`soar`]).
//! On the ground the path comes first too, and steps keep time with it ([`tread`]). In the water,
//! muscles pull on a jointed body ([`dragon`]). They can walk and fly too, led by trained reflexes
//! ([`mind`]). That body is also what tumbles when it flies into something ([`crash`]).

pub mod air;
mod alight;
pub mod anatomy;
pub mod crash;
pub mod dodge;
pub mod dragon;
pub mod drink;
pub mod grapple;
pub mod grasp;
pub mod helm;
pub mod hide;
pub mod hurl;
pub mod legs;
pub mod mind;
pub mod pilot;
pub mod pose;
pub mod poses;
pub mod rake;
mod room;
pub mod soar;
pub mod strike;
pub mod tread;
pub mod tree;
pub mod wary;

pub use anatomy::Anatomy;
pub use crash::{Crash, Touch};
pub use dragon::{Around, Dragon, Goal, Mode};
pub use drink::Drink;
pub use grasp::{Grasp, Limb, Prey};
pub use hide::Hide;
pub use hurl::Throw;
pub use legs::Floor;
pub use mind::Mind;
pub use pilot::Steer;
pub use pose::Pose;
pub use poses::Poses;
pub use rake::Swipe;
pub use soar::Style;
pub use strike::{Fight, Intent, Mark, Part};
pub use wary::Wary;
