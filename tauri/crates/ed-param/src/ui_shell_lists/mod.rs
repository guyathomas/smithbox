//! The lists of params and rows. Package `param-ui-shell-lists` (tauri/docs/wave-1.md).

mod params;
mod rows;

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, Event, Project, Registry, Result};
use serde::de::DeserializeOwned;
use serde_json::Value as Json;

use crate::edit_core::{ParamViews, HISTORY};

pub(crate) use params::ParamListIds;
pub use rows::{rows_text, RowJump, RowLink, RowText};

pub fn register(r: &mut Registry) {
    params::register(r);
    rows::register(r);
}

/// The arguments of a list.
fn parsed<T: DeserializeOwned>(args: &Json) -> Result<T> {
    T::deserialize(args).map_err(|error| AppError::invalid(format!("The list was opened wrongly: {error}")))
}

fn filter_changed(project: &Project, view: u32) {
    let editor = HISTORY.editor.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change: ViewChange::Filter }));
}

/// Pins are the same in every view.
pub(crate) fn pins_changed(project: &Project) -> Result<()> {
    for (view, _) in project.parts.get::<ParamViews>()?.open_views() {
        filter_changed(project, view);
    }
    Ok(())
}
