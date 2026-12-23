//! The ESD files of the project, and all that the editor's windows, its merge and the MCP tools do with them. Package
//! `script-esd-core`.

pub mod bank;
pub mod catalog;
pub mod checks;
pub mod compare;
mod edit;
pub mod expr;
pub mod expr_text;
pub mod layout;
mod model;
pub mod roles;
pub mod search;
pub mod structure;
pub mod structure_edit;

use sb_contract::Registry;

pub use edit::{Editing, Step};
pub use model::*;

pub fn register(r: &mut Registry) {
    bank::register(r);
}
