//! The Search tool, in the shown model, its file or all models (`ModelSearchTool.cs`).

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{DocId, ErrorCode, ListRow, ListSource, Part, Project, Registry, Result, TaskContext};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::found::Found;
use super::parsed;
use super::query::{Query, Scope};
use super::rows::{clicked, content, list_row, matching, show, Search, Shown};
use super::run::{run, targets};
use crate::model_core::{ModelBank, ModelList, ModelViews};

pub(super) fn register(r: &mut Registry) {
    r.task("model/search/run", |cx, args: Run| search(&cx, args));
    r.query("model/search/state", |project, args: Of| Ok(last(project, args)?.map(|last| last.state.clone())));
    r.query("model/search/shown", |project, args: ShownArgs| {
        let last = last(project, args.of)?.filter(|last| last.state.run == args.run);
        Ok(last.map_or(0, |last| last.rows(&args.search, args.exact).count()))
    });
    r.edit("model/search/clear", |project, args: Of| {
        project.parts.get_or_default::<Searches>().last.remove(&args);
        Ok(())
    });
    r.list("model/search", Arc::new(Results));
}

/// So many results are listed.
const MOST: usize = 10_000;

/// Where a search looks. A view has one of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(rename = "ModelSearchMode")]
pub enum Mode {
    /// In the model that the view shows, or in all of its file.
    Local,
    /// In all models.
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, TS)]
#[ts(rename = "ModelSearchOf")]
pub struct Of {
    pub view: u32,
    pub mode: Mode,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RunModelSearch")]
pub struct Run {
    pub view: u32,
    pub mode: Mode,
    /// For a local search the model or its file.
    pub scope: Scope,
    /// For a global search: the only list to look in.
    pub list: Option<ModelList>,
    pub query: Query,
}

/// The last search of a view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelSearchState")]
pub struct SearchState {
    /// For the list `model/search`. Each search has another.
    pub run: u32,
    pub query: Query,
    pub scope: Scope,
    pub list: Option<ModelList>,
    pub listed: usize,
    /// Whether there are more than those listed.
    pub more: bool,
    /// Whether the user stopped it, so that some may be missing.
    pub cancelled: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ModelSearchShown")]
pub struct ShownArgs {
    #[serde(flatten)]
    pub of: Of,
    pub run: u32,
    pub search: String,
    pub exact: bool,
}

struct Last {
    state: SearchState,
    /// The file and the model that the view showed. The results of a local search are for these.
    at: Option<(u32, DocId)>,
    found: Found,
}

impl Last {
    fn text(&self, row: usize) -> String {
        let scope = self.state.scope;
        self.found.text(&self.found.matches[row], scope >= Scope::CurrentFile, scope == Scope::AllModels)
    }

    /// Those that the list shows.
    fn rows(&self, search: &str, exact: bool) -> impl Iterator<Item = u32> + '_ {
        matching(self.found.matches.len(), search, exact, |row| self.text(row))
    }

    /// Whether the results are about what the view shows. While it loads another model of the file they stay.
    fn is_of_view(&self, project: &Project, view: u32) -> Result<bool> {
        let Some((file, model)) = self.at.filter(|_| self.state.scope != Scope::AllModels) else { return Ok(true) };
        let now = shown(project, view)?;
        if self.state.scope == Scope::CurrentFile {
            let loading = project.parts.get::<ModelViews>()?.get(view)?.loading().map(|loading| loading.container);
            return Ok(now.map(|now| now.0).or(loading) == Some(file));
        }
        Ok(now == Some((file, model)))
    }
}

/// The file and the model that a view shows.
pub(super) fn shown(project: &Project, view: u32) -> Result<Option<(u32, DocId)>> {
    let bank = project.parts.get::<ModelBank>()?;
    let model = project.parts.get::<ModelViews>()?.get(view)?.model();
    Ok(model.and_then(|model| Some((bank.doc(model)?.container, model))))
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
    Ok(last.is_of_view(project, of.view)?.then_some(last))
}

/// The results take the place of those before, unless a later search was faster. When the user stops it, those that it has
/// found by then stay.
fn search(cx: &TaskContext, args: Run) -> Result<Option<SearchState>> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("EDITOR_Tool_Search"));
    let Run { view, mode, scope, list, query } = args;
    let (scope, list) = match mode {
        Mode::Global => (Scope::AllModels, list),
        Mode::Local => (scope.clamp(Scope::CurrentModel, Scope::CurrentFile), None),
    };
    // The one model that is shown has no need of a name
    let query = Query { model: if scope == Scope::CurrentModel { String::new() } else { query.model }, ..query };
    if !query.has_any() {
        return Ok(None);
    }
    let (id, targets, at) =
        cx.read(|project| Ok((project.new_id(), targets(project, view, scope, list)?, shown(project, view)?)))?;
    let mut found = Found::default();
    let result = run(cx, &query.filter(), &targets, Some(MOST), false, &mut found);
    let cancelled = match &result {
        Err(error) if error.code == ErrorCode::Cancelled => true,
        Err(_) => return result.map(|()| None),
        Ok(()) => false,
    };
    let state = SearchState { run: id, query, scope, list, listed: found.matches.len(), more: found.is_cut, cancelled };
    let last = Last { state: state.clone(), at, found };
    cx.uncancellable().edit(|project| {
        // The view can have been closed meanwhile
        if project.parts.get::<ModelViews>()?.get(view).is_ok() {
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

/// The arguments of the list `model/search`. The cells of a row are its text and the alias of the file.
#[derive(Debug, Clone, Deserialize)]
struct ListArgs {
    view: u32,
    mode: Mode,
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
        let Some(last) = Self::last(project, &args)? else { return Ok(ListContent::default()) };
        Ok(content(last.rows(&args.search.search, args.search.exact)))
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let Some(last) = Self::last(project, &args)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let row = |id: &u32| {
            let row = last.found.matches.get(*id as usize).map(|found_at| (found_at, last.text(*id as usize)));
            list_row(project, args.view, &last.found, *id, row)
        };
        ids.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let target = Self::last(project, &args)?.and_then(|last| {
            let found_at = last.found.matches.get(clicked(&selection)?)?;
            Some(Shown::new(&last.found, found_at))
        });
        show(project, args.view, target)
    }
}
