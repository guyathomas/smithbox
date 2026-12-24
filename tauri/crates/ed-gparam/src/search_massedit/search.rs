//! The Search tool, in the file of a view or in all files (`GparamSearchTool.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ErrorCode, ListRow, ListSource, Part, Project, Registry, Result, TaskContext};
use sb_project::vfs::VfsPath;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::found::{Found, Match};
use super::query::{Level, Query, Scope};
use super::rows::{clicked, content, list_row, matching, show, text, Search, Shown};
use super::run::{run, sources};
use super::{parsed, refused};
use crate::ui::GparamViews;

pub(super) fn register(r: &mut Registry) {
    r.task("gparam/search/run", |cx, args: Run| search(&cx, args));
    r.query("gparam/search/state", |project, args: Of| {
        Ok(last(project, args)?.map(|last| SearchState { listed: last.found.matches.len(), ..last.state.clone() }))
    });
    r.query("gparam/search/shown", |project, args: ShownArgs| {
        let last = last(project, args.of)?.filter(|last| last.state.run == args.run);
        Ok(last.map_or(0, |last| last.rows(project, &args.search, args.exact, args.unique).count()))
    });
    r.edit("gparam/search/clear", |project, args: Of| {
        project.parts.get_or_default::<Searches>().last.remove(&args);
        Ok(())
    });
    r.list("gparam/search", Arc::new(Results));
}

/// So many results are listed.
const MOST: usize = 10_000;

/// Where a search looks. A view has one of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(rename = "GparamSearchMode")]
pub enum Mode {
    /// In the file that the view shows.
    Local,
    /// In all files.
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, TS)]
#[ts(rename = "GparamSearchOf")]
pub struct Of {
    pub view: u32,
    pub mode: Mode,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RunGparamSearch")]
pub struct Run {
    pub view: u32,
    pub mode: Mode,
    /// For a local search the selected file, group or field.
    pub scope: Scope,
    pub query: Query,
}

/// The last search of a view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GparamSearchState")]
pub struct SearchState {
    /// For the list `gparam/search`. Each search has another.
    pub run: u32,
    pub query: Query,
    pub scope: Scope,
    /// What was found.
    pub level: Level,
    pub listed: usize,
    /// Whether there are more than those listed.
    pub more: bool,
    /// Whether the user stopped it, so that some may be missing.
    pub cancelled: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "GparamSearchShown")]
pub struct ShownArgs {
    #[serde(flatten)]
    pub of: Of,
    pub run: u32,
    pub search: String,
    pub exact: bool,
    /// Only the first result of each value.
    pub unique: bool,
}

struct Last {
    state: SearchState,
    /// The file that the view showed. The results of a local search are for that one.
    file: Option<VfsPath>,
    mode: Mode,
    found: Found,
}

impl Last {
    fn text(&self, words: &Localization, row: usize) -> String {
        let found_at = self.found.matches[row];
        text(&self.found, words, found_at, self.state.query.value.part, self.mode == Mode::Global)
    }

    /// Those that the list shows.
    fn rows(&self, project: &Project, search: &str, exact: bool, unique: bool) -> impl Iterator<Item = u32> + '_ {
        let words = project.shared.get::<Localization>();
        let mut seen = HashSet::new();
        let mut is_new = move |found_at: Match| {
            let value = self.found.text(found_at, self.state.query.value.part);
            value.is_none_or(|value| seen.insert(value))
        };
        matching(self.found.matches.len(), search, exact, move |row| self.text(&words, row))
            .filter(move |row| !unique || is_new(self.found.matches[*row as usize]))
    }
}

/// What each view found last.
#[derive(Default)]
struct Searches {
    last: HashMap<Of, Last>,
}

impl Part for Searches {}

pub(super) fn forget(project: &mut Project, view: u32) {
    project.parts.get_or_default::<Searches>().last.retain(|of, _| of.view != view);
}

fn last(project: &Project, of: Of) -> Result<Option<&Last>> {
    let Some(last) = project.parts.get::<Searches>().ok().and_then(|searches| searches.last.get(&of)) else {
        return Ok(None);
    };
    let shown = project.parts.get::<GparamViews>()?.get(of.view)?.file();
    Ok((of.mode == Mode::Global || last.file.as_ref() == shown).then_some(last))
}

/// The results take the place of those before, unless a later search was faster. When the user stops it, those that it has
/// found by then stay.
fn search(cx: &TaskContext, args: Run) -> Result<Option<SearchState>> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("EDITOR_Tool_Search"));
    let Run { view, mode, scope, query } = args;
    let scope = if mode == Mode::Global { Scope::AllFiles } else { scope };
    let query = Query { file: if mode == Mode::Global { query.file } else { String::new() }, ..query };
    if !query.has_any() {
        return Ok(None);
    }
    let (id, sources, file) = cx.read(|project| {
        let shown = project.parts.get::<GparamViews>()?.get(view)?;
        Ok((project.new_id(), sources(project, view, scope)?, shown.file().cloned()))
    })?;
    let mut found = Found::default();
    let result = run(cx, &query.filter(), &sources, Some(MOST), &mut found);
    let cancelled = match &result {
        Err(error) if error.code == ErrorCode::Cancelled => true,
        Err(_) => return result.map(|()| None),
        Ok(()) => false,
    };
    let listed = found.matches.len();
    let state = SearchState { run: id, level: query.level(), query, scope, listed, more: found.is_cut, cancelled };
    let last = Last { state: state.clone(), file, mode, found };
    cx.uncancellable().edit(|project| {
        // The view can have been closed meanwhile
        if project.parts.get::<GparamViews>()?.get(view).is_ok() {
            let searches = &mut project.parts.get_or_default::<Searches>().last;
            let of = Of { view, mode };
            if searches.get(&of).is_none_or(|last| last.state.run < id) {
                searches.insert(of, last);
            }
        }
        Ok(())
    })?;
    result.map(|()| Some(state))
}

/// The arguments of the list `gparam/search`. The one cell of a row is its text.
#[derive(Debug, Clone, Deserialize)]
struct ListArgs {
    view: u32,
    mode: Mode,
    run: u32,
    #[serde(flatten)]
    search: Search,
    #[serde(default)]
    unique: bool,
}

struct Results;

impl Results {
    fn last<'a>(project: &'a Project, args: &ListArgs) -> Result<Option<&'a Last>> {
        let last = last(project, Of { view: args.view, mode: args.mode })?;
        Ok(last.filter(|last| last.state.run == args.run))
    }
}

impl ListSource for Results {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let Some(last) = Self::last(project, &args)? else { return Ok(ListContent::default()) };
        Ok(content(last.rows(project, &args.search.search, args.search.exact, args.unique)))
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let Some(last) = Self::last(project, &args)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let words = project.shared.get::<Localization>();
        let row = |id: &u32| {
            let found_at = last.found.matches.get(*id as usize);
            let row = found_at.map(|found_at| (*found_at, last.text(&words, *id as usize)));
            list_row(project, args.view, &last.found, *id, row)
        };
        ids.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let target = Self::last(project, &args)?.and_then(|last| {
            let found_at = last.found.matches.get(clicked(&selection)?)?;
            Some(Shown::new(&last.found, *found_at))
        });
        show(project, args.view, target)
    }
}

/// Why a scope can't be used: nothing is selected for it.
pub(super) fn nothing_selected(project: &Project, scope: Scope) -> sb_contract::AppError {
    refused(
        project,
        match scope {
            Scope::SelectedValues => "GPARAM_MassEditTool_Scope_No_Values",
            Scope::SelectedField => "GPARAM_SearchTool_No_Field",
            Scope::SelectedGroup => "GPARAM_SearchTool_No_Group",
            Scope::SelectedFile | Scope::AllFiles => "GPARAM_SearchTool_No_File",
        },
    )
}
