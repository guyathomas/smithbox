//! The panel Map Data: the entries of a map as a table, by category and type. Package `map-data-ui`
//! (tauri/docs/packages/map-data-ui.md).
//!
//! - [`categories`]: the lists of categories and types, and where the selected object is in them.
//! - [`checked`]: what the check before a save says about each entry, and what refers to it.
//! - [`columns`]: which fields a type shows, and their texts.
//! - [`entries`]: the table itself, and its edits.
//! - [`overview`]: what the map holds, shown until a type is chosen.

mod categories;
mod checked;
mod columns;
mod entries;
mod overview;

use std::sync::Arc;

use sb_contract::Registry;

pub use categories::{Categories, Category, Choice, Place};
pub(super) use checked::Checked;
pub use columns::{default_columns, Column, FieldOfSample};
pub use entries::DataInfo;
pub use overview::{Gap, NamedObject, Overview, PlacedParts, RandomRow, Variation};

pub(super) fn register(r: &mut Registry) {
    r.list("map/data/entries", Arc::new(entries::Entries));
    r.query("map/data/categories", categories::categories);
    r.query("map/data/place", categories::place_of_selection);
    r.query("map/data/info", entries::info);
    r.query("map/data/fields", entries::fields_of_sample);
    r.query("map/data/value", entries::value);
    r.edit("map/data/set", entries::set);
    r.query("map/data/overview", overview::overview);
}
