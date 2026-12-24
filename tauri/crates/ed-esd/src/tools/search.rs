//! Search (`EsdSearchTool.cs`): every use of a value in the container of a view or in all.

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{clicked, parsed, words, Tools};
use crate::esd_core::bank::{open, EsdBank, EsdFile};
use crate::esd_core::catalog::CallDef;
use crate::esd_core::layout::machine_label;
use crate::esd_core::search::{find, Hit, Usage};
use crate::ui::{find_block, BlockAt, EsdViews, OfView, Roles};

pub(super) fn register(r: &mut Registry) {
    r.task("esd/search/run", |cx: TaskContext, args: RunSearch| run(&cx, args));
    r.query("esd/search/state", |project, args: OfView| Ok(last(project, args.view).map(|last| last.state.clone())));
    r.query("esd/search/asked", |project, (): ()| {
        Ok(project.parts.get::<Tools>().ok().and_then(|tools| tools.asked.clone()))
    });
    // For the page, which starts it then
    r.edit("esd/search/take", |project, (): ()| Ok(project.parts.get_or_default::<Tools>().asked.take()));
    r.list("esd/search", Arc::new(Results));
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "RunEsdSearch")]
pub struct RunSearch {
    pub view: u32,
    /// A whole number, as text.
    pub value: String,
    /// Only where the value is an event flag.
    pub flags_only: bool,
    /// Or else only the binder or file that the view shows.
    pub all_files: bool,
}

/// What a view found last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdSearchState")]
pub struct SearchState {
    /// For the list `esd/search`. Each search has another.
    pub run: u32,
    pub value: String,
    pub found: usize,
    /// The binders and loose files that were looked through.
    pub files: usize,
}

pub(super) struct Last {
    state: SearchState,
    found: Vec<Found>,
}

struct Found {
    container: DocId,
    file: u32,
    machine: i64,
    at: BlockAt,
    /// The call and the argument.
    what: String,
}

fn last(project: &Project, view: u32) -> Option<&Last> {
    project.parts.get::<Tools>().ok()?.searches.get(&view)
}

/// Containers that aren't read yet are read. One that can't be is left out: the list of files says why.
fn run(cx: &TaskContext, args: RunSearch) -> Result<SearchState> {
    let RunSearch { view, value, flags_only, all_files } = args;
    let words = cx.shared().get::<Localization>();
    let value: i64 =
        value.trim().parse().map_err(|_| AppError::invalid(words.format("ESD_Properties_Not_An_Int", &[&value])))?;
    cx.title(words.get("ESD_SearchTool_Header"));
    let containers: Vec<_> = cx.read(|project| {
        let shown = EsdViews::of(project, view)?.container(project)?.map(|container| container.doc);
        Ok(match all_files {
            true => project.parts.get::<EsdBank>()?.containers().map(|container| container.doc).collect(),
            false => shown.into_iter().collect(),
        })
    })?;
    let mut found = Vec::new();
    for (done, container) in containers.iter().enumerate() {
        cx.progress(done, containers.len())?;
        if open(cx, *container).is_err() {
            cx.check()?;
            continue;
        }
        cx.read(|project| {
            let bank = project.parts.get::<EsdBank>()?;
            let Ok(container) = bank.container(*container) else { return Ok(()) };
            for file in bank.files_of(container) {
                found.extend(find_in(project, file, value, flags_only)?);
            }
            Ok(())
        })?;
    }
    cx.uncancellable().edit(|project| {
        EsdViews::of(project, view)?;
        let run = project.new_id();
        let state = SearchState { run, value: value.to_string(), found: found.len(), files: containers.len() };
        let last = Last { state: state.clone(), found };
        project.parts.get_or_default::<Tools>().searches.insert(view, last);
        Ok(state)
    })
}

fn find_in(project: &Project, file: &EsdFile, value: i64, flags_only: bool) -> Result<Vec<Found>> {
    let Some(model) = file.model() else { return Ok(Vec::new()) };
    let roles = Roles::new(project, file)?;
    let hits = find(model, value, roles.game(), roles.catalog, flags_only);
    let found = |hit: Hit| Found {
        container: file.container,
        file: file.id,
        machine: hit.machine,
        at: BlockAt { block: hit.block.uid(), state: hit.state },
        what: describe(&roles, file, &hit),
    };
    Ok(hits.into_iter().map(found).collect())
}

/// `GetEventFlag · flag`
fn describe(roles: &Roles, file: &EsdFile, hit: &Hit) -> String {
    let of = |def: Option<&CallDef>, id: String, index: usize| {
        let call = def.and_then(|def| def.name.clone()).unwrap_or(id);
        let arg = def.and_then(|def| def.args.get(index)?.name.clone());
        format!("{call} · {}", arg.unwrap_or_else(|| format!("arg{index}")))
    };
    match hit.usage {
        Usage::CallMachine => roles.words.get("ESD_SearchTool_Hit_Call").to_owned(),
        Usage::Test => roles.words.get("ESD_SearchTool_Hit_Test").to_owned(),
        Usage::FunctionArg { function, index, .. } => {
            of(roles.catalog.and_then(|catalog| catalog.function(function)), format!("f{function}"), index)
        }
        Usage::CommandArg { index, .. } => {
            let crate::esd_core::Block::Command(command) = hit.block else { return String::new() };
            let Some(model) = file.model() else { return String::new() };
            let command = &model[command];
            let def = roles.catalog.and_then(|catalog| catalog.def_of(command));
            of(def, format!("{}:{}", command.bank, command.id), index)
        }
    }
}

/// `esd/search` with `{ view, run }`. The id of a row is its number in the results. Cells: where, and what the value is there.
/// A click goes there.
struct Results;

#[derive(Debug, Clone, Copy, Deserialize)]
struct ListArgs {
    view: u32,
    run: Option<u32>,
}

fn found(project: &Project, args: ListArgs) -> &[Found] {
    let last = last(project, args.view).filter(|last| Some(last.state.run) == args.run);
    last.map(|last| last.found.as_slice()).unwrap_or_default()
}

/// Where a result is now. `None` for a block that was deleted: an undo brings it back.
fn place(project: &Project, found: &Found) -> Option<BlockAt> {
    let bank = project.parts.get::<EsdBank>().ok()?;
    bank.container(found.container).ok().filter(|container| container.files().contains(&found.file))?;
    let model = bank.file(found.file)?.model()?;
    let machine = model.machine(found.machine)?;
    crate::ui::locate(model, machine, found.at)
        .map(|place| place.at())
        .or_else(|| find_block(model, machine, found.at.block))
}

impl ListSource for Results {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let found = found(project, parsed(args)?);
        let mut docs: Vec<_> = found.iter().map(|found| found.container).collect();
        docs.sort_unstable_by_key(|doc| doc.0);
        docs.dedup();
        Ok(ListContent { docs, rows: (0..found.len() as u32).collect() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let (bank, words) = (project.parts.get::<EsdBank>()?, words(project));
        let shown = EsdViews::of(project, args.view)?.shown(project)?;
        let active = shown.and_then(|shown| Some((shown.file.id, shown.machine, shown.selected()?.at().block)));
        let row = |id: &u32| {
            let found = found(project, args).get(*id as usize);
            let at = found.and_then(|found| Some((found, place(project, found)?, bank.file(found.file)?)));
            let Some((found, at, file)) = at else { return ListRow::gone(*id) };
            let state = words.format("ESD_States_State_Title", &[&at.state]);
            let place = format!("{} · {} · {state}", file.name, machine_label(found.machine));
            let is_active = active == Some((found.file, found.machine, at.block));
            ListRow { selected: is_active, active: is_active, ..ListRow::new(*id, vec![place, found.what.clone()]) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let found = clicked(&selection).and_then(|row| found(project, args).get(row as usize));
        let to = found.and_then(|found| Some((found.file, found.machine, place(project, found)?)));
        to.map_or(Ok(()), |(file, machine, at)| EsdViews::go(project, args.view, file, machine, Some(at)))
    }
}
