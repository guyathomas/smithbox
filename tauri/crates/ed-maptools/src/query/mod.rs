//! The tools Search and Mass Edit. Package `maptools-query-massedit`
//! (tauri/docs/packages/maptools-query-massedit.md).
//!
//! The engine is [`sb_maps::query_core`]. What a view found last stays with the view, and the page sees it through lists.

mod mass;
mod mass_edit;
mod plan;
mod quick;
mod rows;
pub(crate) mod scope;
mod search;

pub use mass_edit::{Applied, FailedMap, FoundState, MassEditAction, MassEditState};
pub use plan::{EditableField, Planned, Skips};
pub use quick::{find, with_maps, Find, Hit, Matches};
pub use scope::{PickFields, PickableField, Scope};
pub use search::{SearchMode, SearchState};

use sb_contract::{AppError, Project, Registry, Result};
use sb_settings::Localization;

pub fn register(r: &mut Registry) {
    quick::register(r);
    scope::register(r);
    search::register(r);
    mass_edit::register(r);
}

fn parsed<T: serde::de::DeserializeOwned>(args: &serde_json::Value) -> Result<T> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

fn refused(project: &Project, key: &str) -> AppError {
    AppError::refused(project.shared.get::<Localization>().get(key).to_owned())
}
