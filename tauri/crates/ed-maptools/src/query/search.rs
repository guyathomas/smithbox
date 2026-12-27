//! The tool Search, in the loaded maps or in all (`MsbSearchTool.cs`).

use std::sync::Arc;

use ed_map::session::{TaskMaps, ViewData};
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ErrorCode, ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_maps::query_core::{self, Query, QueryMatch};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::parsed;
use super::rows::{clicked, content, jump, labelled, list_row, Marked, Search};
use super::scope::{sources, Moment, Reading, Scope};

pub(super) fn register(r: &mut Registry) {
    r.task("map/search/run", |cx, args: Run| run(&cx, args));
    r.query("map/search/state", |project, args: Of| Ok(last(project, args)?.map(|last| last.state.clone())));
    r.query("map/search/shown", |project, args: Shown| Ok(shown(project, &args)?.map_or(0, |(_, rows)| rows.len())));
    r.query("map/search/text", |project, args: Shown| {
        let Some((last, rows)) = shown(project, &args)? else { return Ok(String::new()) };
        Ok(rows.into_iter().map(|row| last.text(row as usize)).collect::<Vec<_>>().join("\n"))
    });
    r.edit("map/search/clear", |project, args: Of| {
        ViewData::get_or_default::<Searches>(project, args.view)?.0[args.mode as usize] = None;
        Ok(())
    });
    r.list("map/search", Arc::new(Results));
}

/// The results stop here, as a value such as 0 is found in nearly every object.
const MOST: usize = 10_000;

/// Where a search looks. A view has one of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MapSearchMode")]
pub enum SearchMode {
    /// In the map that the view shows, or in all that are loaded in it.
    Local,
    /// In all maps.
    Global,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MapSearchOf")]
pub struct Of {
    pub view: u32,
    pub mode: SearchMode,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RunMapSearch")]
pub struct Run {
    pub view: u32,
    pub mode: SearchMode,
    /// For a local search the map that is shown or the loaded ones.
    pub scope: Scope,
    pub query: Query,
}

/// The last search of a view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapSearchState")]
pub struct SearchState {
    /// For the list `map/search`. Each search has another.
    pub run: u32,
    pub query: Query,
    pub scope: Scope,
    pub listed: usize,
    /// Whether there are more than those listed.
    pub more: bool,
    /// Whether the user stopped it, so that some may be missing.
    pub cancelled: bool,
    /// The maps that couldn't be read.
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapSearchShown")]
pub struct Shown {
    #[serde(flatten)]
    #[ts(flatten)]
    pub of: Of,
    pub run: u32,
    pub search: String,
    pub exact: bool,
}

struct Last {
    state: SearchState,
    at: Moment,
    found: Vec<QueryMatch>,
}

impl Last {
    fn text(&self, row: usize) -> String {
        labelled(&self.found[row], &self.found[row].label, self.state.scope != Scope::SelectedMap)
    }

    fn rows(&self, search: &Search) -> Vec<u32> {
        search.rows(self.found.len(), |row| self.text(row))
    }
}

/// What a view found last, by [`SearchMode`].
#[derive(Default)]
struct Searches([Option<Last>; 2]);

/// The results of a search in one map are for that map.
fn last(project: &Project, of: Of) -> Result<Option<&Last>> {
    let searches = ViewData::get::<Searches>(project, of.view)?;
    let Some(last) = searches.and_then(|searches| searches.0[of.mode as usize].as_ref()) else { return Ok(None) };
    Ok((Moment::now(project, of.view, last.state.scope)? == last.at).then_some(last))
}

fn shown<'a>(project: &'a Project, args: &Shown) -> Result<Option<(&'a Last, Vec<u32>)>> {
    let last = last(project, args.of)?.filter(|last| last.state.run == args.run);
    let search = Search { search: args.search.clone(), exact: args.exact };
    Ok(last.map(|last| (last, last.rows(&search))))
}

/// The results take the place of those before, unless a later search was faster. When the user stops it, those that it has
/// found by then stay.
fn run(cx: &TaskContext, args: Run) -> Result<Option<SearchState>> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("EDITOR_Tool_Search"));
    let Run { view, mode, scope, query } = args;
    let scope = match mode {
        SearchMode::Global => Scope::AllMaps,
        SearchMode::Local => scope.clamp(Scope::SelectedMap, Scope::LoadedMaps),
    };
    // Only a search in all maps is narrowed down by map
    let query = Query { map: if scope == Scope::AllMaps { query.map } else { String::new() }, ..query };
    if !query.has_any() {
        return Ok(None);
    }
    let (id, sources, at, reading) = cx.read(|project| {
        let sources = sources(project, view, scope)?;
        Ok((project.new_id(), sources, Moment::now(project, view, scope)?, Reading::of(project)?))
    })?;
    let maps = TaskMaps::new(cx, Some(view));
    let mut found = Vec::new();
    let result =
        query_core::search(&reading.access(&maps), &*query.filter(), &sources, MOST, cx, &mut |new| found.push(new));
    let (more, cancelled, failed) = match &result {
        Err(error) if error.code == ErrorCode::Cancelled => (false, true, Vec::new()),
        Err(_) => return result.map(|_| None),
        Ok(summary) => (summary.truncated, false, log_failed(&words, &summary.failed)),
    };
    let state = SearchState { run: id, query, scope, listed: found.len(), more, cancelled, failed };
    let last = Last { state: state.clone(), at, found };
    cx.uncancellable().edit(|project| {
        // The view can have been closed meanwhile
        if let Ok(searches) = ViewData::get_or_default::<Searches>(project, view) {
            let place = &mut searches.0[mode as usize];
            if place.as_ref().is_none_or(|last| last.state.run < id) {
                *place = Some(last);
            }
        }
        Ok(())
    })?;
    result.map(|_| Some(state))
}

/// Gives the names of the maps.
pub(super) fn log_failed(words: &Localization, failed: &[query_core::MapFailure]) -> Vec<String> {
    for failed in failed {
        tracing::error!("{} {}", words.format("MAP_SearchTool_Map_Failed", &[&failed.map]), failed.error);
    }
    failed.iter().map(|failed| failed.map.clone()).collect()
}

/// The arguments of the list `map/search`. The cells of a row are its text and the name that the map is known by.
#[derive(Debug, Clone, Deserialize)]
struct ListArgs {
    view: u32,
    mode: SearchMode,
    run: u32,
    #[serde(flatten)]
    search: Search,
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
        Ok(content(Self::last(project, &args)?.map(|last| last.rows(&args.search)).unwrap_or_default()))
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let Some(last) = Self::last(project, &args)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let marked = Marked::new(project, args.view)?;
        let row = |id: &u32| {
            let found = last.found.get(*id as usize).map(|found| (found, last.text(*id as usize)));
            list_row(*id, found, &marked)
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let found = Self::last(project, &args)?.and_then(|last| last.found.get(clicked(&selection)?));
        let Some((map, entry)) = found.map(|found| (found.map.clone(), found.entry.clone())) else { return Ok(()) };
        jump(project, args.view, &map.name, &entry)
    }
}
