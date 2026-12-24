//! Global Text Search (`GlobalTextSearch.cs`): `text/search` with what a view found last.

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{DocId, ListRow, ListSource, Part, Project, Registry, Result, TaskContext};
use sb_settings::json::{self, Encoder};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{entry_row, first_line, parsed, platform, read_all, show_clicked, Names};
use crate::text_core::{searched, Hit, Search, SearchIn, SearchMatch, TextBanks, TextExportEntry, TextExportList};
use crate::ui::{OfView, TextViews};

pub(super) fn register(r: &mut Registry) {
    r.task("text/search/run", |cx, args: RunSearch| run(&cx, args));
    r.query("text/search/state", |project, args: OfView| Ok(last(project, args.view).map(|last| last.state.clone())));
    r.edit("text/search/clear", |project, args: OfView| {
        forget(project, args.view);
        Ok(())
    });
    r.task("text/search/copy", |cx, args: OfView| copy(&cx, args.view));
    r.list("text/search", Arc::new(Results));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "TextSearchQuery")]
pub struct SearchQuery {
    /// A text, not a pattern.
    pub term: String,
    pub within: SearchIn,
    pub by: SearchMatch,
    pub ignore_case: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RunTextSearch")]
pub struct RunSearch {
    pub view: u32,
    pub query: SearchQuery,
}

/// The last search of a view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "TextSearchState")]
pub struct SearchState {
    /// For the list `text/search`. Each search has another.
    pub run: u32,
    pub query: SearchQuery,
    pub found: usize,
}

struct Last {
    state: SearchState,
    hits: Vec<Hit>,
}

#[derive(Default)]
pub(super) struct Searches(HashMap<u32, Last>);

impl Part for Searches {}

pub(super) fn forget(project: &mut Project, view: u32) {
    project.parts.get_or_default::<Searches>().0.remove(&view);
}

fn last(project: &Project, view: u32) -> Option<&Last> {
    project.parts.get::<Searches>().ok()?.0.get(&view)
}

/// The containers to go through, all read. Those that the game doesn't use are left out while the list hides them.
pub(super) fn read_searched(cx: &TaskContext, within: SearchIn) -> Result<Vec<u32>> {
    let containers = cx.read(|project| {
        Ok(searched(project, within, true)?.iter().map(|container| container.id).collect::<Vec<_>>())
    })?;
    read_all(cx, &containers)?;
    Ok(containers)
}

fn run(cx: &TaskContext, args: RunSearch) -> Result<Option<SearchState>> {
    let RunSearch { view, query } = args;
    cx.title(cx.shared().get::<sb_settings::Localization>().get("TEXT_Tools_Text_Search"));
    if query.term.is_empty() {
        return Ok(None);
    }
    let containers = read_searched(cx, query.within)?;
    let search = Search::new(&query.term, query.by, query.ignore_case);
    let mut hits = Vec::new();
    for container in containers {
        cx.check()?;
        hits.extend(cx.read(|project| {
            let container = project.parts.get::<TextBanks>()?.primary.container(container);
            Ok(container.map(|container| search.run(container.fmgs())).unwrap_or_default())
        })?);
    }
    cx.uncancellable().edit(|project| {
        // The view can have been closed meanwhile
        project.parts.get::<TextViews>()?.get(view)?;
        let state = SearchState { run: project.new_id(), query, found: hits.len() };
        project.parts.get_or_default::<Searches>().0.insert(view, Last { state: state.clone(), hits });
        Ok(Some(state))
    })
}

/// The found entries as JSON (`TextExportList`), for other programs. How many there were.
fn copy(cx: &TaskContext, view: u32) -> Result<usize> {
    let list = cx.read(|project| {
        let banks = project.parts.get::<TextBanks>()?;
        let entry = |hit: &Hit| {
            let (fmg, index) = banks.find(hit.entry)?;
            let entry = &fmg.entries()[index];
            Some(TextExportEntry {
                container_name: Some(banks.container_of(fmg.id)?.file.name.to_string()),
                fmg_name: Some(fmg.name.clone()),
                entry_id: entry.id,
                entry_text: entry.text.clone(),
            })
        };
        let hits = last(project, view).map(|last| last.hits.as_slice()).unwrap_or_default();
        Ok(hits.iter().filter_map(entry).collect::<Vec<_>>())
    })?;
    let count = list.len();
    if count > 0 {
        let list = TextExportList { entries: Some(list) };
        platform(cx)?.write_clipboard(&json::to_string(&list, Encoder::Relaxed)?)?;
    }
    Ok(count)
}

/// `text/search` with `{ view, run }`. The cells of a row are where the entry is and the first line of its text, as it is now.
struct Results;

#[derive(Debug, Clone, Copy, Deserialize)]
pub(super) struct ListArgs {
    pub view: u32,
    pub run: u32,
}

/// The FMGs of some hits, whose changes change the rows.
pub(super) fn docs(fmgs: impl Iterator<Item = DocId>) -> Vec<DocId> {
    let mut docs: Vec<_> = fmgs.collect();
    docs.sort_unstable_by_key(|doc| doc.0);
    docs.dedup();
    docs
}

impl ListSource for Results {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let last = last(project, args.view).filter(|last| last.state.run == args.run);
        let hits = last.map(|last| last.hits.as_slice()).unwrap_or_default();
        Ok(ListContent { rows: hits.iter().map(|hit| hit.entry).collect(), docs: docs(hits.iter().map(|hit| hit.fmg)) })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let banks = project.parts.get::<TextBanks>()?;
        let is_wide = last(project, args.view).is_some_and(|last| last.state.query.within == SearchIn::AllLanguages);
        let mut names = Names::new(project);
        let row = |entry: &u32| {
            let found = banks.find(*entry);
            let found = found.and_then(|(fmg, index)| Some((banks.container_of(fmg.id)?, fmg, index)));
            let Some((container, fmg, index)) = found else { return Ok(ListRow::gone(*entry)) };
            let own = &fmg.entries()[index];
            let cells = vec![names.entry(container, fmg, own.id, is_wide)?, first_line(own.text.as_deref())];
            entry_row(project, args.view, *entry, cells)
        };
        ids.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        show_clicked(project, parsed::<ListArgs>(args)?.view, &selection)
    }
}
