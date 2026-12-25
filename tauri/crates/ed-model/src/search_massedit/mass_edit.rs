//! Mass Edit: finds objects and changes or deletes them (`ModelMassEditTool.cs`, `ModelMassEditApplier`).
//!
//! What will happen is worked out first and shown. In a model that a view shows it is then one step of the view's history. Another
//! one is changed for good, and is unsaved.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{
    Action as EditAction, DocId, ErrorCode, ListRow, ListSource, Part, Project, Registry, Result, TaskContext,
};
use sb_edit::{Edit, Replaced};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::fields::Step;
use super::found::{Found, Match};
use super::plan::{self, Change, EditableField, Plan, Skips};
use super::query::{MassEditQuery, Scope};
use super::rows::{clicked, content, list_row, matching, show, Search, Shown};
use super::run::{run, targets};
use super::{parsed, refused, search};
use crate::model_core::{close_unused, history, load_for_edit, text, ModelBank, ModelDoc, ModelViews};
use crate::model_edits::{DeleteObjects, EditFields, FieldEdit};
use crate::ui_lists::is_root_selected;

pub(super) fn register(r: &mut Registry) {
    r.task("model/mass-edit/find", |cx, args: Find| find(&cx, args));
    r.query("model/mass-edit/state", |project, args: OfView| state(project, args.view));
    r.query("model/mass-edit/shown", |project, args: ShownArgs| {
        let Some(found) = work(project, args.view)?.map(|work| &work.found) else { return Ok(0) };
        Ok(matching(found.found.matches.len(), &args.search, args.exact, |row| found.text(row)).count())
    });
    r.edit("model/mass-edit/clear", |project, args: OfView| {
        forget(project, args.view);
        Ok(())
    });
    r.edit("model/mass-edit/plan", make_plan);
    r.task("model/mass-edit/apply", |cx, args: Apply| apply(&cx, args));
    r.edit("model/mass-edit/delete", delete);
    r.list("model/mass-edit/matches", Arc::new(Matches));
    r.list("model/mass-edit/changes", Arc::new(Changes));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ModelMassEditOf")]
pub struct OfView {
    pub view: u32,
}

/// What was found last in a view, and what is to happen with it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelMassEditState")]
pub struct State {
    pub found: Option<FoundState>,
    pub plan: Option<Planned>,
    /// What was done since the last search. What was found is out of date then.
    pub applied: Option<Applied>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelMassEditFound")]
pub struct FoundState {
    /// For the list `model/mass-edit/matches`.
    pub id: u32,
    pub query: MassEditQuery,
    pub matches: usize,
    pub models: usize,
    /// Whether some are in models that no view shows.
    pub unloaded: bool,
    /// Whether the view shows or has selected something else now of what the scope is about.
    pub stale: bool,
    pub fields: Vec<EditableField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelPlanned")]
pub struct Planned {
    /// For the list `model/mass-edit/changes`.
    pub id: u32,
    pub steps: Vec<Step>,
    /// How many rows the list has. An object can change in several fields.
    pub changes: usize,
    pub objects: usize,
    pub models: usize,
    /// How many objects the steps make no difference to.
    pub unchanged: usize,
    /// The objects that are left out.
    pub skips: Vec<Skips>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelMassEditAction")]
pub enum Action {
    Edit,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelMassEditApplied")]
pub struct Applied {
    pub action: Action,
    pub count: usize,
    /// How many were left out, because they were changed or deleted since they were found.
    pub stale: usize,
    /// How many were left out for one of the reasons.
    pub skipped: usize,
    pub reasons: Vec<String>,
    /// How many models that no view shows were changed. They are unsaved, and there is no undo for them.
    pub unloaded: usize,
}

struct FoundObjects {
    id: u32,
    query: MassEditQuery,
    at: Moment,
    found: Found,
    fields: Vec<EditableField>,
}

impl FoundObjects {
    fn text(&self, row: usize) -> String {
        self.found.text(&self.found.matches[row], self.has_models(), self.has_files())
    }

    fn label(&self, found: &Match) -> String {
        self.found.label(found, self.has_models(), self.has_files())
    }

    fn has_models(&self) -> bool {
        self.query.scope >= Scope::CurrentFile
    }

    fn has_files(&self) -> bool {
        self.query.scope == Scope::AllModels
    }
}

struct Work {
    found: FoundObjects,
    plan: Option<(Planned, Plan)>,
    applied: Option<Applied>,
}

#[derive(Default)]
struct Works(HashMap<u32, Work>);

impl Part for Works {}

pub(super) fn forget(project: &mut Project, view: u32) {
    project.parts.get_or_default::<Works>().0.remove(&view);
}

/// What the view showed and had selected, as far as the scope is about it.
#[derive(Debug, Clone, PartialEq)]
struct Moment {
    file: Option<u32>,
    model: Option<DocId>,
    /// The header has the id of its model.
    objects: HashSet<u32>,
}

impl Moment {
    fn now(project: &Project, view: u32, scope: Scope) -> Result<Self> {
        let (file, model) = search::shown(project, view)?.unzip();
        let mut objects = HashSet::new();
        if scope == Scope::SelectedObjects {
            objects.extend(project.parts.get::<ModelViews>()?.get(view)?.selection());
            if is_root_selected(project, view)? {
                objects.extend(model.map(|model| model.0));
            }
        }
        Ok(Self {
            file: file.filter(|_| scope <= Scope::CurrentFile),
            model: model.filter(|_| scope <= Scope::CurrentModel),
            objects,
        })
    }
}

fn work(project: &Project, view: u32) -> Result<Option<&Work>> {
    project.parts.get::<ModelViews>()?.get(view)?;
    Ok(project.parts.get::<Works>().ok().and_then(|works| works.0.get(&view)))
}

fn state(project: &Project, view: u32) -> Result<State> {
    let Some(Work { found, plan, applied }) = work(project, view)? else { return Ok(State::default()) };
    let state = FoundState {
        id: found.id,
        query: found.query.clone(),
        matches: found.found.matches.len(),
        models: found.found.models.len(),
        unloaded: is_any_unloaded(project, &found.found)?,
        stale: is_stale(project, view, found)?,
        fields: found.fields.clone(),
    };
    let plan = plan.as_ref().map(|(planned, _)| planned.clone());
    Ok(State { found: Some(state), plan, applied: applied.clone() })
}

fn is_stale(project: &Project, view: u32, found: &FoundObjects) -> Result<bool> {
    Ok(Moment::now(project, view, found.query.scope)? != found.at)
}

fn is_any_unloaded(project: &Project, found: &Found) -> Result<bool> {
    let (bank, views) = (project.parts.get::<ModelBank>()?, project.parts.get::<ModelViews>()?);
    let shown: HashSet<_> = views.open_views().filter_map(|(_, view)| view.model()).collect();
    Ok(found.models.iter().any(|model| {
        // Most were never open, so that the names need no comparing
        let is_shown = |id: &DocId| {
            let doc = bank.doc(*id);
            doc.is_some_and(|doc| doc.container == model.container && doc.name.eq_ignore_ascii_case(&model.name))
        };
        !shown.iter().any(is_shown)
    }))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ModelMassEditFind")]
pub struct Find {
    pub view: u32,
    pub query: MassEditQuery,
}

/// What was found before is gone as soon as it begins, and stays so when it is stopped: an edit is for all there is.
fn find(cx: &TaskContext, args: Find) -> Result<State> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("MODEL_MassEditTool_Header"));
    let Find { view, query } = args;
    let (id, targets, at) = cx.edit(|project| {
        forget(project, view);
        let targets = targets(project, view, query.scope, query.list)?;
        let at = Moment::now(project, view, query.scope)?;
        if query.scope == Scope::SelectedObjects && at.objects.is_empty() {
            return Err(refused(project, "MODEL_MassEditTool_Scope_No_Selection"));
        }
        Ok((project.new_id(), targets, at))
    })?;
    let only = (query.scope == Scope::SelectedObjects).then(|| at.objects.clone());
    let mut found = Found::default();
    run(cx, &query.filter(only), &targets, None, true, &mut found)?;
    let fields = plan::editable_fields(&found);
    cx.edit(|project| {
        project.parts.get::<ModelViews>()?.get(view)?;
        let works = &mut project.parts.get_or_default::<Works>().0;
        if works.get(&view).is_none_or(|work| work.found.id < id) {
            let found = FoundObjects { id, query, at, found, fields };
            works.insert(view, Work { found, plan: None, applied: None });
        }
        state(project, view)
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ModelMassEditPlan")]
pub struct MakePlan {
    pub view: u32,
    /// Those with a field.
    pub steps: Vec<Step>,
}

/// Works out what would happen. There is no plan without a step, and none after something was done.
fn make_plan(project: &mut Project, args: MakePlan) -> Result<State> {
    let MakePlan { view, steps } = args;
    let words = project.shared.get::<Localization>();
    let planned = match work(project, view)? {
        Some(Work { applied: None, found, .. }) if !steps.is_empty() => {
            let plan = plan::plan(&found.found, &steps, &words);
            let skips = plan.skips.iter().map(|(reason, count)| Skips { reason: reason.clone(), count: *count });
            let planned = Planned {
                id: project.new_id(),
                steps,
                changes: plan.changes.len(),
                objects: plan.objects,
                models: plan.models,
                unchanged: plan.unchanged,
                skips: skips.collect(),
            };
            Some((planned, plan))
        }
        _ => None,
    };
    if let Some(work) = project.parts.get_or_default::<Works>().0.get_mut(&view) {
        work.plan = planned;
    }
    state(project, view)
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ModelMassEditApply")]
pub struct Apply {
    pub view: u32,
    /// The id of the plan that the user sees. Another one can have been made since.
    pub plan: u32,
}

/// What was found, unless something was done with it already or something else is selected.
fn fresh(project: &Project, view: u32) -> Result<&Work> {
    let work = work(project, view)?.filter(|work| work.applied.is_none() && !work.found.found.matches.is_empty());
    let work = work.ok_or_else(|| refused(project, "MODEL_MassEditTool_Changes_Stale"))?;
    if is_stale(project, view, &work.found)? {
        return Err(refused(project, "MODEL_MassEditTool_Changes_Stale"));
    }
    Ok(work)
}

fn fresh_plan(project: &Project, args: Apply) -> Result<(&Found, &Plan)> {
    let work = fresh(project, args.view)?;
    let plan = work.plan.as_ref().filter(|(planned, _)| planned.id == args.plan);
    let plan = plan.ok_or_else(|| refused(project, "MODEL_MassEditTool_Changes_Stale"))?;
    Ok((&work.found.found, &plan.1))
}

/// Does what was planned.
fn apply(cx: &TaskContext, args: Apply) -> Result<State> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("MODEL_MassEditTool_Header"));
    let opened = cx.read(|project| {
        let (found, plan) = fresh_plan(project, args)?;
        let bank = project.parts.get::<ModelBank>()?;
        let models: IndexSet<_> = plan.changes.iter().map(|change| found.matches[change.found].model).collect();
        let models = models.into_iter().map(|model| &found.models[model as usize]);
        let closed = models.filter(|model| bank.find(model.container, &model.name).is_none());
        Ok(closed.map(|model| (model.container, model.name.clone())).collect::<Vec<_>>())
    })?;
    let mut docs = Vec::new();
    let result = open(cx, &opened, &mut docs).and_then(|()| cx.edit(|project| edit(project, args)));
    // Those with edits stay open until they are saved
    cx.uncancellable().edit(|project| docs.iter().try_for_each(|doc| close_unused(project, *doc)))?;
    result
}

/// Opens the models that aren't. What was found in one that can't be opened counts as stale.
fn open(cx: &TaskContext, models: &[(u32, String)], docs: &mut Vec<DocId>) -> Result<()> {
    for (done, (container, name)) in models.iter().enumerate() {
        cx.progress(done, models.len())?;
        cx.message(name);
        match load_for_edit(cx, *container, name) {
            Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
            Err(error) => tracing::error!("{error}"),
            Ok(doc) => docs.push(doc),
        }
    }
    Ok(())
}

/// All or nothing: the actions are made before the first one is done.
fn edit(project: &mut Project, args: Apply) -> Result<State> {
    project.take_back()?;
    let (found, plan) = fresh_plan(project, args)?;
    let (bank, views) = (project.parts.get::<ModelBank>()?, project.parts.get::<ModelViews>()?);
    let mut applied = Applied::new(Action::Edit);
    let mut actions = Vec::new();
    let of_model = |change: &Change| found.matches[change.found].model;
    for changes in plan.changes.chunk_by(|a, b| of_model(a) == of_model(b)) {
        let objects = || changes.chunk_by(|a, b| a.found == b.found);
        let model = &found.models[of_model(&changes[0]) as usize];
        let Some(doc) = bank.find(model.container, &model.name) else {
            applied.stale += objects().count();
            continue;
        };
        let view = views.showing(doc.id);
        if view.is_none() && views.keeping(doc.id).is_some() {
            applied.skip(objects().count(), text(project, "MODEL_MassEditTool_Skip_Parked", &[&doc.name]));
            continue;
        }
        let mut edits = Vec::new();
        for changes in objects() {
            match object_edits(doc, &found.matches[changes[0].found], changes) {
                Some(of_object) => {
                    applied.count += 1;
                    edits.extend(of_object);
                }
                None => applied.stale += 1,
            }
        }
        let count = edits.len();
        if let Some(edit) = EditFields::new(project, doc.id, edits)? {
            let named = count > 1;
            let edit = if named { edit.named(text(project, "MODEL_History_Mass_Edit", &[&count])) } else { edit };
            actions.push((doc.id, view, edit));
        }
    }
    for (doc, view, mut edit) in actions {
        match view {
            Some(view) => drop(project.execute(history(view), Box::new(edit))?),
            None => {
                project.replace(&[doc], |project| edit.apply(project, false).map(|_| Replaced::Unsaved))?;
                applied.unloaded += 1;
            }
        }
    }
    done(project, args.view, applied)
}

/// `None` when the object is gone, or isn't any more what the plan was made from.
fn object_edits(doc: &ModelDoc, found_at: &Match, changes: &[Change]) -> Option<Vec<FieldEdit>> {
    let id = found_at.now(doc)?;
    let object = doc.object(id)?;
    let edit = |change: &Change| {
        let is_same = change.path.get(object).is_ok_and(|now| now == change.old);
        is_same.then(|| FieldEdit::set(id, change.path.clone(), change.new.clone()))
    };
    changes.iter().map(edit).collect()
}

impl Applied {
    fn new(action: Action) -> Self {
        Self { action, count: 0, stale: 0, skipped: 0, reasons: Vec::new(), unloaded: 0 }
    }

    fn skip(&mut self, count: usize, reason: String) {
        self.skipped += count;
        if !self.reasons.contains(&reason) {
            self.reasons.push(reason);
        }
    }
}

fn done(project: &mut Project, view: u32, applied: Applied) -> Result<State> {
    let Applied { count, stale, skipped, .. } = applied;
    let key = match applied.action {
        Action::Edit => "MODEL_MassEditTool_Applied_Log",
        Action::Delete => "MODEL_MassEditTool_Deleted_Log",
    };
    tracing::info!("{}", text(project, key, &[&count, &stale, &skipped]));
    if let Some(work) = project.parts.get_or_default::<Works>().0.get_mut(&view) {
        work.plan = None;
        work.applied = Some(applied);
    }
    state(project, view)
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ModelMassEditDelete")]
pub struct Delete {
    pub view: u32,
    /// The id of what the user sees. Something else can have been found since.
    pub found: u32,
}

/// Deletes what was found in the models that a view shows. The rest stays.
fn delete(project: &mut Project, args: Delete) -> Result<State> {
    project.take_back()?;
    let FoundObjects { id, found, .. } = &fresh(project, args.view)?.found;
    if *id != args.found {
        return Err(refused(project, "MODEL_MassEditTool_Changes_Stale"));
    }
    let (bank, views) = (project.parts.get::<ModelBank>()?, project.parts.get::<ModelViews>()?);
    let mut applied = Applied::new(Action::Delete);
    let mut objects: IndexMap<(u32, DocId), Vec<u32>> = IndexMap::new();
    for found_at in &found.matches {
        let Some(kind) = found_at.kind.and_then(super::Kind::object_kind) else {
            applied.skip(1, text(project, "MODEL_MassEditTool_Skip_Delete_Header", &[]));
            continue;
        };
        let model = found.model(found_at);
        let doc = bank.find(model.container, &model.name);
        let Some((doc, view)) = doc.and_then(|doc| Some((doc, views.showing(doc.id)?))) else {
            applied.skip(1, text(project, "MODEL_MassEditTool_Skip_Delete_Not_Loaded", &[]));
            continue;
        };
        match found_at.id.filter(|id| doc.index(kind, *id).is_some()) {
            Some(object) => {
                applied.count += 1;
                objects.entry((view, doc.id)).or_default().push(object);
            }
            None => applied.stale += 1,
        }
    }
    let mut actions = Vec::new();
    for ((view, doc), objects) in &objects {
        if let Some(action) = DeleteObjects::new(project, *doc, objects)? {
            actions.push((*view, action));
        }
    }
    for (view, action) in actions {
        project.execute(history(view), Box::new(action))?;
    }
    done(project, args.view, applied)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ModelMassEditShown")]
pub struct ShownArgs {
    pub view: u32,
    pub search: String,
    pub exact: bool,
}

/// The arguments of both lists. A list is about one search or plan, by its id.
#[derive(Debug, Clone, Deserialize)]
struct ListArgs {
    view: u32,
    id: u32,
    #[serde(flatten)]
    search: Search,
}

/// `model/mass-edit/matches`: the objects that were found.
struct Matches;

impl Matches {
    fn found<'a>(project: &'a Project, args: &ListArgs) -> Result<Option<&'a FoundObjects>> {
        Ok(work(project, args.view)?.map(|work| &work.found).filter(|found| found.id == args.id))
    }
}

impl ListSource for Matches {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let Some(found) = Self::found(project, &args)? else { return Ok(ListContent::default()) };
        let Search { search, exact } = &args.search;
        Ok(content(matching(found.found.matches.len(), search, *exact, |row| found.text(row))))
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let Some(found) = Self::found(project, &args)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let row = |id: &u32| {
            let row = found.found.matches.get(*id as usize).map(|found_at| (found_at, found.text(*id as usize)));
            list_row(project, args.view, &found.found, *id, row)
        };
        ids.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let target = Self::found(project, &args)?.and_then(|found| {
            let found_at = found.found.matches.get(clicked(&selection)?)?;
            Some(Shown::new(&found.found, found_at))
        });
        show(project, args.view, target)
    }
}

/// `model/mass-edit/changes`: what the plan does.
struct Changes;

impl Changes {
    fn plan<'a>(project: &'a Project, args: &ListArgs) -> Result<Option<(&'a FoundObjects, &'a Plan)>> {
        let Some(Work { found, plan: Some((planned, plan)), .. }) = work(project, args.view)? else { return Ok(None) };
        Ok((planned.id == args.id).then_some((found, plan)))
    }

    fn text(found: &FoundObjects, change: &Change) -> String {
        format!("{}  {}", found.label(&found.found.matches[change.found]), change.text())
    }
}

impl ListSource for Changes {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let Some((found, plan)) = Self::plan(project, &args)? else { return Ok(ListContent::default()) };
        let Search { search, exact } = &args.search;
        let text = |row: usize| Self::text(found, &plan.changes[row]);
        Ok(content(matching(plan.changes.len(), search, *exact, text)))
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let Some((found, plan)) = Self::plan(project, &args)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let row = |id: &u32| {
            let change = plan.changes.get(*id as usize);
            let row = change.map(|change| (&found.found.matches[change.found], Self::text(found, change)));
            // Several rows can be about one object, so that none is marked
            let row = list_row(project, args.view, &found.found, *id, row)?;
            Ok(ListRow { selected: false, active: false, ..row })
        };
        ids.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let target = Self::plan(project, &args)?.and_then(|(found, plan)| {
            let change = plan.changes.get(clicked(&selection)?)?;
            Some(Shown::new(&found.found, &found.found.matches[change.found]))
        });
        show(project, args.view, target)
    }
}
