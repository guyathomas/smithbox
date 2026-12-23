//! What can be done to a behavior file: new events, variables, animations, states, transitions and actions, copies, bindings and
//! deletions, and the plans for many of them at once. Package `havok-behavior-ops` (tauri/docs/map-havok-2.md).
//!
//! A [`BehaviorEdit`] is a step that is being made of one or more [`Operation`]s. Each of those is a function here, which gives what
//! it made, or refuses with the reason for the user.

mod animations;
mod character;
mod cross_file;
mod duplicate;
mod edit;
mod events;
mod paste;
mod placement;
mod states;
mod variable_snapshot;

pub use character::open_character_file;
pub use cross_file::{GeneratorSnapshot, PastePlan, Pasted};
pub use duplicate::{Duplicate, NewAction};
pub use edit::{BehaviorEdit, Context, Operation};
pub use events::Event;
pub use placement::Placement;
pub use variable_snapshot::VariableSnapshot;

use sb_contract::Registry;

pub fn register(_: &mut Registry) {}
