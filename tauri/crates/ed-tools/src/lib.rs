//! Tools that need several editors at once.
//!
//! - [`developer`]: developer exports, validators and standalone read-only game sources.
//! - [`row_names`]: names for rows without one, from what they are linked to.

pub mod developer;
pub mod full_mod;
pub mod row_names;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-tools/developer", developer::register);
    r.module("ed-tools/full_mod", full_mod::register);
    r.module("ed-tools/row_names", row_names::register);
}
