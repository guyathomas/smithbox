//! A search keeps its matches, including old values. A preview also keeps every random draw so that
//! Apply uses exactly the numbers that the user inspected. Only closed maps may be written directly.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ed_map::actions;
use ed_map::session::{HeldMaps, MapSession, MapViews, MapWriteClaim, NewValue};
use sb_contract::{AppError, Part, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_maps::meta::MapData;
use sb_maps::query_core::{
    self, all_sources, matched_fields, open_sources, unopened_maps, Applied, EditStep, EditorMaps, MapAccess,
    MassEditFilter, OpenEntry, OpenState, Operator, Plan, QueryMatch, Random,
};
use sb_maps::read::MapInfo;
use sb_project::vfs::WriteOptions;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{with_maps, Hit};

pub(super) fn register(r: &mut Registry) {
    r.task("map/mass/find", |cx, args: MassFind| find(&cx, args));
    r.query("map/mass/matches", matches);
    r.edit("map/mass/preview", preview);
    r.query("map/mass/changes", changes);
    r.task("map/mass/apply", |cx, args: Apply| apply(&cx, args));
    r.edit("map/mass/clear", |project, args: OfSearch| {
        let searches = project.parts.get_or_default::<Searches>();
        if searches.0.get(&args.view).is_some_and(|s| s.id == args.search) {
            searches.0.remove(&args.view);
        }
        Ok(())
    });
}

#[derive(Default)]
struct Searches(HashMap<u32, Search>);
impl Part for Searches {}

struct Search {
    id: u32,
    scope: Selection,
    matches: Arc<Vec<QueryMatch>>,
    preview: Option<Preview>,
}

struct Preview {
    id: u32,
    plan: Option<Plan>,
    unopened: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
enum MassScope {
    SelectedObjects,
    SelectedMap,
    LoadedMaps,
    AllMaps,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Selection {
    Objects(Vec<u32>),
    Map(String),
    All,
}

impl Selection {
    fn current(project: &Project, view: u32, scope: MassScope) -> Result<Self> {
        let view = project.parts.get::<MapViews>()?.get(view)?;
        let maps = project.parts.get::<MapSession>()?;
        match scope {
            MassScope::SelectedObjects => {
                let ids: Vec<_> = view
                    .objects()
                    .iter()
                    .copied()
                    .filter(|id| maps.entity(*id).is_ok_and(|e| e.entry().is_some()))
                    .collect();
                if ids.is_empty() {
                    return Err(AppError::invalid("Select at least one map entry"));
                }
                Ok(Self::Objects(ids))
            }
            MassScope::SelectedMap => {
                Ok(Self::Map(view.map().ok_or_else(|| AppError::invalid("Select a map"))?.to_owned()))
            }
            _ => Ok(Self::All),
        }
    }

    fn check(&self, project: &Project, view: u32) -> Result<()> {
        let scope = match self {
            Self::Objects(_) => MassScope::SelectedObjects,
            Self::Map(_) => MassScope::SelectedMap,
            Self::All => MassScope::LoadedMaps,
        };
        if *self != Self::current(project, view, scope)? {
            return Err(AppError::conflict("The selected objects or map changed. Run the search again."));
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize, TS)]
struct MassFind {
    view: u32,
    scope: MassScope,
    filter: MassEditFilter,
}

#[derive(Debug, Serialize, TS)]
struct MassMatches {
    search: u32,
    count: u32,
    fields: Vec<MassField>,
    failed: Vec<String>,
}

#[derive(Debug, Serialize, TS)]
struct MassField {
    path: String,
    label: String,
    kind: String,
    count: u32,
    operators: Vec<Operator>,
}

fn find(cx: &TaskContext, mut args: MassFind) -> Result<MassMatches> {
    let selection = cx.read(|p| Selection::current(p, args.view, args.scope))?;
    with_maps(cx, args.view, |access, editor| {
        let sources = match args.scope {
            MassScope::AllMaps => all_sources(access.project, Some(editor)),
            _ => {
                args.filter.map.clear();
                open_sources(editor)
            }
        };
        let sources: Vec<_> = sources
            .into_iter()
            .filter(|s| match &selection {
                Selection::Map(map) => s.map.name == *map,
                _ => true,
            })
            .collect();
        let only = match &selection {
            Selection::Objects(ids) => Some(ids.iter().copied().collect()),
            _ => None,
        };
        args.filter.conditions.retain(|c| !c.is_empty());
        let filter = args.filter.filter(only);
        let mut found = Vec::new();
        let result = query_core::search(access, &*filter, &sources, 0, cx, &mut |m| found.push(m))?;
        let fields = matched_fields(&found)
            .into_iter()
            .map(|f| MassField {
                path: f.info.path.clone(),
                label: f.info.display_name.clone(),
                kind: query_core::type_name(&f.info.ty).to_owned(),
                count: f.count as u32,
                operators: Operator::of(f.kind).to_vec(),
            })
            .collect();
        let count = result.count as u32;
        let failed = result.failed.into_iter().map(|f| format!("{}: {}", f.map, f.error)).collect();
        let search = cx.edit(|p| {
            selection.check(p, args.view)?;
            let id = p.new_id();
            let current = Search { id, scope: selection, matches: Arc::new(found), preview: None };
            p.parts.get_or_default::<Searches>().0.insert(args.view, current);
            Ok(id)
        })?;
        Ok(MassMatches { search, count, fields, failed })
    })
}

#[derive(Debug, Deserialize, TS)]
struct OfSearch {
    view: u32,
    search: u32,
}

#[derive(Debug, Deserialize, TS)]
struct MatchWindow {
    view: u32,
    search: u32,
    start: u32,
    count: u32,
    filter: String,
}

fn expired() -> AppError {
    AppError::conflict("The search or preview has changed. Run it again.")
}

fn current(project: &Project, view: u32, id: u32) -> Result<&Search> {
    let search = project.parts.get::<Searches>()?.0.get(&view).filter(|s| s.id == id).ok_or_else(expired)?;
    search.scope.check(project, view)?;
    Ok(search)
}

#[derive(Debug, Serialize, TS)]
struct MassWindow {
    count: u32,
    hits: Vec<Hit>,
}

fn matches(project: &Project, args: MatchWindow) -> Result<MassWindow> {
    let search = current(project, args.view, args.search)?;
    let filter = args.filter.trim().to_lowercase();
    let mut count = 0;
    let mut hits = Vec::new();
    for hit in search.matches.iter() {
        if !filter.is_empty() && !hit.label.to_lowercase().contains(&filter) && !hit.map.name.contains(&filter) {
            continue;
        }
        if count >= args.start && hits.len() < args.count.min(1000) as usize {
            hits.push(Hit::from(hit.clone()));
        }
        count += 1;
    }
    Ok(MassWindow { count, hits })
}

#[derive(Debug, Deserialize, TS)]
struct PlanEdit {
    view: u32,
    search: u32,
    /// Null is Delete. An empty array of steps does nothing.
    steps: Option<Vec<EditStep>>,
}

#[derive(Debug, Serialize, TS)]
struct MassPreview {
    preview: u32,
    changed: u32,
    unchanged: u32,
    changes: u32,
    skipped: u32,
    unopened: Vec<String>,
    maps: u32,
}

fn affected<'a>(matches: &'a [QueryMatch], plan: Option<&Plan>) -> Vec<&'a QueryMatch> {
    if let Some(plan) = plan {
        let mut seen = HashSet::new();
        plan.changes.iter().filter(|change| seen.insert(change.found)).map(|c| &matches[c.found]).collect()
    } else {
        matches.iter().collect()
    }
}

fn preview(project: &mut Project, args: PlanEdit) -> Result<MassPreview> {
    let search = current(project, args.view, args.search)?;
    let matches = &search.matches;
    let plan = args.steps.as_ref().map(|steps| query_core::plan(matches, steps, &mut Random::new()));
    let entries = affected(matches, plan.as_ref());
    let maps = entries.iter().map(|m| m.map.name.as_str()).collect::<HashSet<_>>().len() as u32;
    let editor = HeldMaps::new(project.parts.get::<MapSession>()?, Some(args.view));
    let unopened = unopened_maps(Some(&editor), entries.iter().copied());
    let id = project.new_id();
    let summary = MassPreview {
        preview: id,
        maps,
        unopened: unopened.clone(),
        changed: entries.len() as u32,
        unchanged: plan.as_ref().map_or(0, |p| p.unchanged as u32),
        changes: plan.as_ref().map_or(matches.len(), |p| p.changes.len()) as u32,
        skipped: plan.as_ref().map_or(0, |p| p.skips.len() as u32),
    };
    let search = project.parts.get_mut::<Searches>()?.0.get_mut(&args.view).ok_or_else(expired)?;
    search.preview = Some(Preview { id, plan, unopened });
    Ok(summary)
}

#[derive(Debug, Deserialize, TS)]
struct ChangesOf {
    view: u32,
    search: u32,
    preview: u32,
    start: u32,
    count: u32,
    skipped: bool,
}

#[derive(Debug, Serialize, TS)]
struct MassChange {
    map: String,
    label: String,
    path: String,
    old: String,
    new: String,
    reason: String,
}

fn changes(project: &Project, args: ChangesOf) -> Result<Vec<MassChange>> {
    let search = current(project, args.view, args.search)?;
    let preview = search.preview.as_ref().filter(|p| p.id == args.preview).ok_or_else(expired)?;
    let text = sb_core::app_host::text(&project.shared);
    let mut rows = Vec::new();
    let indices = (args.start as usize..).take(args.count.min(1000) as usize);
    for i in indices {
        let mut row = MassChange {
            map: String::new(),
            label: String::new(),
            path: String::new(),
            old: String::new(),
            new: String::new(),
            reason: String::new(),
        };
        let at = match &preview.plan {
            Some(plan) if args.skipped => {
                let Some(s) = plan.skips.get(i) else { break };
                row.reason = s.reason.text(&text);
                s.found
            }
            Some(plan) => {
                let Some(c) = plan.changes.get(i) else { break };
                row.path.clone_from(&c.field.path);
                row.old = c.old_text();
                row.new = c.new_text();
                c.found
            }
            None if !args.skipped && i < search.matches.len() => i,
            None => break,
        };
        let m = &search.matches[at];
        row.map.clone_from(&m.map.name);
        row.label.clone_from(&m.label);
        rows.push(row);
    }
    Ok(rows)
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct Apply {
    view: u32,
    search: u32,
    preview: u32,
    /// Exactly the names in the warning the user accepted, empty when all edits are undoable.
    write: Vec<String>,
    clear_references: bool,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct MassResult {
    applied: u32,
    stale: u32,
    other_view: u32,
    written: Vec<String>,
    failed: Vec<String>,
    cancelled: bool,
}

/// A map closed during the task must never become an unconfirmed disk write.
pub(super) struct Guarded<'a> {
    pub(super) editor: &'a dyn EditorMaps,
    pub(super) claimed: &'a [String],
}

impl EditorMaps for Guarded<'_> {
    fn open_maps(&self) -> Vec<MapInfo> {
        self.editor.open_maps()
    }
    fn state(&self, map: &str) -> OpenState {
        match self.editor.state(map) {
            OpenState::Closed if !self.claimed.iter().any(|name| name == map) => OpenState::Elsewhere,
            state => state,
        }
    }
    fn with_entries(&self, map: &str, read: &mut dyn FnMut(&[OpenEntry])) -> bool {
        self.editor.with_entries(map, read)
    }
}

fn apply(cx: &TaskContext, args: Apply) -> Result<MassResult> {
    let (entries, preview, _claim) = cx.edit(|p| {
        p.take_back()?;
        let search = current(p, args.view, args.search)?;
        let preview = search.preview.as_ref().filter(|p| p.id == args.preview).ok_or_else(expired)?;
        let editor = HeldMaps::new(p.parts.get::<MapSession>()?, Some(args.view));
        let now = unopened_maps(Some(&editor), affected(&search.matches, preview.plan.as_ref()));
        if args.write != preview.unopened || now != args.write {
            return Err(AppError::conflict(
                "Review which maps will be written to the project before applying this edit.",
            ));
        }
        let claim = MapWriteClaim::acquire(p, &args.write)?;
        let search = p.parts.get_mut::<Searches>()?.0.remove(&args.view).ok_or_else(expired)?;
        Ok((search.matches, search.preview.ok_or_else(expired)?, claim))
    })?;
    let mut applied = with_maps(cx, args.view, |access, editor| {
        let guard = Guarded { editor, claimed: &args.write };
        let access = MapAccess { editor: Some(&guard), ..*access };
        let settings = cx.shared().get::<Settings>();
        let write = WriteOptions {
            prev: settings.project.Project_Enable_Backup_Saves,
            backup: settings.project.Project_Enable_Comprehensive_Backups,
        };
        Ok(match &preview.plan {
            Some(plan) => query_core::apply_edit(&access, &entries, plan, &write, cx),
            None => query_core::apply_delete(&access, entries.iter(), &write, cx),
        })
    })?;
    let mut failed: Vec<_> = applied.failed.drain(..).map(|f| format!("{}: {}", f.map, f.error)).collect();
    let open = applied.edits.len() + applied.deletions.len();
    if open > 0 {
        let result = cx.uncancellable().edit(|p| apply_open(p, args.view, args.clear_references, &applied));
        match result {
            Ok((stale, _)) => {
                applied.stale += stale;
                applied.applied -= stale;
            }
            Err(error) => {
                failed.push(error.to_string());
                applied.applied -= open;
            }
        }
    }
    Ok(MassResult {
        applied: applied.applied as u32,
        stale: applied.stale as u32,
        other_view: applied.other_view as u32,
        failed,
        written: applied.written,
        cancelled: applied.cancelled,
    })
}

/// Between reading and taking the edit lock the user could have edited one field or closed a map.
/// Leave such an entry alone. Everything still current becomes a single undo step.
pub(super) fn apply_open(
    project: &mut Project,
    view: u32,
    clear_references: bool,
    applied: &Applied,
) -> Result<(usize, bool)> {
    project.take_back()?;
    let maps = project.parts.get::<MapSession>()?;
    let known = |name: &str, id: u32, expected: &query_core::EntryKey| {
        maps.map_of(id).ok().filter(|map| {
            map.view() == view
                && map.name() == name
                && map
                    .entity(id)
                    .ok()
                    .and_then(|entity| entity.entry())
                    .is_some_and(|entry| entry.kind().name == expected.type_name && entry.name() == expected.name)
        })
    };
    let mut values = Vec::new();
    let mut stale = 0;
    for edit in &applied.edits {
        let object = known(&edit.map, edit.entity, &edit.expected).and_then(|map| map.fields(edit.entity));
        if !object.is_some_and(|o| edit.changes.iter().all(|c| sb_fields::get(o, &c.path).is_ok_and(|v| v == c.old))) {
            stale += 1;
            continue;
        }
        for c in &edit.changes {
            values.push(NewValue { object: edit.entity, path: c.path.parse()?, value: c.new.clone() });
        }
    }
    let names = project.parts.get::<MapData>().map_or(&() as &dyn query_core::FieldNames, |data| &*data.meta);
    let deleted = applied.current_deletions(names, |d| known(&d.map, d.entity, &d.expected)?.fields(d.entity));
    stale += applied.deletions.len() - deleted.len();
    let step = if !deleted.is_empty() {
        actions::delete(project, &deleted, clear_references)?
    } else {
        actions::set_fields(project, values)?
    };
    let Some(step) = step else { return Ok((stale, false)) };
    step.run(project)?;
    Ok((stale, true))
}
