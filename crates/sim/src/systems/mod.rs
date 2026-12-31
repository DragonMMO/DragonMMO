//! The steps of a tick, each in a file of its own. The ontology says in which order they run and what each may touch:
//! see `ontology/data/systems.jsonld`. They never call each other.

pub(crate) mod breathe;
pub(crate) mod burn;
pub(crate) mod choose;
pub(crate) mod digest;
pub(crate) mod fall;
pub(crate) mod fly;
pub(crate) mod grab;
pub(crate) mod live;
pub(crate) mod obey;
pub(crate) mod pass_time;
pub(crate) mod restock;
pub(crate) mod roast;
pub(crate) mod spray;
pub(crate) mod think;
pub(crate) mod walk;
