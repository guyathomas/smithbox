//! What the Behavior Editor knows about a behavior file: the names behind its numbers, how its objects hang together, what is
//! wrong with it and what a mod changed. Package `havok-behavior-core` (tauri/docs/map-havok.md).
//!
//! [`Symbols`] is made once for a document and kept while no objects are added or removed. A [`Behavior`] is a document with
//! its symbols, which most questions are asked of.

mod animations;
mod bindings;
mod bookmarks;
mod change_index;
mod copier;
mod diff;
mod events;
mod file_index;
mod graph;
mod name_tables;
mod names;
mod outline;
mod scan;
mod states;
mod symbols;
mod validate;

pub use animations::{category_size, format_animation_name, parse_animation_name, Animations, CharacterAnimations};
pub(crate) use bindings::same;
pub use bindings::PathProblem;
pub use bookmarks::{Bookmark, Bookmarks};
pub(crate) use change_index::GameBehavior;
pub use change_index::{load_changes, ChangeIndex, FileChanges};
pub(crate) use copier::for_registry;
pub use copier::Copier;
pub(crate) use diff::{enum_names, value_text};
pub use diff::{BehaviorChange, ChangeStatus, FieldChange, FieldText, Revert, Subject};
pub use events::{EventUse, EventUseKind};
pub(crate) use file_index::lock;
pub use file_index::{behavior_binders, find_behavior_binder, BehaviorFiles, FileNames, IndexProgress};
pub use graph::{lay_out, StateLink};
pub(crate) use name_tables::SavedNames;
pub use name_tables::{add_names, LongerTable, NameTable};
pub use names::Names;
pub use outline::is_outline_node;
pub use scan::{
    Found, KeptTarget, Locators, ObjectLocator, OpenObject, Scan, ScanResult, ScanScope, ScanState, Scanned,
    ScannedFile, Search, SearchMode, Sink, Target, MAX_RESULTS,
};
pub use symbols::{int, is_modifier, is_state, is_state_machine, label, text, Behavior, Symbols};
pub use validate::{Problem, ProblemKind};

use sb_contract::Registry;

pub fn register(_: &mut Registry) {}
