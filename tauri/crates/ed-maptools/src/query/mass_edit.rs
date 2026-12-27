//! Mass Edit: finds objects and changes or deletes them (`MsbMassEditTool`, `MsbMassEditApplier`).
//!
//! What will happen is worked out first and shown. In the maps that are loaded it is then one step of the view's history.
//! Those that aren't are written to the project, and there is no way back.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use ed_map::actions::{delete, set_fields};
use ed_map::session::{hold_closed, ClosedMaps, MapSession, NewValue, TaskMaps, ViewData};
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_maps::query_core::{self, EditStep, MassEditFilter, PlannedChange, QueryMatch, Random};
use sb_project::vfs::WriteOptions;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::plan::{editable_fields, EditableField, Made, Planned};
use super::rows::{clicked, content, jump, labelled, list_row, Marked, Search};
use super::scope::{sources, Moment, OfView, Reading, Scope};
use super::search::log_failed;
use super::{parsed, refused};

pub(super) fn register(r: &mut Registry) {
    r.task("map/mass-edit/find", |cx, args: Find| find(&cx, args));
    r.query("map/mass-edit/state", |project, args: OfView| state(project, args.view));
    r.query("map/mass-edit/shown", |project, args: Shown| {
        let Some(work) = work(project, args.view)? else { return Ok(0) };
        let search = Search { search: args.search, exact: args.exact };
        Ok(search.rows(work.found.matches.len(), |row| work.found.text(row)).len())
    });
    r.edit("map/mass-edit/clear", |project, args: OfView| {
        *ViewData::get_or_default::<Works>(project, args.view)? = Works(None);
        Ok(())
    });
    r.edit("map/mass-edit/plan", make_plan);
    r.task("map/mass-edit/apply", |cx, args: Apply| apply(&cx, args));
    r.task("map/mass-edit/delete", |cx, args: Delete| delete_found(&cx, args));
    r.list("map/mass-edit/matches", Arc::new(Rows::Matches));
    r.list("map/mass-edit/changes", Arc::new(Rows::Changes));
    r.list("map/mass-edit/skips", Arc::new(Rows::Skips));
}

/// What was found last in a view, and what is to happen with it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapMassEditState")]
pub struct MassEditState {
    pub found: Option<FoundState>,
    pub plan: Option<Planned>,
    /// What was done since the last search. What was found is out of date then.
    pub applied: Option<Applied>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapMassEditFound")]
pub struct FoundState {
    /// For the list `map/mass-edit/matches`.
    pub id: u32,
    pub scope: Scope,
    pub filter: MassEditFilter,
    pub matches: usize,
    pub maps: usize,
    /// The maps among them that no view has.
    pub unloaded: Vec<String>,
    /// Whether other objects are selected now than those that were looked through.
    pub stale: bool,
    pub fields: Vec<EditableField>,
    /// The maps that couldn't be read.
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapMassEditAction")]
pub enum MassEditAction {
    Edit,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapMassEditApplied")]
pub struct Applied {
    pub action: MassEditAction,
    pub count: usize,
    /// How many were left alone, because they were changed or deleted since they were found.
    pub stale: usize,
    /// How many were left alone, because another view has their map.
    pub other_view: usize,
    /// How many maps were written that no view has.
    pub written: usize,
    /// Those that couldn't be written, and are as they were.
    pub failed: Vec<FailedMap>,
    /// Whether loaded maps were changed, which are kept once they are saved.
    pub unsaved: bool,
    /// Whether the user stopped it, so that some maps are as they were.
    pub cancelled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FailedMassEditMap")]
pub struct FailedMap {
    pub map: String,
    pub error: String,
}

struct Found {
    id: u32,
    scope: Scope,
    filter: MassEditFilter,
    at: Moment,
    matches: Vec<QueryMatch>,
    maps: BTreeSet<String>,
    fields: Vec<EditableField>,
    failed: Vec<String>,
}

impl Found {
    fn has_maps(&self) -> bool {
        self.scope != Scope::SelectedMap
    }

    fn text(&self, row: usize) -> String {
        labelled(&self.matches[row], &self.matches[row].label, self.has_maps())
    }
}

/// A task takes a copy, so that the view isn't held while it writes maps.
#[derive(Clone)]
struct Work {
    found: Arc<Found>,
    made: Option<Arc<Made>>,
    applied: Option<Applied>,
}

#[derive(Default)]
struct Works(Option<Work>);

/// What was found in the map that a view shows is for that map.
fn work(project: &Project, view: u32) -> Result<Option<&Work>> {
    let Some(work) = ViewData::get::<Works>(project, view)?.and_then(|works| works.0.as_ref()) else {
        return Ok(None);
    };
    let is_of_map = work.found.at.map == Moment::now(project, view, work.found.scope)?.map;
    Ok(is_of_map.then_some(work))
}

/// The maps that no view has.
fn unloaded(project: &Project, maps: &BTreeSet<String>) -> Result<Vec<String>> {
    let session = project.parts.get::<MapSession>()?;
    Ok(maps.iter().filter(|map| session.find(map).is_none()).cloned().collect())
}

fn state(project: &Project, view: u32) -> Result<MassEditState> {
    let Some(Work { found, made, applied }) = work(project, view)? else { return Ok(MassEditState::default()) };
    let state = FoundState {
        id: found.id,
        scope: found.scope,
        filter: found.filter.clone(),
        matches: found.matches.len(),
        maps: found.maps.len(),
        unloaded: unloaded(project, &found.maps)?,
        stale: is_stale(project, view, found)?,
        fields: found.fields.clone(),
        failed: found.failed.clone(),
    };
    let plan = match made {
        Some(made) => Some(Planned { unloaded: unloaded(project, &made.maps)?, ..made.planned.clone() }),
        None => None,
    };
    Ok(MassEditState { found: Some(state), plan, applied: applied.clone() })
}

fn is_stale(project: &Project, view: u32, found: &Found) -> Result<bool> {
    Ok(Moment::now(project, view, found.scope)? != found.at)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapMassEditFind")]
pub struct Find {
    pub view: u32,
    pub scope: Scope,
    pub filter: MassEditFilter,
}

/// What was found before is gone as soon as it begins, and stays so when it is stopped: an edit is for all there is.
fn find(cx: &TaskContext, args: Find) -> Result<MassEditState> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("MAP_MassEditTool_Header"));
    let Find { view, scope, filter } = args;
    let filter = MassEditFilter { map: if scope == Scope::AllMaps { filter.map } else { String::new() }, ..filter };
    let (id, sources, at, reading) = cx.edit(|project| {
        ViewData::get_or_default::<Works>(project, view)?.0 = None;
        let sources = sources(project, view, scope)?;
        Ok((project.new_id(), sources, Moment::now(project, view, scope)?, Reading::of(project)?))
    })?;
    let only: Option<HashSet<u32>> = (scope == Scope::SelectedObjects).then(|| at.objects.clone());
    let maps = TaskMaps::new(cx, Some(view));
    let mut matches = Vec::new();
    // Every match is kept, as the edit is for all of them
    let summary = query_core::search(&reading.access(&maps), &*filter.filter(only), &sources, 0, cx, &mut |found| {
        matches.push(found);
    })?;
    let fields = editable_fields(&matches);
    let maps = matches.iter().map(|found| &found.map.name).collect::<BTreeSet<_>>().into_iter().cloned().collect();
    let failed = log_failed(&words, &summary.failed);
    cx.edit(|project| {
        let works = ViewData::get_or_default::<Works>(project, view)?;
        if works.0.as_ref().is_none_or(|work| work.found.id < id) {
            let found = Found { id, scope, filter, at, matches, maps, fields, failed };
            works.0 = Some(Work { found: Arc::new(found), made: None, applied: None });
        }
        state(project, view)
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapMassEditPlan")]
pub struct MakePlan {
    pub view: u32,
    /// Those with a field.
    pub steps: Vec<EditStep>,
}

/// Works out what would happen. There is no plan without a step, and none after something was done.
fn make_plan(project: &mut Project, args: MakePlan) -> Result<MassEditState> {
    let MakePlan { view, steps } = args;
    let made = match work(project, view)? {
        Some(Work { applied: None, found, .. }) if !steps.is_empty() => {
            let plan = query_core::plan(&found.matches, &steps, &mut Random::new());
            let text = sb_core::app_host::text(&project.shared);
            Some(Arc::new(Made::new(project.new_id(), steps, plan, &found.matches, &text)))
        }
        _ => None,
    };
    if let Some(work) = &mut ViewData::get_or_default::<Works>(project, view)?.0 {
        work.made = made;
    }
    state(project, view)
}

/// What was found, unless something was done with it already or something else is selected.
fn fresh(project: &Project, view: u32) -> Result<Work> {
    let work = work(project, view)?.filter(|work| work.applied.is_none() && !work.found.matches.is_empty());
    let work = work.ok_or_else(|| refused(project, "MAP_MassEditTool_Changes_Stale"))?;
    if is_stale(project, view, &work.found)? {
        return Err(refused(project, "MAP_MassEditTool_Changes_Stale"));
    }
    Ok(work.clone())
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MapMassEditApply")]
pub struct Apply {
    pub view: u32,
    /// The id of the plan that the user sees. Another one can have been made since.
    pub plan: u32,
}

/// Does what was planned.
fn apply(cx: &TaskContext, args: Apply) -> Result<MassEditState> {
    let Apply { view, plan } = args;
    let (found, made, reading, held) = begin(cx, |project| {
        let Work { found, made, .. } = fresh(project, view)?;
        let made = made.filter(|made| made.planned.id == plan);
        let made = made.ok_or_else(|| refused(project, "MAP_MassEditTool_Changes_Stale"))?;
        let held = hold(project, &made.maps)?;
        Ok((found, made, Reading::of(project)?, held))
    })?;
    let maps = TaskMaps::new(cx, Some(view));
    let write = write_options(&reading);
    let done = query_core::apply_edit(&reading.access(&maps), &found.matches, &made.plan, &write, cx);
    drop(held);
    finish(cx, view, &found, MassEditAction::Edit, done)
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MapMassEditDelete")]
pub struct Delete {
    pub view: u32,
    /// The id of what the user sees. Something else can have been found since.
    pub found: u32,
}

/// Deletes what was found.
fn delete_found(cx: &TaskContext, args: Delete) -> Result<MassEditState> {
    let Delete { view, found } = args;
    let (found, reading, held) = begin(cx, |project| {
        let work = fresh(project, view)?;
        if work.found.id != found {
            return Err(refused(project, "MAP_MassEditTool_Changes_Stale"));
        }
        let held = hold(project, &work.found.maps)?;
        Ok((work.found, Reading::of(project)?, held))
    })?;
    let maps = TaskMaps::new(cx, Some(view));
    let done = query_core::apply_delete(&reading.access(&maps), &found.matches, &write_options(&reading), cx);
    drop(held);
    finish(cx, view, &found, MassEditAction::Delete, done)
}

/// The maps that will be written can't be loaded until that is done.
fn hold(project: &mut Project, maps: &BTreeSet<String>) -> Result<ClosedMaps> {
    let closed = unloaded(project, maps)?.into_iter().collect();
    hold_closed(project, closed)
}

fn begin<R>(cx: &TaskContext, read: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
    cx.title(cx.shared().get::<Localization>().get("MAP_MassEditTool_Header"));
    cx.edit(|project| {
        // A value that is still being dragged isn't one of the map
        project.take_back()?;
        read(project)
    })
}

fn write_options(reading: &Reading) -> WriteOptions {
    let settings = &reading.settings.project;
    WriteOptions { prev: settings.Project_Enable_Backup_Saves, backup: settings.Project_Enable_Comprehensive_Backups }
}

/// Does what is left for the maps that are loaded, as one step, and tells what was done.
fn finish(
    cx: &TaskContext,
    view: u32,
    found: &Found,
    action: MassEditAction,
    done: query_core::Applied,
) -> Result<MassEditState> {
    // Other maps can have been written by now, and that has to be told
    cx.uncancellable().edit(|project| {
        project.take_back()?;
        let words = project.shared.get::<Localization>();
        let mut applied = Applied {
            action,
            count: done.applied,
            stale: done.stale,
            other_view: done.other_view,
            written: done.written.len(),
            failed: Vec::new(),
            unsaved: false,
            cancelled: done.cancelled,
        };
        for failed in &done.failed {
            tracing::error!("{} {}", words.format("MAP_MassEditTool_Write_Failed", &[&failed.map]), failed.error);
            applied.failed.push(FailedMap { map: failed.map.clone(), error: failed.error.message.clone() });
        }
        let session = project.parts.get::<MapSession>()?;
        let step = match action {
            MassEditAction::Edit => {
                let mut values = Vec::new();
                for edit in &done.edits {
                    // It can have changed in the moment since
                    let fields = session.map_of(edit.entity).ok().and_then(|map| map.fields(edit.entity));
                    let is_same = fields.is_some_and(|fields| {
                        edit.changes
                            .iter()
                            .all(|change| sb_fields::get(fields, &change.path).is_ok_and(|now| now == change.old))
                    });
                    if !is_same {
                        applied.stale += 1;
                        applied.count -= 1;
                        continue;
                    }
                    for change in &edit.changes {
                        let value = change.new.clone();
                        values.push(NewValue { object: edit.entity, path: change.path.parse()?, value });
                    }
                }
                set_fields(project, values)
            }
            MassEditAction::Delete => {
                let is_there = |object: &u32| session.map_of(*object).is_ok();
                let objects: Vec<u32> = done.deletions.iter().map(|delete| delete.entity).filter(is_there).collect();
                applied.stale += done.deletions.len() - objects.len();
                applied.count -= done.deletions.len() - objects.len();
                delete(project, &objects, false)
            }
        };
        if let Some(step) = step? {
            step.run(project)?;
            applied.unsaved = true;
        }
        let counts = [applied.count, applied.stale, applied.written, applied.failed.len()];
        let [count, stale, written, failed] = &counts;
        tracing::info!("{}", words.format("MAP_MassEditTool_Applied_Log", &[count, stale, written, failed]));
        if let Some(work) = ViewData::get_or_default::<Works>(project, view)?.0.as_mut() {
            if work.found.id == found.id {
                work.made = None;
                work.applied = Some(applied);
            }
        }
        state(project, view)
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapMassEditShown")]
pub struct Shown {
    pub view: u32,
    pub search: String,
    pub exact: bool,
}

/// The arguments of the lists. Each is about one search or plan, by its id.
#[derive(Debug, Clone, Deserialize)]
struct ListArgs {
    view: u32,
    id: u32,
    /// For `map/mass-edit/skips`: which of the reasons.
    #[serde(default)]
    reason: usize,
    #[serde(flatten)]
    search: Search,
}

enum Rows {
    /// `map/mass-edit/matches`: the objects that were found.
    Matches,
    /// `map/mass-edit/changes`: what the plan does.
    Changes,
    /// `map/mass-edit/skips`: what it leaves alone for one reason.
    Skips,
}

/// What the rows of a list are about.
enum Listed<'a> {
    Matches,
    Changes(&'a [PlannedChange]),
    Skips(&'a [usize]),
}

struct Content<'a> {
    found: &'a Found,
    listed: Listed<'a>,
    text: sb_project::vfs::Text,
}

impl Content<'_> {
    fn count(&self) -> usize {
        match &self.listed {
            Listed::Matches => self.found.matches.len(),
            Listed::Changes(changes) => changes.len(),
            Listed::Skips(skips) => skips.len(),
        }
    }

    fn found(&self, row: usize) -> Option<&QueryMatch> {
        let index = match &self.listed {
            Listed::Matches => row,
            Listed::Changes(changes) => changes.get(row)?.found,
            Listed::Skips(skips) => *skips.get(row)?,
        };
        self.found.matches.get(index)
    }

    fn text(&self, row: usize) -> String {
        let label = |index: usize| {
            let found = &self.found.matches[index];
            labelled(found, &found.entry.label(&self.text), self.found.has_maps())
        };
        match &self.listed {
            Listed::Matches => self.found.text(row),
            Listed::Changes(changes) => {
                let change = &changes[row];
                let (path, old, new) = (&change.field.path, change.old_text(), change.new_text());
                format!("{}  {path}: {old} -> {new}", label(change.found))
            }
            Listed::Skips(skips) => label(skips[row]),
        }
    }
}

impl Rows {
    fn content<'a>(&self, project: &'a Project, args: &ListArgs) -> Result<Option<Content<'a>>> {
        let Some(Work { found, made, .. }) = work(project, args.view)? else { return Ok(None) };
        let made = made.as_ref().filter(|made| made.planned.id == args.id);
        let listed = match self {
            Self::Matches => (found.id == args.id).then_some(Listed::Matches),
            Self::Changes => made.map(|made| Listed::Changes(&made.plan.changes)),
            Self::Skips => made.and_then(|made| made.skipped.get(args.reason)).map(|skips| Listed::Skips(skips)),
        };
        let text = sb_core::app_host::text(&project.shared);
        Ok(listed.map(|listed| Content { found, listed, text }))
    }
}

impl ListSource for Rows {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let Some(of) = self.content(project, &args)? else { return Ok(ListContent::default()) };
        Ok(content(args.search.rows(of.count(), |row| of.text(row))))
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let Some(of) = self.content(project, &args)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let marked = Marked::new(project, args.view)?;
        let row = |id: &u32| {
            let row = of.found(*id as usize).map(|found| (found, of.text(*id as usize)));
            list_row(*id, row, &marked)
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let of = self.content(project, &args)?;
        let found = of.as_ref().and_then(|of| of.found(clicked(&selection)?));
        let Some((map, entry)) = found.map(|found| (found.map.clone(), found.entry.clone())) else { return Ok(()) };
        jump(project, args.view, &map.name, &entry)
    }
}
