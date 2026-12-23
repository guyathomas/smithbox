//! What the Behavior Editor knows about a behavior file: the names behind its numbers, how its objects hang together, what is
//! wrong with it and what a mod changed. Package `havok-behavior-core` (tauri/docs/map-havok.md).
//!
//! [`Symbols`] is made once for a document and kept while no objects are added or removed. A [`Behavior`] is a document with
//! its symbols, which most questions are asked of.

mod bindings;
mod copier;
mod events;
mod names;
mod outline;
mod states;
mod symbols;

pub(crate) use bindings::same;
pub use bindings::PathProblem;
pub(crate) use copier::for_registry;
pub use copier::Copier;
pub use events::{EventUse, EventUseKind};
pub use names::Names;
pub use outline::is_outline_node;
pub use symbols::{int, is_modifier, is_state, is_state_machine, label, text, Behavior, Symbols};

use sb_contract::Registry;

pub fn register(_: &mut Registry) {}
