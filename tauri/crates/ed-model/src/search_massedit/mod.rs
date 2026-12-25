//! The search in the shown model, its file or all models, and Mass Edit. Package `visual-model-search-massedit`
//! (tauri/docs/packages/visual-model-search-massedit.md).
//!
//! Both look for models and the objects in them with the same code: [`query`] says what is asked for, and [`run`] goes through
//! the models. Those that aren't open are read for it and stay closed. What a view found last stays in the project, and the page
//! sees it through lists.

mod fields;
mod found;
mod mass_edit;
mod plan;
mod query;
mod rows;
mod run;
mod search;

use sb_contract::{AppError, Project, Registry, Result};

use crate::model_core::text;

pub use fields::{FieldKind, Operator, Step};
pub use found::Kind;
pub use mass_edit::{Action as MassEditAction, Applied, FoundState, Planned, State as MassEditState};
pub use plan::{EditableField, Skips};
pub use query::{Comparison, Condition, MassEditQuery, Query, Scope};
pub use search::{Mode, SearchState};

pub fn register(r: &mut Registry) {
    search::register(r);
    mass_edit::register(r);
}

/// For a view that is closed: the next one can get its number.
pub(crate) fn forget(project: &mut Project, view: u32) {
    search::forget(project, view);
    mass_edit::forget(project, view);
}

fn parsed<T: serde::de::DeserializeOwned>(args: &serde_json::Value) -> Result<T> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

fn refused(project: &Project, key: &str) -> AppError {
    AppError::refused(text(project, key, &[]))
}
