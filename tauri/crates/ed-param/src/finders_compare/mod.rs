//! Finding data in the params, the Modified Filter, and comparing with other projects. Package `param-finders-compare`
//! (tauri/docs/waves.md).
//!
//! - Data Finders (`Tools/Finders`): `param/find/run` searches in a task and keeps the result here, `param/find` lists it.
//!   Others that look for a value everywhere call [`find_value`], or the task `param/find/value`.
//! - Modified Filter (`ParamModifiedFilter.cs`): `param/filter/load` reads the rules once a project is open; until then
//!   nothing matches. `param/filter/marks` is for the rows and params on screen. A result is kept until its param, the rules
//!   or what is compared with change.
//! - Data Comparison (`ParamComparisonTool.cs`): `param/compare/...` loads the params of other projects and `param/report/...`
//!   writes what differs. To compare rows and fields there are the commands of the lists.
//!
//! What shows matches or compares with other projects is asked again after `view-changed` for `Filter`, which every open view
//! gets when the rules or the other projects change.
//!
//! Different from the C#, where the results were clearly not meant:
//! - A search with two spaces in a row, or one at the end, found everything, or nothing in the finders of sets. Extra spaces
//!   don't count.
//! - Blank names among the targeted params kept every param out. The six finders all have targeted params, and say which of
//!   them don't exist.
//! - A range that begins or ends beyond the limits of a field's type didn't find that field at all.
//! - Fields with a yes or no (`b32`) ended the search with an error. `angle32` and `f64` weren't searched.
//! - A field without a community name was listed with that of the field before, or with the param's name.
//! - A set of values compared texts, so `1.50` wasn't 1.5, and ended with an error in a param with two fields of the same name.
//! - The results of a search stayed as they were found, also when their rows were deleted and a click led nowhere. Those are
//!   left out and counted, and the others show the value that the field has now, so one sees which were changed since.
//! - A row selector in the Modified Filter that has no command, such as `Sword` for `name Sword`, matched nothing, and with a
//!   `!` every modified row, without a word. It is a mistake that the rule shows.
//! - A report against a project that wasn't loaded was silently one against the game, and one against the game said it was
//!   against the project itself. Importing names for a report renamed the rows of the project, without undo.
//! - A report ended with an error at a field that only one of the two versions of the params has. Now it says which fields it
//!   leaves out for that.

mod compare;
mod filter;
mod filter_file;
mod filter_list;
mod finds;
mod report;
mod search;

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, Project, Registry, Result};
use serde::de::DeserializeOwned;
use serde_json::Value as Json;

use crate::edit_core::{ParamViews, HISTORY};

pub use finds::{find, find_value, FindState};
pub use search::{Finder, Search};

use filter::ModifiedFilter;
pub(crate) use filter::{filtered_rows, not_here};

pub fn register(r: &mut Registry) {
    finds::register(r);
    filter::register(r);
    compare::register(r);
    report::register(r);
}

/// The arguments of a list.
fn parsed<T: DeserializeOwned>(args: &Json) -> Result<T> {
    T::deserialize(args).map_err(|error| AppError::invalid(format!("The list was opened wrongly: {error}")))
}

/// Shows a param of the project in the active view, with a row or with the ones that were selected there. Gives the view.
fn show(project: &mut Project, doc: DocId, row: Option<u32>) -> Result<u32> {
    let view = project.parts.get::<ParamViews>()?.active();
    ParamViews::update(project, view, |view| {
        view.select_param(doc);
        if row.is_some() {
            view.select_row(row);
        }
    })?;
    // The list where this was clicked marks another row, also when the param was shown already
    emit(project, view, ViewChange::Selection);
    Ok(view)
}

fn emit(project: &Project, view: u32, change: ViewChange) {
    let editor = HISTORY.editor.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
}

/// Has the lists and panels of every view made anew, after the rules or the other projects changed.
fn refresh_views(project: &mut Project) -> Result<()> {
    project.parts.get_or_default::<ModifiedFilter>().round += 1;
    for (view, _) in project.parts.get::<ParamViews>()?.open_views() {
        emit(project, view, ViewChange::Filter);
    }
    Ok(())
}
