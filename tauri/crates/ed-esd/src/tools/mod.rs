//! The tools of the ESD Editor: search and the calls of a machine, by package `script-esd-ui`
//! (tauri/docs/packages/script-esd-ui.md), and the Code window, by package `script-esd-code`. The palette is only on the page.
//!
//! What a view found last stays in the project, by the number of the view.

mod callers;
pub mod code;
mod search;

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::list::{ListSelection, SelectMode};
use sb_contract::{AppError, Part, Project, Registry, Result};
use sb_settings::Localization;
use serde::de::DeserializeOwned;
use serde_json::Value as Json;

pub use callers::*;
pub use search::*;

pub fn register(r: &mut Registry) {
    search::register(r);
    callers::register(r);
    code::register(r);
}

/// What the tools have for each view.
#[derive(Default)]
struct Tools {
    searches: HashMap<u32, search::Last>,
    codes: HashMap<u32, code::LastApplied>,
    /// What a link asks the page to search for, until the page does.
    asked: Option<String>,
}

impl Part for Tools {}

/// For a view that is closed: the next one can get its number.
pub(crate) fn forget(project: &mut Project, view: u32) {
    let tools = project.parts.get_or_default::<Tools>();
    tools.searches.remove(&view);
    tools.codes.remove(&view);
}

/// For an editor that is loaded.
pub(crate) fn prepare(project: &mut Project) {
    project.parts.insert(Tools::default());
}

/// For an editor that is closed or loaded again.
pub(crate) fn forget_all(project: &mut Project) {
    project.parts.remove::<Tools>();
}

/// Follows `search/<value>`: the page searches all files for it. Only the page can, as it takes a task.
pub(crate) fn ask(project: &mut Project, value: &str) -> Result<()> {
    if value.trim().parse::<i64>().is_err() {
        return Err(AppError::invalid(words(project).format("ESD_Properties_Not_An_Int", &[&value])));
    }
    project.parts.get_or_default::<Tools>().asked = Some(value.trim().to_owned());
    Ok(())
}

fn words(project: &Project) -> Arc<Localization> {
    project.shared.get::<Localization>()
}

fn parsed<T: DeserializeOwned>(args: &Json) -> Result<T> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

/// The row that was clicked.
fn clicked(selection: &ListSelection) -> Option<u32> {
    match selection.mode {
        SelectMode::Replace => selection.active.or(selection.ids.first().copied()),
        SelectMode::Add | SelectMode::Toggle => None,
    }
}
