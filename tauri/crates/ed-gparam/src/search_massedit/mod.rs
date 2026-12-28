//! The search in one file or all of them, and Mass Edit. Package `script-gparam-search-massedit`
//! (tauri/docs/packages/script-gparam-search-massedit.md).
//!
//! Both look for files, groups, fields or values with the same code: [`query`] says what is asked for, and [`run`] goes through
//! the files. Those that aren't open are read for it and stay closed. What a view found last stays in the project, and the page
//! sees it through lists.

mod found;
mod mass_edit;
mod plan;
mod query;
mod rows;
mod run;
mod search;
pub(crate) mod target;

use sb_contract::{AppError, Project, Registry, Result};
use sb_settings::Localization;

pub use mass_edit::{Applied, Choice, FoundState, Planned, PlannedEdit, Skips, State as MassEditState};
pub use plan::{Operator, Step, StepField};
pub use query::{Comparison, Condition, Level, MassEditQuery, Query, RowPart, Scope, Target};
pub use search::{Mode, SearchState};
pub(crate) use target::{Resolved, Spots};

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
    AppError::refused(project.shared.get::<Localization>().get(key))
}
