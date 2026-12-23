//! What a view has found and will change (`ParamStructuredMassEdit.cs`). The page has the inputs; what they gave is kept here,
//! as it can be every row of the game.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, Description, DocId, ListRow, ListSource, Part, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter as TextFilter};
use sb_edit::{Compound, Edit};
use sb_project::project_model::names::culture_order;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::planner::{self, Change, FieldInfo, FieldKind, Filter, Match, Operator, Plan, Step};
use crate::assets::ParamAssets;
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{DeleteRows, FieldEdit, ParamView, ParamViews, SetFields, HISTORY};

pub fn register(r: &mut Registry) {
    r.list("param/structured/matches", Arc::new(MatchList));
    r.list("param/structured/changes", Arc::new(ChangeList));
    r.query("param/structured/params", |project, (): ()| param_names(project));
    r.query("param/structured/fields", fields);
    r.query("param/structured/state", |project, args: Of| state(project, args.view));
    r.query("param/structured/shown", shown_rows);
    r.edit("param/structured/find", find);
    r.edit("param/structured/clear", |project, args: Of| {
        Structured::forget(project, args.view);
        Ok(())
    });
    r.edit("param/structured/plan", plan);
    r.edit("param/structured/apply", apply);
    r.edit("param/structured/delete", delete);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "StructuredOf")]
pub struct Of {
    pub view: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MassEditScope")]
pub enum Scope {
    /// Of the param that the view shows.
    SelectedRows,
    ActiveParam,
    ChosenParams,
    AllParams,
}

/// Where to look, and for what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MassEditQuery")]
pub struct Query {
    pub scope: Scope,
    /// The names for `ChosenParams`.
    pub params: Vec<String>,
    pub filter: Filter,
}

/// The work of each view.
#[derive(Default)]
pub struct Structured(HashMap<u32, Work>);

impl Part for Structured {}

impl Structured {
    /// For a view that is closed as well: the next one can get its number.
    pub(crate) fn forget(project: &mut Project, view: u32) {
        project.parts.get_or_default::<Self>().0.remove(&view);
    }
}

#[derive(Default)]
struct Work {
    found: Option<Found>,
    problem: Option<String>,
    plan: Option<Planned>,
    applied: Option<Applied>,
}

struct Found {
    id: u32,
    query: Query,
    matches: Vec<Match>,
    /// How many params have one.
    params: usize,
    at: Moment,
}

struct Planned {
    /// Of the changes, one after the other.
    ids: Range<u32>,
    steps: Vec<Step>,
    plan: Plan,
    /// The change that was clicked last.
    clicked: Option<u32>,
}

/// What the rows were found in. When it is another one, they may not be what would be found now.
#[derive(Debug, PartialEq, Eq)]
struct Moment {
    /// Every param with its version.
    params: Vec<(DocId, Option<u32>)>,
    param: Option<DocId>,
    /// Only for `SelectedRows`.
    rows: Vec<u32>,
}

impl Moment {
    fn now(project: &Project, view: u32, scope: Scope) -> Result<Self> {
        let banks = project.parts.get::<ParamBanks>()?;
        let view = project.parts.get::<ParamViews>()?.get(view)?;
        let depends_on_view = matches!(scope, Scope::SelectedRows | Scope::ActiveParam);
        Ok(Self {
            // Not `ParamDoc::changes`, which also counts what a preview does and takes back
            params: banks.primary.docs().map(|doc| (doc.id, project.documents().version(doc.id))).collect(),
            param: shown(view).filter(|_| depends_on_view),
            rows: if scope == Scope::SelectedRows { view.rows().to_vec() } else { Vec::new() },
        })
    }
}

/// The param that a view shows. A stay param has no rows.
fn shown(view: &ParamView) -> Option<DocId> {
    view.param().filter(|_| view.stay().is_none())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MassEditAction")]
pub enum Action {
    Edit,
    Delete,
}

/// What was done with the rows found. They have to be found again before anything else is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MassEditApplied")]
pub struct Applied {
    pub action: Action,
    /// Fields that were changed, or rows that were deleted.
    pub count: usize,
}

/// Changes with every `view-changed` of the view and every `doc-changed`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "StructuredState")]
pub struct State {
    /// The param that the view shows.
    pub param: Option<String>,
    /// How many of its rows are selected.
    pub selected: usize,
    /// Why the last search found nothing.
    pub problem: Option<String>,
    pub found: Option<FoundRows>,
    pub plan: Option<PlannedChanges>,
    pub applied: Option<Applied>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct FoundRows {
    /// Another one each time.
    pub id: u32,
    pub query: Query,
    pub rows: usize,
    pub params: usize,
    /// The params, or what the scope is about, have changed since.
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct PlannedChanges {
    /// Another one each time.
    pub id: u32,
    /// Those that it was made with, also the ones that weren't filled in.
    pub steps: Vec<Step>,
    pub changes: usize,
    pub rows: usize,
    pub params: usize,
    pub unchanged: usize,
    pub skipped: usize,
    pub skips: Vec<Skips>,
}

/// Changes that can't be made, for one reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MassEditSkips")]
pub struct Skips {
    pub reason: String,
    pub count: usize,
}

fn work(project: &Project, view: u32) -> Option<&Work> {
    project.parts.get::<Structured>().ok()?.0.get(&view)
}

fn refused(project: &Project, key: &str) -> AppError {
    AppError::refused(project.shared.get::<Localization>().get(key))
}

/// What a view has found, when it is still what it would find.
fn fresh(project: &Project, view: u32) -> Result<(&Work, &Found)> {
    let work = work(project, view).and_then(|work| Some((work, work.found.as_ref()?)));
    let (work, found) = work.ok_or_else(|| refused(project, "PARAM_StructuredMassEdit_Edit_No_Matches"))?;
    match is_stale(project, view, found)? {
        true => Err(refused(project, "PARAM_StructuredMassEdit_Changes_Stale")),
        false => Ok((work, found)),
    }
}

fn is_stale(project: &Project, view: u32, found: &Found) -> Result<bool> {
    Ok(Moment::now(project, view, found.query.scope)? != found.at)
}

fn state(project: &Project, view: u32) -> Result<State> {
    let banks = project.parts.get::<ParamBanks>()?;
    let shown_view = project.parts.get::<ParamViews>()?.get(view)?;
    let param = shown(shown_view).and_then(|param| banks.doc(param));
    let mut state = State {
        param: param.map(|doc| doc.name.clone()),
        selected: if param.is_some() { shown_view.rows().len() } else { 0 },
        problem: None,
        found: None,
        plan: None,
        applied: None,
    };
    let Some(work) = work(project, view) else { return Ok(state) };
    state.problem = work.problem.clone();
    state.applied = work.applied;
    if let Some(found) = &work.found {
        state.found = Some(FoundRows {
            id: found.id,
            query: found.query.clone(),
            rows: found.matches.len(),
            params: found.params,
            stale: is_stale(project, view, found)?,
        });
    }
    state.plan = work.plan.as_ref().map(|Planned { ids, steps, plan, .. }| PlannedChanges {
        id: ids.start,
        steps: steps.clone(),
        changes: plan.changes.len(),
        rows: plan.rows,
        params: plan.params,
        unchanged: plan.unchanged,
        skipped: plan.skips.values().map(Vec::len).sum(),
        skips: plan.skips.iter().map(|(reason, rows)| Skips { reason: reason.clone(), count: rows.len() }).collect(),
    });
    Ok(state)
}

/// The params of the project, in the order in which they are searched.
fn sorted(banks: &ParamBanks) -> Vec<&ParamDoc> {
    let mut docs: Vec<_> = banks.primary.docs().collect();
    docs.sort_by(|a, b| culture_order(&a.name, &b.name));
    docs
}

fn param_names(project: &Project) -> Result<Vec<String>> {
    Ok(sorted(project.parts.get::<ParamBanks>()?).into_iter().map(|doc| doc.name.clone()).collect())
}

fn in_scope<'a>(banks: &'a ParamBanks, view: &ParamView, scope: Scope, chosen: &[String]) -> Vec<&'a ParamDoc> {
    match scope {
        Scope::SelectedRows | Scope::ActiveParam => {
            shown(view).and_then(|param| banks.doc(param)).into_iter().collect()
        }
        Scope::ChosenParams => sorted(banks).into_iter().filter(|doc| chosen.contains(&doc.name)).collect(),
        Scope::AllParams => sorted(banks),
    }
}

/// Whose fields to give.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "MassEditFieldsOf")]
pub enum FieldsOf {
    /// Those of the params in it.
    Scope { scope: Scope, params: Vec<String> },
    /// Those of the rows found.
    Found,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MassEditFieldsIn")]
pub struct FieldsIn {
    pub view: u32,
    pub of: FieldsOf,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MassEditField")]
pub struct Field {
    /// Its internal name.
    pub field: String,
    /// With its other name, and how many have it when not all do.
    pub label: String,
    pub kind: FieldKind,
    /// As .NET calls it.
    pub type_name: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "MassEditFields")]
pub struct Fields {
    pub fields: Vec<Field>,
    /// What can change each kind. The first is the default.
    pub operators: Vec<(FieldKind, Vec<Operator>)>,
}

fn infos(project: &Project, args: &FieldsIn) -> Result<(Vec<FieldInfo>, usize)> {
    let banks = project.parts.get::<ParamBanks>()?;
    let params: Vec<_> = match &args.of {
        FieldsOf::Scope { scope, params } => {
            let view = project.parts.get::<ParamViews>()?.get(args.view)?;
            in_scope(banks, view, *scope, params).into_iter().map(|doc| (doc, 1)).collect()
        }
        FieldsOf::Found => {
            let found = work(project, args.view).and_then(|work| work.found.as_ref());
            let matches = found.map_or(&[][..], |found| &found.matches);
            let count = |matches: &[Match]| Some((banks.doc(matches[0].doc)?, matches.len()));
            matches.chunk_by(|a, b| a.doc == b.doc).filter_map(count).collect()
        }
    };
    let settings = project.shared.get::<Settings>();
    let assets = project.parts.get::<ParamAssets>()?;
    let total = params.iter().map(|(_, count)| count).sum();
    Ok((planner::fields(assets, &settings.param_editor.ParamEditor_Annotation_Language, &params), total))
}

fn fields(project: &Project, args: FieldsIn) -> Result<Fields> {
    let words = project.shared.get::<Localization>();
    let (infos, total) = infos(project, &args)?;
    let field = |info: FieldInfo| {
        let mut label = info.field.clone();
        if info.name != info.field {
            label = format!("{label}  ({})", info.name);
        }
        if info.count < total {
            let count = words.format("PARAM_StructuredMassEdit_Field_Count", &[&info.count, &total]);
            label = format!("{label}  {count}");
        }
        Field { label, kind: info.kind, type_name: info.type_name, field: info.field }
    };
    let kinds = [FieldKind::Number, FieldKind::Text, FieldKind::Unsupported];
    Ok(Fields {
        fields: infos.into_iter().map(field).collect(),
        operators: kinds.map(|kind| (kind, Operator::of(kind).to_vec())).to_vec(),
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MassEditFind")]
pub struct Find {
    pub view: u32,
    pub query: Query,
}

fn find(project: &mut Project, args: Find) -> Result<State> {
    let words = project.shared.get::<Localization>();
    let Find { view, query } = args;
    let mut work = Work { problem: planner::filter_problem(&query.filter, &words), ..Work::default() };
    if work.problem.is_none() {
        match look(project, view, query) {
            Ok(found) => work.found = Some(found),
            Err(error) => {
                let problem = words.format("PARAM_StructuredMassEdit_Problem_Find", &[&error.message]);
                tracing::error!("{problem}");
                work.problem = Some(problem);
            }
        }
    }
    project.parts.get_or_default::<Structured>().0.insert(view, work);
    state(project, view)
}

fn look(project: &Project, view: u32, query: Query) -> Result<Found> {
    let at = Moment::now(project, view, query.scope)?;
    let banks = project.parts.get::<ParamBanks>()?;
    let view = project.parts.get::<ParamViews>()?.get(view)?;
    let params = in_scope(banks, view, query.scope, &query.params);
    let selected: Option<HashSet<_>> =
        (query.scope == Scope::SelectedRows).then(|| view.rows().iter().copied().collect());
    let matches = planner::find(banks, &params, selected.as_ref(), &query.filter)?;
    let params = matches.chunk_by(|a, b| a.doc == b.doc).count();
    Ok(Found { id: project.new_id(), query, matches, params, at })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MassEditSteps")]
pub struct Steps {
    pub view: u32,
    /// Those that aren't filled in yet are left out.
    pub steps: Vec<Step>,
}

/// Works out what the steps do to the rows found. There is no plan without a step, and none after one was applied.
fn plan(project: &mut Project, args: Steps) -> Result<State> {
    let Steps { view, steps } = args;
    let (infos, _) = infos(project, &FieldsIn { view, of: FieldsOf::Found })?;
    let kind = |step: &Step| infos.iter().find(|info| info.field == step.field).map(|info| info.kind);
    let complete = |step: &&Step| step.is_complete(kind(step).unwrap_or(FieldKind::Unsupported));
    let complete: Vec<_> = steps.iter().filter(complete).cloned().collect();
    let words = project.shared.get::<Localization>();
    let banks = project.parts.get::<ParamBanks>()?;
    let planned = match work(project, view) {
        Some(Work { found: Some(found), applied: None, .. }) if !complete.is_empty() => {
            let plan = planner::plan(banks, &words, &found.matches, &complete)?;
            Some(Planned { ids: project.ids(plan.changes.len().max(1) as u32), steps, plan, clicked: None })
        }
        _ => None,
    };
    if let Some(work) = project.parts.get_or_default::<Structured>().0.get_mut(&view) {
        work.plan = planned;
    }
    state(project, view)
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MassEditApply")]
pub struct Apply {
    pub view: u32,
    /// The id of the plan that the user sees. Another one can have been made since.
    pub plan: u32,
}

fn apply(project: &mut Project, args: Apply) -> Result<State> {
    let view = args.view;
    project.take_back()?;
    let planned = fresh(project, view)?.0.plan.as_ref().filter(|planned| planned.ids.start == args.plan);
    let planned = planned.ok_or_else(|| refused(project, "PARAM_StructuredMassEdit_Changes_Replaced"))?;
    let plan = &planned.plan;
    let edit = |change: &Change| FieldEdit { row: change.found.row, field: change.field, value: change.new.clone() };
    let count = plan.changes.len();
    let words = project.shared.get::<Localization>();
    let description = words.format("PARAM_StructuredMassEdit_Action_Edit", &[&count, &plan.rows]);
    if let Some(action) = SetFields::new(project, plan.changes.iter().map(edit).collect())? {
        project.execute(HISTORY, Box::new(action.described(Description::new(description))))?;
        done(project, view, Applied { action: Action::Edit, count });
    }
    state(project, view)
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MassEditDelete")]
pub struct Delete {
    pub view: u32,
    /// The id of the rows found that the user sees. Others can have been found since.
    pub found: u32,
}

fn delete(project: &mut Project, args: Delete) -> Result<State> {
    let view = args.view;
    project.take_back()?;
    let found = fresh(project, view)?.1;
    if found.id != args.found {
        return Err(refused(project, "PARAM_StructuredMassEdit_Changes_Replaced"));
    }
    let count = found.matches.len();
    // What else is selected stays so, in every view
    let delete = |matches: &[Match]| {
        let rows = matches.iter().map(|found| found.row).collect();
        Box::new(DeleteRows::new(project, matches[0].doc, rows, None)) as Box<dyn sb_contract::Action>
    };
    let actions: Vec<_> = found.matches.chunk_by(|a, b| a.doc == b.doc).map(delete).collect();
    if !actions.is_empty() {
        let words = project.shared.get::<Localization>();
        let description = Description::new(words.format("PARAM_StructuredMassEdit_Action_Delete", &[&count]));
        project.execute(HISTORY, Box::new(Compound::new(description, actions)))?;
        done(project, view, Applied { action: Action::Delete, count });
    }
    state(project, view)
}

/// The plan was read from what is there no more, so it goes. The rows stay, to see what they are now.
fn done(project: &mut Project, view: u32, applied: Applied) {
    let key = match applied.action {
        Action::Edit => "PARAM_StructuredMassEdit_Applied",
        Action::Delete => "PARAM_StructuredMassEdit_Deleted",
    };
    tracing::info!("{}", project.shared.get::<Localization>().format(key, &[&applied.count]));
    if let Some(work) = project.parts.get_or_default::<Structured>().0.get_mut(&view) {
        work.plan = None;
        work.applied = Some(applied);
    }
}

/// The arguments of both lists. The one cell of a row is its text.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct ListArgs {
    view: u32,
    /// With the syntax of every search box.
    search: String,
    exact: bool,
    /// Instead of the rows found, those that are skipped for the reason with this index.
    skipped: Option<usize>,
}

/// The rows of a list with their texts.
fn content<'a>(
    project: &Project,
    args: &ListArgs,
    rows: impl Iterator<Item = (u32, &'a Match)>,
    text: impl Fn(&ParamBanks, u32, &Match) -> Option<String>,
) -> Result<ListContent> {
    let banks = project.parts.get::<ParamBanks>()?;
    let filter = TextFilter::parse(&args.search, args.exact);
    let mut content = ListContent::default();
    for (id, found) in rows {
        if content.docs.last() != Some(&found.doc) && banks.doc(found.doc).is_some() {
            content.docs.push(found.doc);
        }
        let Some(text) = text(banks, id, found) else { continue };
        if filter.matches(&Candidate::new(&text)) {
            content.rows.push(id);
        }
    }
    Ok(content)
}

/// How a row is shown that belongs to one of a param.
fn list_row(id: u32, found: &Match, text: Option<String>, view: &ParamView) -> ListRow {
    let Some(text) = text else { return ListRow::gone(id) };
    let is_shown = shown(view) == Some(found.doc);
    ListRow {
        selected: is_shown && view.is_selected(found.row),
        active: is_shown && view.active_row() == Some(found.row),
        ..ListRow::new(id, vec![text])
    }
}

/// Shows a row in the view.
fn show(project: &mut Project, view: u32, found: Match) -> Result<()> {
    if found.label(project.parts.get::<ParamBanks>()?).is_none() {
        return Ok(());
    }
    ParamViews::update(project, view, |view| {
        view.select_param(found.doc);
        view.select_row(Some(found.row));
    })?;
    ParamViews::activate(project, view)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MassEditShown")]
pub struct Shown {
    pub view: u32,
    /// Of the list of the rows found.
    pub search: String,
    pub exact: bool,
}

/// How many of the rows found their list shows.
fn shown_rows(project: &Project, args: Shown) -> Result<usize> {
    let Shown { view, search, exact } = args;
    Ok(MatchList::content(project, &ListArgs { view, search, exact, skipped: None })?.rows.len())
}

/// Rows that were deleted meanwhile are left out.
struct MatchList;

impl MatchList {
    fn matches<'a>(project: &'a Project, args: &ListArgs) -> &'a [Match] {
        let work = work(project, args.view);
        let matches = work.and_then(|work| match args.skipped {
            Some(reason) => work.plan.as_ref()?.plan.skips.get_index(reason).map(|(_, rows)| rows),
            None => work.found.as_ref().map(|found| &found.matches),
        });
        matches.map_or(&[], Vec::as_slice)
    }

    fn content(project: &Project, args: &ListArgs) -> Result<ListContent> {
        // Two steps can skip a row for the same reason
        let mut seen = HashSet::new();
        let rows = Self::matches(project, args).iter().filter(|found| seen.insert(found.row));
        content(project, args, rows.map(|found| (found.row, found)), |banks, _, found| found.label(banks))
    }
}

impl ListSource for MatchList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        Self::content(project, &super::parsed(args)?)
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = super::parsed(args)?;
        let banks = project.parts.get::<ParamBanks>()?;
        let view = project.parts.get::<ParamViews>()?.get(args.view)?;
        let row = |id: &u32| match banks.doc_of(*id) {
            Some(doc) => {
                let found = Match { doc, row: *id };
                list_row(*id, &found, found.label(banks), view)
            }
            None => ListRow::gone(*id),
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = super::parsed(args)?;
        let row = selection.active.or(selection.ids.first().copied());
        let doc = row.and_then(|row| project.parts.get::<ParamBanks>().ok()?.doc_of(row));
        let Some((row, doc)) = row.zip(doc) else { return Ok(()) };
        show(project, args.view, Match { doc, row })
    }
}

struct ChangeList;

impl ChangeList {
    fn change(project: &Project, view: u32, id: u32) -> Option<&Change> {
        let Planned { ids, plan, .. } = work(project, view)?.plan.as_ref()?;
        plan.changes.get(id.checked_sub(ids.start)? as usize)
    }

    /// `NpcParam  100  Wolf  hp: 1 -> 2`
    fn text(banks: &ParamBanks, change: &Change) -> Option<String> {
        let label = change.found.label(banks)?;
        Some(format!("{label}  {}: {} -> {}", change.name, change.old, change.new))
    }
}

impl ListSource for ChangeList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = super::parsed(args)?;
        let Some(Planned { ids, plan, .. }) = work(project, args.view).and_then(|work| work.plan.as_ref()) else {
            return Ok(ListContent::default());
        };
        let rows = ids.clone().zip(&plan.changes).map(|(id, change)| (id, &change.found));
        content(project, &args, rows, |banks, id, _| Self::text(banks, Self::change(project, args.view, id)?))
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = super::parsed(args)?;
        let banks = project.parts.get::<ParamBanks>()?;
        let view = project.parts.get::<ParamViews>()?.get(args.view)?;
        let change = |id: u32| Self::change(project, args.view, id);
        let clicked = work(project, args.view).and_then(|work| work.plan.as_ref()?.clicked);
        let clicked =
            clicked.filter(|id| change(*id).is_some_and(|change| view.active_row() == Some(change.found.row)));
        let row = |id: &u32| {
            let Some(found) = change(*id) else { return ListRow::gone(*id) };
            let row = list_row(*id, &found.found, Self::text(banks, found), view);
            // A row can have several, and the list goes on from the one that is active
            let is_first = || change(id - 1).is_none_or(|before| before.found != found.found);
            ListRow { active: row.active && clicked.map_or_else(is_first, |clicked| clicked == *id), ..row }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = super::parsed(args)?;
        let id = selection.active.or(selection.ids.first().copied());
        let Some(Change { found, .. }) = id.and_then(|id| Self::change(project, args.view, id)) else { return Ok(()) };
        let found = *found;
        let work = project.parts.get_or_default::<Structured>().0.get_mut(&args.view);
        if let Some(planned) = work.and_then(|work| work.plan.as_mut()) {
            planned.clicked = id;
        }
        show(project, args.view, found)
    }
}
