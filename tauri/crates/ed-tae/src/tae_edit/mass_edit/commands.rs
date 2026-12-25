use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListRow, ListSource};
use sb_contract::{AppError, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{
    condition_fields, event_types, new_event_fields, step_fields, Applied, FormField, MassEdit, MassEditFilter,
    MassEditPlan, MassEditTarget,
};
use crate::tae_data::TimeActBanks;
use crate::tae_edit::commands::OfView;
use crate::tae_edit::finds::{self, Find, FindScope, Finder, FoundMatch, TimeActFinds};
use crate::tae_edit::query::SearchQuery;
use crate::tae_edit::TimeActViews;

/// How many skipped matches are named for each reason, and how many reasons are given.
const MOST_SKIPS: usize = 200;

pub fn register(r: &mut Registry) {
    r.task("tae/search", |cx, args: SearchArgs| finds::search(&cx, args.view, args.scope, &args.query));
    r.edit("tae/found/clear", |project, args: OfFinder| {
        TimeActFinds::clear(project, args.view, args.finder);
        Ok(())
    });
    r.query("tae/found/state", found_state);
    r.task("tae/found/show", |cx, args: ShowFound| finds::show(&cx, args.view, args.finder, args.found));
    r.list("tae/found", Arc::new(FoundList));

    r.task("tae/mass-edit/find", |cx, args: FindArgs| super::find(&cx, args.view, args.scope, &args.filter));
    r.task("tae/mass-edit/plan", |cx, args: PlanArgs| super::plan(&cx, args.view, &args.edit));
    r.task("tae/mass-edit/apply", |cx, args: OfView| super::apply(&cx, args.view));
    r.task("tae/mass-edit/delete", |cx, args: OfView| super::delete(&cx, args.view));
    r.query("tae/mass-edit/skips", skips);
    r.list("tae/mass-edit/plan", Arc::new(PlanList));

    r.query("tae/mass-edit/event-types", |project, args: OfView| {
        let types = event_types(project, args.view)?.into_iter();
        Ok(types.map(|(event_type, label)| EventType { event_type, label }).collect::<Vec<_>>())
    });
    r.query("tae/mass-edit/condition-fields", |project, args: ConditionFields| {
        condition_fields(project, args.view, args.target, args.event_type)
    });
    r.query("tae/mass-edit/step-fields", |project, args: OfView| step_fields(project, args.view));
    r.query("tae/mass-edit/new-event-fields", |project, args: NewEventFields| -> Result<Vec<FormField>> {
        new_event_fields(project, args.view, args.event_type)
    });
}

/// In all sources, or in what the view shows. The results are in the list `tae/found`, and grow while the task runs.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct SearchArgs {
    pub view: u32,
    pub scope: FindScope,
    pub query: SearchQuery,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfFinder {
    pub view: u32,
    pub finder: Finder,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct ShowFound {
    pub view: u32,
    pub finder: Finder,
    /// The id of the row in `tae/found` or `tae/mass-edit/plan`.
    pub found: u32,
}

/// The matches are in the list `tae/found` of [`Finder::MassEdit`].
#[derive(Debug, Clone, Deserialize, TS)]
pub struct FindArgs {
    pub view: u32,
    pub scope: FindScope,
    pub filter: MassEditFilter,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct PlanArgs {
    pub view: u32,
    pub edit: MassEdit,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConditionFields {
    pub view: u32,
    pub target: MassEditTarget,
    /// The one that was chosen. Without it there are only the times.
    pub event_type: Option<i32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NewEventFields {
    pub view: u32,
    pub event_type: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EventType {
    pub event_type: i32,
    /// `[1] ChrActionFlag`
    pub label: String,
}

/// What a search or a mass edit of a view has found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FoundState {
    pub scope: FindScope,
    pub is_running: bool,
    /// There is more than is kept.
    pub is_truncated: bool,
    /// The view has something else selected since.
    pub is_stale: bool,
    pub is_about_events: bool,
    pub count: usize,
    /// In how many animations and sources the matches are.
    pub animations: usize,
    pub sources: usize,
    /// How many events the animations have that were found. 0 when the matches are events.
    pub events_in_animations: usize,
    pub plan: Option<PlanState>,
    /// What was done to the matches. They have to be looked for again then.
    pub applied: Option<Applied>,
}

/// What a mass edit will do. Its lines are in the list `tae/mass-edit/plan`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct PlanState {
    /// How many events or animations are changed or added.
    pub count: usize,
    pub lines: usize,
    pub animations: usize,
    /// How many have the new values already.
    pub unchanged: usize,
    pub skipped: usize,
}

impl From<&MassEditPlan> for PlanState {
    fn from(plan: &MassEditPlan) -> Self {
        let MassEditPlan { rows, skips, unchanged, animations, .. } = plan;
        let (count, lines) = (plan.count(), rows.len());
        Self { count, lines, animations: *animations, unchanged: *unchanged, skipped: skips.len() }
    }
}

/// The matches that a mass edit leaves out for one reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct SkipGroup {
    /// Empty for the last group when there are too many reasons to give them all.
    pub reason: String,
    pub count: usize,
    /// The first of them.
    pub first: Vec<SkippedMatch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct SkippedMatch {
    /// The id of the row in `tae/found`.
    pub found: u32,
    pub label: String,
}

fn found_state(project: &Project, args: OfFinder) -> Result<Option<FoundState>> {
    let Some(find) = TimeActFinds::get(project, args.view, args.finder) else { return Ok(None) };
    // Those of an animation are together, and those of a source
    let (mut animations, mut sources, mut events) = (0, 0, 0);
    let mut last: Option<&FoundMatch> = None;
    for found in &find.matches {
        let is_new = last.is_none_or(|last| !Arc::ptr_eq(&last.animation, &found.animation));
        animations += usize::from(is_new);
        sources += usize::from(last.is_none_or(|last| last.time_act.source != found.time_act.source));
        events += if is_new && !find.is_about_events { found.animation.events.len() } else { 0 };
        last = Some(found);
    }
    let Find { scope, is_running, is_truncated, is_about_events, ref matches, .. } = *find;
    Ok(Some(FoundState {
        scope,
        is_running,
        is_truncated,
        is_stale: find.is_stale(project, args.view),
        is_about_events,
        count: matches.len(),
        animations,
        sources,
        events_in_animations: events,
        plan: find.plan.as_deref().map(PlanState::from),
        applied: find.applied,
    }))
}

fn plan_of(project: &Project, view: u32) -> Option<(&Find, &MassEditPlan)> {
    let find = TimeActFinds::get(project, view, Finder::MassEdit)?;
    Some((find, find.plan.as_deref()?))
}

/// In the order that the reasons first come up. A reason can name an ID, so there can be as many as matches: the last group
/// has those that are too many, without a reason.
fn skips(project: &Project, args: OfView) -> Result<Vec<SkipGroup>> {
    let Some((find, plan)) = plan_of(project, args.view) else { return Ok(Vec::new()) };
    let mut groups: Vec<SkipGroup> = Vec::new();
    let mut places = HashMap::new();
    for skip in &plan.skips {
        let new = places.len().min(MOST_SKIPS);
        let at = *places.entry(&skip.reason).or_insert(new);
        if at == groups.len() {
            let reason = if at < MOST_SKIPS { skip.reason.clone() } else { String::new() };
            groups.push(SkipGroup { reason, count: 0, first: Vec::new() });
        }
        let group = &mut groups[at];
        group.count += 1;
        if group.first.len() < MOST_SKIPS {
            group.first.push(SkippedMatch { found: find.ids()[skip.found], label: skip.text.clone() });
        }
    }
    Ok(groups)
}

/// The arguments of the lists `tae/found` and `tae/mass-edit/plan`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct ListArgs {
    view: u32,
    /// Only for `tae/found`.
    finder: Option<Finder>,
    filter: String,
    exact: bool,
}

fn parsed(args: &Json) -> Result<ListArgs> {
    ListArgs::deserialize(args).map_err(|error| AppError::invalid(error.to_string()))
}

/// The ids of the texts that match.
fn filtered<'a>(args: &ListArgs, texts: impl Iterator<Item = (u32, &'a str)>) -> ListContent {
    let filter = Filter::parse(&args.filter, args.exact);
    let is_wanted = |(_, text): &(u32, &str)| filter.is_empty() || filter.matches(&Candidate::new(text));
    ListContent { rows: texts.filter(is_wanted).map(|(id, _)| id).collect(), docs: Vec::new() }
}

/// Whether the view has a match selected.
fn is_selected(project: &Project, view: u32, found: &FoundMatch) -> Result<bool> {
    let view = project.parts.get::<TimeActViews>()?.get(view)?;
    let located = found.locate(project.parts.get::<TimeActBanks>()?);
    Ok(located.is_some_and(|now| {
        view.animation() == Some(now.animation.uid) && now.event.is_none_or(|event| view.events().contains(&event.uid))
    }))
}

fn row(project: &Project, view: u32, id: u32, text: &str, found: Option<&Arc<FoundMatch>>) -> Result<ListRow> {
    let selected = found.map_or(Ok(false), |found| is_selected(project, view, found))?;
    Ok(ListRow { selected, ..ListRow::new(id, vec![text.to_owned()]) })
}

/// What a tool of a view has found.
struct FoundList;

impl FoundList {
    fn find<'a>(project: &'a Project, args: &ListArgs) -> Option<&'a Find> {
        TimeActFinds::get(project, args.view, args.finder?)
    }
}

impl ListSource for FoundList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = parsed(args)?;
        let texts = |find: &'_ Find| {
            let texts = find.matches.iter().map(|found| found.label.as_str());
            filtered(&args, find.ids().iter().copied().zip(texts))
        };
        Ok(Self::find(project, &args).map(texts).unwrap_or_default())
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = parsed(args)?;
        let find = Self::find(project, &args);
        let row = |id: &u32| match find.and_then(|find| find.with_id(*id)) {
            Some(found) => row(project, args.view, *id, &found.label, Some(found)),
            None => Ok(ListRow::gone(*id)),
        };
        ids.iter().map(row).collect()
    }
}

/// What a mass edit will do.
struct PlanList;

impl ListSource for PlanList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = parsed(args)?;
        let Some((find, plan)) = plan_of(project, args.view) else { return Ok(ListContent::default()) };
        Ok(filtered(&args, (find.plan_rows..).zip(plan.rows.iter().map(|row| row.text.as_str()))))
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = parsed(args)?;
        let plan = plan_of(project, args.view);
        let line = |id: u32| {
            let (find, plan) = plan?;
            let line = plan.rows.get(id.checked_sub(find.plan_rows)? as usize)?;
            Some((line, find.matches.get(line.found)))
        };
        let row = |id: &u32| match line(*id) {
            Some((line, found)) => row(project, args.view, *id, &line.text, found),
            None => Ok(ListRow::gone(*id)),
        };
        ids.iter().map(row).collect()
    }
}
