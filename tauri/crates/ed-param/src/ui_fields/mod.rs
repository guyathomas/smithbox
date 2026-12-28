//! The fields of a row and their panel. Package `param-ui-fields` (tauri/docs/wave-1.md).
//!
//! [`ROW`] is the property source for the rows of params, [`STAY`] that for the stay params of Dark Souls III. Packages that
//! add something to a field, such as what it refers to, register a decorator for them.
//!
//! The path of a field is its name. Where a paramdef has a name twice, the later ones have the index of the field behind it:
//! `pad#12`. The ID and the name of a row are the fields `ID` and `Name`.

mod commands;
pub(crate) mod fields;
mod information;
mod provider;
mod rows;
mod search;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use sb_contract::Registry;

pub use commands::{FieldsPanel, PinChange};
pub use fields::ID;
pub use provider::{flat_fields, rows_of_fields, ROW, STAY};
pub(crate) use rows::comparable;

pub fn register(r: &mut Registry) {
    r.provider(ROW, Arc::new(provider::ParamFields));
    r.provider(STAY, Arc::new(provider::ParamFields));
    commands::register(r);
    information::register(r);
}
