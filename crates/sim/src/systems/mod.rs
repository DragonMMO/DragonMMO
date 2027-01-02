//! The steps of a tick, each in a file of its own. The ontology says in which order they run and what each may touch:
//! see `ontology/data/systems.jsonld`. They never call each other.

pub(crate) mod aim;
pub(crate) mod breathe;
pub(crate) mod burn;
pub(crate) mod choose;
pub(crate) mod clinch;
pub(crate) mod decide;
pub(crate) mod digest;
pub(crate) mod endure;
pub(crate) mod fall;
pub(crate) mod fly;
pub(crate) mod grab;
pub(crate) mod hurl;
pub(crate) mod live;
pub(crate) mod meet;
pub(crate) mod notice;
pub(crate) mod obey;
pub(crate) mod pass_time;
pub(crate) mod react;
pub(crate) mod restock;
pub(crate) mod roast;
pub(crate) mod scorch;
pub(crate) mod scout;
pub(crate) mod seek;
pub(crate) mod spray;
pub(crate) mod swim;
pub(crate) mod tell;
pub(crate) mod think;
pub(crate) mod walk;
pub(crate) mod wrestle;
