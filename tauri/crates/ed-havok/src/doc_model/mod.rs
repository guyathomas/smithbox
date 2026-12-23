//! The model of an open Havok file, which the Havok Editor, the Behavior Editor and their tools work on. Package
//! `havok-doc-model` (tauri/docs/map-havok.md).
//!
//! [`HavokDocs`] holds the open files of a project. A [`Place`] is where a value is in one, a [`Draft`] plans an edit and a
//! [`HavokAction`] does it.

mod action;
mod aliases;
mod change;
mod classes;
mod compare;
mod doc;
mod draft;
mod meta;
mod outline;
mod place;
mod steps;
mod walk;

pub use action::HavokAction;
pub use aliases::{Alias, FileAliases};
pub(crate) use change::{carry, gone, pointers};
pub use change::{Change, Edits};
pub use classes::{class_of, Class};
pub(crate) use compare::same_value;
pub use compare::Comparison;
pub use doc::{HavokDoc, HavokDocs};
pub use draft::Draft;
pub use meta::{ClassMeta, FieldMeta, HavokMeta, IndexRole};
pub use outline::Outline;
pub use place::{is_fixed, item, Objects, Place, Step};
pub use walk::{find_all, for_each_child, Order, Walk};

use sb_contract::Registry;

pub fn register(_: &mut Registry) {}
