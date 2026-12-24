//! Search (`EmevdSearchTool.cs`): lines with a value in any argument, of an instruction, or both.

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{docs_of, found_rows, of_view, of_view_mut, parsed, scan, show_clicked, Found, ListArgs, Scope, Tools};
use crate::emevd_core::{search, EmevdData, Query};
use crate::ui::OfView;

pub(super) fn register(r: &mut Registry) {
    r.task("emevd/search/run", |cx, args: RunSearch| run(&cx, args));
    r.query("emevd/search/state", |project, args: OfView| Ok(last(project, args.view).map(|last| last.state.clone())));
    r.edit("emevd/search/clear", |project, args: OfView| {
        of_view_mut(project, args.view)?.search = None;
        Ok(())
    });
    r.query("emevd/search/asked", |project, (): ()| {
        Ok(project.parts.get::<Tools>().ok().and_then(|tools| tools.asked.clone()))
    });
    // For the page, which starts it then
    r.edit("emevd/search/take", |project, (): ()| Ok(project.parts.get_or_default::<Tools>().asked.take()));
    r.list("emevd/search", Arc::new(Results));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdSearchQuery")]
pub struct SearchQuery {
    /// Null finds every line of the instruction.
    #[ts(type = "number | null")]
    pub value: Option<i64>,
    /// Its key, such as `2003[66]`, or a part of its name. Empty for any.
    pub instruction: String,
    /// Also decimals that are equal to the value.
    pub match_floats: bool,
    pub scope: Scope,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RunEmevdSearch")]
pub struct RunSearch {
    pub view: u32,
    pub query: SearchQuery,
}

/// What a view found last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdSearchState")]
pub struct SearchState {
    /// For the list `emevd/search`. Each search has another.
    pub run: u32,
    /// `value 71 in 'Set Event Flag'`
    pub subject: String,
    pub found: usize,
}

pub(super) struct Last {
    state: SearchState,
    found: Vec<Found>,
}

fn last(project: &Project, view: u32) -> Option<&Last> {
    of_view(project, view)?.search.as_ref()
}

/// Null when there is nothing to look for.
fn run(cx: &TaskContext, args: RunSearch) -> Result<Option<SearchState>> {
    let RunSearch { view, query } = args;
    let words = cx.shared().get::<Localization>();
    let instruction = query.instruction.trim();
    let subject = match query.value {
        Some(value) if instruction.is_empty() => words.format("EMEVD_SearchTool_Subject_Value", &[&value]),
        Some(value) => words.format("EMEVD_SearchTool_Subject_Both", &[&value, &instruction]),
        None if instruction.is_empty() => return Ok(None),
        None => words.format("EMEVD_SearchTool_Subject_Instruction", &[&instruction]),
    };
    cx.title(words.get("EMEVD_SearchTool_Header"));
    let wanted =
        Query { value: query.value, instruction: Some(instruction.to_owned()), match_floats: query.match_floats };
    let found = scan(cx, view, query.scope, |data, at| {
        let hits = search(data.layouts(at.content), at.event.event(), &wanted);
        Ok(hits.into_iter().map(|hit| Found { line: at.event.lines()[hit.line], what: hit.what }).collect())
    })?;
    cx.uncancellable().edit(|project| {
        let state = SearchState { run: project.new_id(), subject, found: found.len() };
        of_view_mut(project, view)?.search = Some(Last { state: state.clone(), found });
        Ok(Some(state))
    })
}

/// `emevd/search` with `{ view, run }`. Cells: where, and which argument. A click goes there.
struct Results;

fn found(project: &Project, args: ListArgs) -> &[Found] {
    let last = last(project, args.view).filter(|last| Some(last.state.run) == args.run);
    last.map(|last| last.found.as_slice()).unwrap_or_default()
}

impl ListSource for Results {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let found = found(project, parsed(args)?);
        // Lines that were deleted come back with an undo
        let rows: Vec<_> = found.iter().map(|found| found.line).collect();
        Ok(ListContent { docs: docs_of(EmevdData::of(project)?, rows.iter().copied()), rows })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        found_rows(project, args.view, found(project, args), ids)
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        show_clicked(project, parsed::<ListArgs>(args)?.view, &selection)
    }
}
