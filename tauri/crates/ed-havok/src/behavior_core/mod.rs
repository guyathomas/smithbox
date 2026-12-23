//! What the Behavior Editor knows about a behavior file: the names behind its numbers, how its objects hang together, what is
//! wrong with it and what a mod changed. Package `havok-behavior-core` (tauri/docs/map-havok.md).
//!
//! [`Symbols`] is made once for a document and kept while no objects are added or removed. A [`Behavior`] is a document with
//! its symbols, which most questions are asked of.

mod bindings;
mod change_index;
mod copier;
mod diff;
mod events;
mod name_tables;
mod names;
mod outline;
mod states;
mod symbols;
mod validate;

pub(crate) use bindings::same;
pub use bindings::PathProblem;
pub use change_index::{load_changes, ChangeIndex, FileChanges};
pub use copier::Copier;
pub use diff::{BehaviorChange, ChangeStatus, FieldChange, FieldText, Revert, Subject};
pub use events::{EventUse, EventUseKind};
pub(crate) use name_tables::SavedNames;
pub use name_tables::{add_names, LongerTable, NameTable};
pub use names::Names;
pub use outline::is_outline_node;
pub use symbols::{int, is_modifier, is_state, is_state_machine, label, text, Behavior, Symbols};
pub use validate::{Problem, ProblemKind};

use sb_contract::Registry;

pub fn register(_: &mut Registry) {}
