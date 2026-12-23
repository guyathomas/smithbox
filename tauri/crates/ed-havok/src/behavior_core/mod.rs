//! What the Behavior Editor knows about a behavior file: the names behind its numbers, how its objects hang together, what is
//! wrong with it and what a mod changed. Package `havok-behavior-core` (tauri/docs/map-havok.md).
//!
//! [`Symbols`] is made once for a document and kept while no objects are added or removed. A [`Behavior`] is a document with
//! its symbols, which most questions are asked of.

mod animations;
mod bindings;
mod bookmarks;
mod events;
mod file_index;
mod names;
mod outline;
mod scan;
mod states;
mod symbols;

pub use animations::{category_size, format_animation_name, parse_animation_name, Animations, CharacterAnimations};
pub use bindings::PathProblem;
pub use bookmarks::{Bookmark, Bookmarks};
pub use events::{EventUse, EventUseKind};
pub use file_index::{behavior_binders, find_behavior_binder, BehaviorFiles, FileNames, IndexProgress};
pub use names::Names;
pub use outline::is_outline_node;
pub use scan::{
    Found, KeptTarget, Locators, ObjectLocator, OpenObject, Scan, ScanResult, ScanScope, ScanState, Scanned,
    ScannedFile, Search, SearchMode, Sink, Target, MAX_RESULTS,
};
pub use symbols::{int, is_modifier, is_state, is_state_machine, label, text, Behavior, Symbols};

use sb_contract::Registry;

pub fn register(_: &mut Registry) {}
