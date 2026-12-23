//! What can be done to a behavior file: new events, variables, animations, states, transitions and actions, copies, bindings and
//! deletions, and the plans for many of them at once. Package `havok-behavior-ops` (tauri/docs/map-havok-2.md).
//!
//! A [`BehaviorEdit`] is a step that is being made of one or more [`Operation`]s. Each of those is a function here, which gives what
//! it made, or refuses with the reason for the user.

mod animations;
mod character;
mod duplicate;
mod edit;
mod events;
mod placement;
mod registration;
mod state_pattern;
mod states;
mod template_animations;
mod template_file;
mod template_states;
mod templates;

pub use animations::AnimationName;
pub use character::open_character_file;
pub use duplicate::{Duplicate, NewAction};
pub use edit::{BehaviorEdit, Context, Operation};
pub use events::Event;
pub use placement::Placement;
pub use registration::{RegisterRow, RegisterStatus, RegisterTarget};
pub use template_animations::{Added, CategoryAnimations, CategoryInputs, CategoryRow, CategoryStatus, CategoryTarget};
pub use template_states::{StateEvent, StateInputs, StateRow, TemplateState};
pub use templates::{BehaviorTemplate, TemplateGroup, TemplateNumber};

use sb_contract::Registry;

pub fn register(_: &mut Registry) {}
