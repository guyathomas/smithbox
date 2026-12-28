//! What can be done to a behavior file: new events, variables, animations, states, transitions and actions, copies, bindings and
//! deletions, and the plans for many of them at once. Package `havok-behavior-ops` (tauri/docs/map-havok-2.md).
//!
//! A [`BehaviorEdit`] is a step that is being made of one or more [`Operation`]s. Each of those is a function here, which gives what
//! it made, or refuses with the reason for the user.

mod animations;
mod binding;
mod character;
mod cross_file;
mod deletion;
mod duplicate;
mod edit;
mod events;
pub mod merge;
mod modifiers;
mod name_deletion;
mod paste;
mod placement;
mod registration;
mod state_pattern;
mod states;
mod template_animations;
mod template_file;
mod template_states;
mod templates;
mod variables;

pub use animations::AnimationName;
pub use binding::BindableMember;
pub use character::open_character_file;
pub use cross_file::{GeneratorSnapshot, PastePlan, Pasted};
pub use deletion::{DeletedPlace, GeneratorDeletion, Note};
pub use duplicate::{Duplicate, NewAction};
pub use edit::{BehaviorEdit, Context, Operation};
pub use events::Event;
pub use modifiers::ModifierHolders;
pub use name_deletion::{DeletedEvent, EventDeletion, VariableDeletion};
pub use placement::Placement;
pub use registration::{RegisterRow, RegisterStatus, RegisterTarget};
pub use template_animations::{Added, CategoryAnimations, CategoryInputs, CategoryRow, CategoryStatus, CategoryTarget};
pub use template_states::{StateEvent, StateInputs, StateRow, TemplateState};
pub use templates::{BehaviorTemplate, TemplateGroup, TemplateNumber};
pub use variables::{VariableSnapshot, VariableType};

use sb_contract::Registry;

pub fn register(_: &mut Registry) {}
