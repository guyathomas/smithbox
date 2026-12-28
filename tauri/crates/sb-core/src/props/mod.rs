//! The commands of the property grid, and what its providers build on. Package `core-props` (tauri/docs/wave-1.md).
//!
//! A provider over `sb-fields` objects needs little more than [`rows_of`] for its rows and [`FieldChange`] for its action.
//! One with values of its own takes [`Cells`], [`parse`] and [`step`].

mod change;
mod rows;
mod search;
mod text;

pub use change::FieldChange;
pub use rows::{rows_of, widget_of, Cells, DressRow, FieldOfRow, IsHidden, RowOptions};
pub use search::{PropertySearch, PropertySearch as RowSearch};
pub use text::{format, integer_range, parse, short_name, step, step_size};

use std::collections::HashSet;

use sb_contract::{Action, AppError, DocId, HistoryId, Project, PropertyColumn, PropertyEdit, PropertyRow};
use sb_contract::{Registry, Result, Target};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.query("props/rows", rows);
    r.edit("props/edit", |project, args: EditOf| {
        let Some(action) = action(project, &args)? else { return Ok(None) };
        project.execute(args.history, action).map(Some)
    });
    r.edit("props/live", |project, args: EditOf| {
        let Some(action) = action(project, &args)? else { return Ok(None) };
        project.live(args.history, action).map(Some)
    });
    r.query("props/options", |project, args: OptionsOf| {
        project.shared.provider(&args.source)?.options(project, &args.name)
    });
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct RowsOf {
    pub target: Target,
    /// The groups that aren't as they start: those the user opened, or closed where they start open.
    pub open: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Rows {
    pub rows: Vec<PropertyRow>,
    pub columns: Vec<PropertyColumn>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

/// `props/edit` makes a step of it, `props/live` only shows it. Both answer null when nothing changes.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct EditOf {
    pub target: Target,
    pub history: HistoryId,
    pub edit: PropertyEdit,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct OptionsOf {
    pub source: String,
    pub name: String,
}

fn rows(project: &Project, args: RowsOf) -> Result<Rows> {
    let target = &args.target;
    let provider = project.shared.provider(&target.source)?;
    let docs = provider.docs(project, target)?;
    let columns = provider.columns(project, target)?;
    let mut rows = provider.rows(project, target, &args.open)?;
    for decorator in project.shared.decorators(&target.source) {
        // Hints are worth less than the values
        if let Err(error) = decorator.decorate(project, target, &mut rows) {
            tracing::warn!("Couldn't add to the properties of {}: {error}", target.source);
        }
    }
    Ok(Rows { rows, columns, version: project.version(), docs })
}

fn action(project: &mut Project, args: &EditOf) -> Result<Option<Box<dyn Action>>> {
    if args.target.objects.is_empty() {
        return Err(AppError::invalid("An edit needs an object"));
    }
    // First, or the action keeps the live value as the old one, and a drag back to the start counts as a change
    project.take_back()?;
    // An object that is there twice would get two changes made of the same old value, and undoing them in turn would
    // leave the new one
    let mut target = args.target.clone();
    let mut seen = HashSet::new();
    target.objects.retain(|object| seen.insert(*object));
    let provider = project.shared.provider(&target.source)?;
    provider.action(project, &target, &args.edit)
}
