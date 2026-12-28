//! What the Param Editor shows of the maps. Package `param-map-links` (tauri/docs/packages/param-map-links.md).
//!
//! Buttons beside the fields that go to the object or the model that a row is about, the slots of `RandomAppearParam`, where a
//! row of Nightreign puts something, and its map patterns.

mod buttons;
mod commands;
mod patterns;
mod placement;
mod places;
pub mod sfx;
mod slots;
mod treasures;

use sb_contract::Project;
use sb_params::Param;

pub use buttons::MapButtons;
pub use commands::register;
pub use places::{asset_name, bullet_model, item_lot, object_of, ItemLot, MapObject};
pub(crate) use treasures::forget as forget_treasures;
pub use treasures::Treasure;

use ed_param::bank::{ParamBanks, ParamDoc};
use ed_param::edit_core::ParamViews;

/// The row that is active in a view of the Param Editor. `None` for a stay param.
fn active_row(project: &Project, view: u32) -> sb_contract::Result<Option<(&ParamDoc, usize)>> {
    let banks = project.parts.get::<ParamBanks>()?;
    let view = project.parts.get::<ParamViews>()?.get(view)?;
    Ok(view.active_row().filter(|_| view.stay().is_none()).and_then(|row| banks.find(row)))
}

/// `RowLabel`: the ID with the name if there is one.
fn row_label(param: &Param, index: usize) -> String {
    let row = &param.rows()[index];
    match row.name.as_deref().filter(|name| !name.trim().is_empty()) {
        Some(name) => format!("{} {name}", row.id),
        None => row.id.to_string(),
    }
}
