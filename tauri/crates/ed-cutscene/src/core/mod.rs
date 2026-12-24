//! Cutscenes: what is in them, everything that changes them, and the files they are in.
//!
//! [`Content`] is one cutscene. The functions of the modules here change it, and know nothing of the program. [`bank`] has the
//! cutscenes of the project, and makes such a change a step that can be undone.

pub mod actors;
pub mod bank;
pub mod camera;
pub mod cast;
pub mod content;
pub mod cuts;
pub mod events;
pub mod length;
mod merge;
pub mod meta;
pub mod paths;
pub mod placement;
pub mod resource_types;
pub mod starter;

pub use content::{Cameras, Content, Cut, Event, HavokFile, Header, Link, NewId, Resource, Timeline};
pub use merge::{merge, Conflict};

pub(crate) fn register(r: &mut sb_contract::Registry) {
    bank::register(r);
}
