//! Mass Edit: finds values, fields or groups and changes, copies or deletes them (`GparamMassEditTool.cs`,
//! `GparamMassEditApplier.cs`).
//!
//! What will happen is worked out first and shown. Then it is one step in the history of the view.

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{Description, ErrorCode, ListRow, ListSource, Part, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_project::vfs::VfsPath;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::found::{Found, Match};
use super::plan::{self, DuplicatePlan, EditPlan, Step};
use super::query::{MassEditQuery, RowPart, Scope, Target};
use super::rows::{clicked, content, list_row, matching, show, text, Search, Shown};
use super::run::{run, sources};
use super::search::nothing_selected;
use super::target::Resolved;
use super::{parsed, refused};
use crate::gparam_core::{open, CopyTo, GparamDoc, GparamEdit, GparamFiles, ValueRow, ValueType};
use crate::ui::{history, GparamViews};

pub(super) fn register(r: &mut Registry) {
    r.task("gparam/mass-edit/find", |cx, args: Find| find(&cx, args));
    r.query("gparam/mass-edit/state", |project, args: OfView| state(project, args.view));
    r.query("gparam/mass-edit/shown", |project, args: ShownArgs| {
        let Some((_, found)) = work(project, args.view)? else { return Ok(0) };
        let words = project.shared.get::<Localization>();
        Ok(matching(found.found.matches.len(), &args.search, args.exact, |row| found.text(&words, row)).count())
    });
    r.edit("gparam/mass-edit/clear", |project, args: OfView| {
        forget(project, args.view);
        Ok(())
    });
    r.edit("gparam/mass-edit/plan", make_plan);
    r.task("gparam/mass-edit/apply", |cx, args: Apply| apply(&cx, args));
    r.task("gparam/mass-edit/delete", |cx, args: Delete| delete(&cx, args));
    r.list("gparam/mass-edit/matches", Arc::new(Matches));
    r.list("gparam/mass-edit/changes", Arc::new(Changes));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "GparamMassEditOf")]
pub struct OfView {
    pub view: u32,
}

/// What was found last in a view, and what is to happen with it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GparamMassEditState")]
pub struct State {
    pub found: Option<FoundState>,
    pub plan: Option<Planned>,
    /// What was done since the last search. What was found is out of date then.
    pub applied: Option<Applied>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GparamMassEditFound")]
pub struct FoundState {
    /// For the list `gparam/mass-edit/matches`.
    pub id: u32,
    pub query: MassEditQuery,
    pub matches: usize,
    /// How many fields the values are in.
    pub fields: usize,
    pub files: usize,
    /// Whether something else is selected now of what the scope is about.
    pub stale: bool,
    /// What the value can be set to, when all fields have the same choice. Null to type it.
    pub choices: Option<Vec<Choice>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GparamValueChoice")]
pub struct Choice {
    pub label: String,
    pub value: String,
}

/// What to do with the values that were found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "GparamPlannedEdit")]
pub enum PlannedEdit {
    Edit {
        steps: Vec<Step>,
    },
    Duplicate {
        /// What the copies have added to their IDs. A whole number.
        offset: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GparamPlanned")]
pub struct Planned {
    /// For the list `gparam/mass-edit/changes`.
    pub id: u32,
    pub edit: PlannedEdit,
    /// Why it can't be done.
    pub problem: Option<String>,
    /// How many rows the list has. A value can change in several ways.
    pub changes: usize,
    pub values: usize,
    pub fields: usize,
    /// How many values the steps make no difference to.
    pub unchanged: usize,
    /// How many copies get another ID, because the one with the offset is taken.
    pub moved: usize,
    /// The values that are left out.
    pub skips: Vec<Skips>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GparamMassEditSkips")]
pub struct Skips {
    pub reason: String,
    pub count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GparamMassEditAction")]
pub enum Action {
    Edit,
    Delete,
    Duplicate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GparamMassEditApplied")]
pub struct Applied {
    pub action: Action,
    pub count: usize,
    /// How many were left out, because they were changed or deleted since they were found.
    pub stale: usize,
}

/// The copies to show a list or do an edit from.
enum Plan {
    Edit(EditPlan),
    Duplicate(DuplicatePlan),
}

impl Plan {
    fn len(&self) -> usize {
        match self {
            Self::Edit(plan) => plan.changes.len(),
            Self::Duplicate(plan) => plan.copies.len(),
        }
    }

    fn found(&self, row: usize) -> Option<Match> {
        match self {
            Self::Edit(plan) => plan.changes.get(row).map(|change| change.found),
            Self::Duplicate(plan) => plan.copies.get(row).map(|(found, _)| *found),
        }
    }
}

struct FoundValues {
    id: u32,
    query: MassEditQuery,
    at: Moment,
    found: Found,
    choices: Option<Vec<Choice>>,
}

impl FoundValues {
    fn has_file(&self) -> bool {
        self.query.scope == Scope::AllFiles
    }

    fn text(&self, words: &Localization, row: usize) -> String {
        text(&self.found, words, self.found.matches[row], RowPart::Value, self.has_file())
    }

    /// How a match is called where its value is shown apart.
    fn label(&self, found: Match) -> String {
        self.found.label(found, self.has_file())
    }
}

struct Work {
    found: FoundValues,
    plan: Option<(Planned, Option<Plan>)>,
    applied: Option<Applied>,
}

#[derive(Default)]
struct Works(HashMap<u32, Work>);

impl Part for Works {}

pub(super) fn forget(project: &mut Project, view: u32) {
    project.parts.get_or_default::<Works>().0.remove(&view);
}

/// What the view had selected, as far as the scope is about it.
#[derive(Debug, Clone, PartialEq)]
struct Moment {
    file: Option<VfsPath>,
    group: Option<String>,
    field: Option<String>,
    values: Vec<u32>,
}

impl Moment {
    fn now(project: &Project, view: u32, scope: Scope) -> Result<Self> {
        let view = project.parts.get::<GparamViews>()?.get(view)?;
        let shown = view.shown(project)?;
        let group = shown.group.filter(|_| scope <= Scope::SelectedGroup).map(|(_, group)| group.key.clone());
        let field = shown.field.filter(|_| scope <= Scope::SelectedField).map(|(_, field)| field.key.clone());
        Ok(Self {
            file: view.file().filter(|_| scope != Scope::AllFiles).cloned(),
            group,
            field,
            values: if scope == Scope::SelectedValues { view.rows(&shown) } else { Vec::new() },
        })
    }
}

/// What was found in the file that the view shows, or in all files.
fn work(project: &Project, view: u32) -> Result<Option<(&Work, &FoundValues)>> {
    let shown = project.parts.get::<GparamViews>()?.get(view)?.file();
    let work = project.parts.get::<Works>().ok().and_then(|works| works.0.get(&view));
    let is_of_view = |work: &&Work| work.found.has_file() || work.found.at.file.as_ref() == shown;
    Ok(work.filter(is_of_view).map(|work| (work, &work.found)))
}

fn state(project: &Project, view: u32) -> Result<State> {
    let Some((work, found)) = work(project, view)? else { return Ok(State::default()) };
    let state = FoundState {
        id: found.id,
        query: found.query.clone(),
        matches: found.found.matches.len(),
        fields: found.found.places.iter().filter(|place| place.field.is_some()).count(),
        files: found.found.files.len(),
        stale: is_stale(project, view, found)?,
        choices: found.choices.clone(),
    };
    let plan = work.plan.as_ref().map(|(planned, _)| planned.clone());
    Ok(State { found: Some(state), plan, applied: work.applied })
}

fn is_stale(project: &Project, view: u32, found: &FoundValues) -> Result<bool> {
    Ok(Moment::now(project, view, found.query.scope)? != found.at)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "GparamMassEditFind")]
pub struct Find {
    pub view: u32,
    pub query: MassEditQuery,
}

/// What was found before is gone as soon as it begins, and stays so when it is stopped: an edit is for all there is.
fn find(cx: &TaskContext, args: Find) -> Result<State> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("GPARAM_MassEditTool_Header"));
    let Find { view, query } = args;
    let (id, sources, rows, at) = cx.edit(|project| {
        forget(project, view);
        let at = Moment::now(project, view, query.scope)?;
        if !query.target.is_in(query.scope) || (query.scope == Scope::SelectedValues && at.values.is_empty()) {
            return Err(nothing_selected(project, query.scope));
        }
        let rows = (query.scope == Scope::SelectedValues).then(|| at.values.iter().copied().collect());
        Ok((project.new_id(), sources(project, view, query.scope)?, rows, at))
    })?;
    let mut found = Found::default();
    run(cx, &query.filter(rows), &sources, None, &mut found)?;
    let choices = choices(&found, &words);
    cx.edit(|project| {
        project.parts.get::<GparamViews>()?.get(view)?;
        let works = &mut project.parts.get_or_default::<Works>().0;
        if works.get(&view).is_none_or(|work| work.found.id < id) {
            let found = FoundValues { id, query, at, found, choices };
            works.insert(view, Work { found, plan: None, applied: None });
        }
        state(project, view)
    })
}

/// On and off when all are booleans, or the options when all have the same enum.
fn choices(found: &Found, words: &Localization) -> Option<Vec<Choice>> {
    let mut fields = found.places.iter().filter(|place| place.field.is_some()).map(|place| &place.values);
    let first = fields.next()?;
    if first.value_type == ValueType::Bool && fields.clone().all(|values| values.value_type == ValueType::Bool) {
        let choice = |key: &str, value: &str| Choice { label: words.get(key).to_owned(), value: value.to_owned() };
        let (on, off) = ("GPARAM_MassEditTool_Value_True", "GPARAM_MassEditTool_Value_False");
        return Some(vec![choice(on, "True"), choice(off, "False")]);
    }
    let options = first.options.as_ref().filter(|options| !options.is_empty())?;
    let is_same = |other: &Option<_>| other.as_ref().is_some_and(|other| Arc::ptr_eq(other, options));
    let choice = |(value, name): &(String, String)| Choice { label: format!("{name} ({value})"), value: value.clone() };
    fields.all(|values| is_same(&values.options)).then(|| options.iter().map(choice).collect())
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "GparamMassEditPlan")]
pub struct MakePlan {
    pub view: u32,
    pub edit: PlannedEdit,
}

/// Works out what would happen. There is no plan without a step, and none after something was done.
fn make_plan(project: &mut Project, args: MakePlan) -> Result<State> {
    let MakePlan { view, edit } = args;
    let words = project.shared.get::<Localization>();
    let planned = match work(project, view)? {
        Some((Work { applied: None, .. }, found)) if found.query.target == Target::Values => match &edit {
            PlannedEdit::Edit { steps } if steps.is_empty() => None,
            _ => Some(planned(project.new_id(), edit, &found.found, &words)),
        },
        _ => None,
    };
    if let Some(work) = project.parts.get_or_default::<Works>().0.get_mut(&view) {
        work.plan = planned;
    }
    state(project, view)
}

fn planned(id: u32, edit: PlannedEdit, found: &Found, words: &Localization) -> (Planned, Option<Plan>) {
    let planned = Planned {
        id,
        edit,
        problem: None,
        changes: 0,
        values: 0,
        fields: 0,
        unchanged: 0,
        moved: 0,
        skips: Vec::new(),
    };
    match &planned.edit {
        PlannedEdit::Edit { steps } => {
            let plan = plan::edit(found, steps, words);
            let skips = plan.skips.iter().map(|(reason, rows)| Skips { reason: reason.clone(), count: rows.len() });
            let planned = Planned {
                changes: plan.changes.len(),
                values: plan.rows.len(),
                fields: plan.fields,
                unchanged: plan.unchanged,
                skips: skips.collect(),
                ..planned
            };
            (planned, Some(Plan::Edit(plan)))
        }
        PlannedEdit::Duplicate { offset } => match plan::duplicates(found, offset) {
            Some(plan) => {
                let (changes, moved) = (plan.copies.len(), plan.moved);
                let fields = found.places.len();
                (Planned { changes, values: changes, fields, moved, ..planned }, Some(Plan::Duplicate(plan)))
            }
            None => {
                let problem = Some(words.get("GPARAM_MassEditTool_Duplicate_Invalid_Offset").to_owned());
                (Planned { problem, ..planned }, None)
            }
        },
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "GparamMassEditApply")]
pub struct Apply {
    pub view: u32,
    /// The id of the plan that the user sees. Another one can have been made since.
    pub plan: u32,
}

/// Does what was planned.
fn apply(cx: &TaskContext, args: Apply) -> Result<State> {
    fn plan(project: &Project, args: Apply) -> Result<(&FoundValues, &Plan)> {
        let (work, found) = fresh(project, args.view)?;
        let plan = work.plan.as_ref().filter(|(planned, _)| planned.id == args.plan);
        let plan = plan.and_then(|(_, plan)| plan.as_ref());
        Ok((found, plan.ok_or_else(|| refused(project, "GPARAM_MassEditTool_Replaced"))?))
    }
    open_files(cx, |project| {
        let (found, plan) = plan(project, args)?;
        Ok(match plan {
            Plan::Edit(plan) => paths(&found.found, plan.rows.iter().map(|(found, _)| *found)),
            Plan::Duplicate(plan) => paths(&found.found, plan.copies.iter().map(|(found, _)| *found)),
        })
    })?;
    // All or nothing from here on
    cx.edit(|project| {
        project.take_back()?;
        let (found, plan) = plan(project, args)?;
        let applied = match plan {
            Plan::Edit(plan) => {
                let (rows, stale) = changed_rows(project, &found.found, &plan.rows)?;
                let count = rows.len();
                if let Some(edit) = GparamEdit::set_rows(project, rows)? {
                    project.execute(history(args.view), Box::new(edit))?;
                }
                Applied { action: Action::Edit, count, stale }
            }
            Plan::Duplicate(plan) => {
                let to = CopyTo::Offset(plan.offset);
                let matches = plan.copies.iter().map(|(found, _)| *found);
                let (resolved, stale) = resolve(project, &found.found, matches)?;
                let mut fields: IndexMap<u32, IndexSet<u32>> = IndexMap::new();
                for (field, row) in resolved.iter().filter_map(|resolved| resolved.field.zip(resolved.row)) {
                    fields.entry(field).or_default().insert(row);
                }
                let count = fields.values().map(IndexSet::len).sum();
                if count > 0 {
                    duplicate(project, args.view, &fields, to)?;
                }
                Applied { action: Action::Duplicate, count, stale }
            }
        };
        done(project, args.view, applied)
    })
}

fn duplicate(project: &mut Project, view: u32, fields: &IndexMap<u32, IndexSet<u32>>, to: CopyTo) -> Result<()> {
    let name = project.shared.get::<Localization>().get("GPARAM_Action_Name_Duplicate_Values").to_owned();
    project.group(history(view), Description::new(name), |project| {
        for (field, rows) in fields {
            let rows: Vec<_> = rows.iter().copied().collect();
            if let Some(edit) = GparamEdit::duplicate_rows(project, *field, &rows, to)? {
                project.execute(history(view), Box::new(edit))?;
            }
        }
        Ok(())
    })?;
    Ok(())
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "GparamMassEditDelete")]
pub struct Delete {
    pub view: u32,
    /// The id of what the user sees. Something else can have been found since.
    pub found: u32,
}

/// Deletes everything that was found.
fn delete(cx: &TaskContext, args: Delete) -> Result<State> {
    fn found(project: &Project, args: Delete) -> Result<&FoundValues> {
        let found = fresh(project, args.view)?.1;
        (found.id == args.found).then_some(found).ok_or_else(|| refused(project, "GPARAM_MassEditTool_Replaced"))
    }
    open_files(cx, |project| {
        let found = &found(project, args)?.found;
        Ok(paths(found, found.matches.iter().copied()))
    })?;
    cx.edit(|project| {
        project.take_back()?;
        let FoundValues { found, query, .. } = found(project, args)?;
        let (resolved, stale) = resolve(project, found, found.matches.iter().copied())?;
        let ids = resolved.iter().filter_map(|Resolved { group, field, row }| match query.target {
            Target::Values => *row,
            Target::Fields => *field,
            Target::Groups => Some(*group),
        });
        let ids: Vec<_> = ids.collect::<IndexSet<_>>().into_iter().collect();
        let edit = match query.target {
            Target::Values => GparamEdit::delete_rows(project, &ids),
            Target::Fields => GparamEdit::delete_fields(project, &ids),
            Target::Groups => GparamEdit::delete_groups(project, &ids),
        }?;
        if let Some(edit) = edit {
            project.execute(history(args.view), Box::new(edit))?;
        }
        done(project, args.view, Applied { action: Action::Delete, count: ids.len(), stale })
    })
}

/// What was found, unless something was done with it already or something else is selected.
fn fresh(project: &Project, view: u32) -> Result<(&Work, &FoundValues)> {
    let work = work(project, view)?.filter(|(work, _)| work.applied.is_none());
    let (work, found) = work.ok_or_else(|| refused(project, "GPARAM_MassEditTool_Replaced"))?;
    if is_stale(project, view, found)? {
        return Err(refused(project, "GPARAM_MassEditTool_Changes_Stale"));
    }
    Ok((work, found))
}

fn paths(found: &Found, matches: impl Iterator<Item = Match>) -> IndexSet<VfsPath> {
    matches.map(|found_at| found.file(found_at).path.clone()).collect()
}

/// Opens the files that aren't. One that can't be opened stays as it is, and what was found there counts as stale.
fn open_files(cx: &TaskContext, paths: impl FnOnce(&Project) -> Result<IndexSet<VfsPath>>) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("GPARAM_MassEditTool_Header"));
    let paths = cx.read(paths)?;
    for (done, path) in paths.iter().enumerate() {
        cx.progress(done, paths.len())?;
        cx.message(path.file_name());
        match open(cx, path) {
            Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
            Err(error) => tracing::error!("{error}"),
            Ok(_) => {}
        }
    }
    Ok(())
}

/// What is there of what was found, and how much isn't.
fn resolve(project: &Project, found: &Found, matches: impl Iterator<Item = Match>) -> Result<(Vec<Resolved>, usize)> {
    let docs = docs(project)?;
    let (mut resolved, mut stale) = (Vec::new(), 0);
    for found_at in matches {
        let doc = docs.get(&found.file(found_at).path);
        match doc.and_then(|doc| found.spots(found_at)?.resolve(doc)) {
            Some(now) => resolved.push(now),
            None => stale += 1,
        }
    }
    Ok((resolved, stale))
}

/// The rows with what they get, without those that aren't any more what the plan was made from.
fn changed_rows(project: &Project, found: &Found, rows: &[(Match, ValueRow)]) -> Result<(Vec<(u32, ValueRow)>, usize)> {
    let docs = docs(project)?;
    let change = |(found_at, new): &(Match, ValueRow)| {
        let doc = docs.get(&found.file(*found_at).path)?;
        let (old, id) = (found.row(*found_at)?, found.spots(*found_at)?.resolve(doc)?.row?);
        let is_same =
            |now: &ValueRow| now.value.is_same(&old.value) && now.id == old.id && now.time_of_day == old.time_of_day;
        doc.row(id).filter(|now| is_same(now)).map(|_| (id, new.clone()))
    };
    let changes: Vec<_> = rows.iter().filter_map(change).collect();
    let stale = rows.len() - changes.len();
    Ok((changes, stale))
}

fn docs(project: &Project) -> Result<HashMap<&VfsPath, &GparamDoc>> {
    Ok(project.parts.get::<GparamFiles>()?.docs().map(|doc| (&doc.file.path, doc)).collect())
}

/// The plan was made from what is there no more, so it goes. What was found stays, to look at it.
fn done(project: &mut Project, view: u32, applied: Applied) -> Result<State> {
    let words = project.shared.get::<Localization>();
    tracing::info!("{}", words.format("GPARAM_MassEditTool_Applied_Log", &[&applied.count, &applied.stale]));
    if let Some(work) = project.parts.get_or_default::<Works>().0.get_mut(&view) {
        work.plan = None;
        work.applied = Some(applied);
    }
    state(project, view)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "GparamMassEditShown")]
pub struct ShownArgs {
    pub view: u32,
    /// Of the list of what was found.
    pub search: String,
    pub exact: bool,
}

/// The arguments of both lists. The one cell of a row is its text.
#[derive(Debug, Clone, Deserialize)]
struct ListArgs {
    view: u32,
    /// Of what was found, or of the plan.
    id: u32,
    #[serde(flatten)]
    search: Search,
    /// Instead of the changes, the values that are left out for the reason with this index.
    skipped: Option<usize>,
}

/// `gparam/mass-edit/matches`
struct Matches;

impl Matches {
    fn found<'a>(project: &'a Project, args: &ListArgs) -> Result<Option<&'a FoundValues>> {
        Ok(work(project, args.view)?.map(|(_, found)| found).filter(|found| found.id == args.id))
    }
}

impl ListSource for Matches {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let Some(found) = Self::found(project, &args)? else { return Ok(ListContent::default()) };
        let words = project.shared.get::<Localization>();
        let Search { search, exact } = &args.search;
        Ok(content(matching(found.found.matches.len(), search, *exact, |row| found.text(&words, row))))
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let Some(found) = Self::found(project, &args)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let words = project.shared.get::<Localization>();
        let row = |id: &u32| {
            let found_at = found.found.matches.get(*id as usize);
            let row = found_at.map(|found_at| (*found_at, found.text(&words, *id as usize)));
            list_row(project, args.view, &found.found, *id, row)
        };
        ids.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let target = Self::found(project, &args)?.and_then(|found| {
            let found_at = found.found.matches.get(clicked(&selection)?)?;
            Some(Shown::new(&found.found, *found_at))
        });
        show(project, args.view, target)
    }
}

/// `gparam/mass-edit/changes`
struct Changes;

/// The rows of that list.
struct Listed<'a> {
    found: &'a FoundValues,
    plan: &'a Plan,
    skipped: Option<&'a [Match]>,
    words: Arc<Localization>,
}

impl<'a> Listed<'a> {
    fn new(project: &'a Project, args: &ListArgs) -> Result<Option<Self>> {
        let Some((work, found)) = work(project, args.view)? else { return Ok(None) };
        let planned = work.plan.as_ref().filter(|(planned, _)| planned.id == args.id);
        let Some(plan) = planned.and_then(|(_, plan)| plan.as_ref()) else { return Ok(None) };
        let skipped = args.skipped.map(|reason| match plan {
            Plan::Edit(plan) => plan.skips.get_index(reason).map_or(&[][..], |(_, rows)| rows),
            Plan::Duplicate(_) => &[],
        });
        Ok(Some(Self { found, plan, skipped, words: project.shared.get() }))
    }

    fn len(&self) -> usize {
        self.skipped.map_or(self.plan.len(), <[_]>::len)
    }

    fn found(&self, row: usize) -> Option<Match> {
        self.skipped.map_or_else(|| self.plan.found(row), |skipped| skipped.get(row).copied())
    }

    fn text(&self, row: usize) -> String {
        let label = self.found(row).map(|found| self.found.label(found)).unwrap_or_default();
        match (self.skipped, self.plan) {
            (Some(_), _) => label,
            (None, Plan::Edit(plan)) => {
                let change = &plan.changes[row];
                let part = self.words.get(match change.part {
                    RowPart::Value => "GPARAM_MassEditTool_Field_Value",
                    RowPart::Id => "GPARAM_MassEditTool_Field_ID",
                    RowPart::TimeOfDay => "GPARAM_MassEditTool_Field_Time_Of_Day",
                });
                format!("{label}  {part}: {} -> {}", change.old, change.new)
            }
            (None, Plan::Duplicate(plan)) => format!("{label}  -> [{}]", plan.copies[row].1),
        }
    }
}

impl ListSource for Changes {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let Some(listed) = Listed::new(project, &args)? else { return Ok(ListContent::default()) };
        let Search { search, exact } = &args.search;
        Ok(content(matching(listed.len(), search, *exact, |row| listed.text(row))))
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let Some(listed) = Listed::new(project, &args)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let row = |id: &u32| {
            let row = listed.found(*id as usize).map(|found| (found, listed.text(*id as usize)));
            list_row(project, args.view, &listed.found.found, *id, row)
        };
        ids.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let target = Listed::new(project, &args)?
            .and_then(|listed| Some(Shown::new(&listed.found.found, listed.found(clicked(&selection)?)?)));
        show(project, args.view, target)
    }
}
