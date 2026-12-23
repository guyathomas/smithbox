//! Changing, deleting, adding and copying many events and animations at once (`Tools/MassEdit/`).
//!
//! [`find`] looks for the matches, which stay with the view ([`TimeActFinds`]). [`plan`] works out what is to be done to
//! them, for the page to show, and [`apply`] does just that, as one step. [`delete`] needs no plan.
//!
//! [`TimeActFinds`]: super::TimeActFinds

mod apply;
pub(super) mod commands;
mod fields;
mod filter;
mod plan;
mod steps;

use std::collections::BTreeMap;
use std::sync::Arc;

use sb_contract::{Project, Result, TaskContext};
use serde::Deserialize;
use ts_rs::TS;

pub use apply::{apply, delete, Applied, AppliedAction};
pub use fields::{FieldChoice, FieldKind, FormField, Operator};
pub use filter::{Condition, MassEditFilter, MassEditTarget};
pub use plan::{MassEditPlan, Placement, PlanRow, Skip};
pub use steps::Step;

use super::finds::{self, FindScope, Finder, Order, TimeActFinds};
use super::query::Reader;
use crate::tae_data::{TimeActAssets, TimeActDef};
use fields::Purpose;
use plan::Planner;

/// What to do with the matches.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum MassEdit {
    /// Goes through the steps in order. Each event or animation takes all of them or none.
    Edit { steps: Vec<Step> },
    /// Adds events.
    Create(CreateEvents),
    /// Copies the animations, with their events.
    Copy {
        /// The ID of a copy is that of its animation plus this whole number.
        offset: String,
        /// When an ID is taken, the copy gets the next free one. Without this it isn't made.
        take_next_free: bool,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct CreateEvents {
    pub event_type: i32,
    pub placement: Placement,
    /// The times, or how far they are from those of the event that was found. Empty is 0.
    pub start: String,
    pub end: String,
    pub in_frames: bool,
    /// Leaves out the animations that have an event of the type, or one at the same times.
    pub skip_existing: bool,
    /// Change the parameters of the new events from their defaults.
    pub steps: Vec<Step>,
}

/// Looks for what a mass edit changes. All matches are kept.
pub fn find(cx: &TaskContext, view: u32, scope: FindScope, filter: &MassEditFilter) -> Result<()> {
    let scope = match (scope, filter.target) {
        // Animations can't be picked by their selected events
        (FindScope::SelectedEvents, MassEditTarget::Animations) => FindScope::CurrentAnimation,
        _ => scope,
    };
    finds::find(cx, &Order { view, finder: Finder::MassEdit, scope, most: None }, &filter.question())
}

/// Works out what an edit does to the matches of the view. A plan that is asked for later takes the place of this one.
pub fn plan(cx: &TaskContext, view: u32, edit: &MassEdit) -> Result<()> {
    let (planner, number) = cx.edit(|project| {
        let number = project.new_id();
        let find = TimeActFinds::get(project, view, Finder::MassEdit).ok_or_else(|| finds::stale(project))?;
        let planner = match find.is_running || find.applied.is_some() {
            true => return Err(plan::not_ready(project)),
            false => Planner::new(project, view, find)?,
        };
        if let Some(find) = TimeActFinds::get_mut(project, view, Finder::MassEdit) {
            (find.plan, find.planning) = (None, number);
        }
        Ok((planner, number))
    })?;
    let check = || cx.check();
    let plan = match edit {
        MassEdit::Edit { steps } => planner.edit(steps, &check),
        MassEdit::Create(new) => planner.create(new, &check),
        MassEdit::Copy { offset, take_next_free } => planner.copies(offset, *take_next_free, &check),
    }?;
    cx.edit(|project| {
        let rows = project.ids(plan.rows.len() as u32).start;
        let find = TimeActFinds::get_mut(project, view, Finder::MassEdit);
        if let Some(find) = find.filter(|find| find.planning == number && find.applied.is_none()) {
            (find.plan, find.plan_rows) = (Some(Arc::new(plan)), rows);
        }
        Ok(())
    })
}

/// The fields that steps can change: those of the matches, with how many have each. The parameters are in the order of the
/// event types, and one that several types have is there once.
pub fn step_fields(project: &Project, view: u32) -> Result<Vec<FormField>> {
    let Some(find) = TimeActFinds::get(project, view, Finder::MassEdit) else { return Ok(Vec::new()) };
    let reader = Reader::new(project)?;
    let text = &reader.text;
    if !find.is_about_events {
        let fields = fields::ANIMATION_FIELDS.map(|field| {
            let has_field = |found: &&Arc<_>| {
                let found: &finds::FoundMatch = found;
                field.is_stored(found.time_act.format) && field.get(&found.animation.data).is_some()
            };
            let count = find.matches.iter().filter(has_field).count();
            let plain = FormField::plain(field.name(), text(field.label_key(), &[]), fields::animation_kind(field));
            // They have no default
            let operators = plain.operators.iter().copied().filter(|operator| *operator != Operator::ResetToDefault);
            FormField { count, operators: operators.collect(), ..plain }
        });
        return Ok(fields.into_iter().filter(|field| field.count > 0).collect());
    }

    let mut fields = vec![FormField::plain(fields::TIMES, text("TAE_MassEditTool_Field_Times", &[]), FieldKind::Times)];
    fields.extend(FormField::times(text, FieldKind::Time));
    fields.iter_mut().for_each(|field| field.count = find.matches.len());
    // Sources can have layouts of their own
    let assets = project.parts.get::<TimeActAssets>()?;
    let mut types: BTreeMap<i32, Vec<(&Arc<TimeActDef>, usize)>> = BTreeMap::new();
    for found in &find.matches {
        let event = found.event.and_then(|at| found.animation.events.get(at));
        let Some((event, def)) = event.zip(assets.def(&found.time_act.source_name)) else { continue };
        let defs = types.entry(event.data.event_type).or_default();
        match defs.iter_mut().find(|(other, _)| Arc::ptr_eq(other, def)) {
            Some((_, count)) => *count += 1,
            None => defs.push((def, 1)),
        }
    }
    for (event_type, defs) in types {
        for (def, count) in defs {
            let Some(layout) = def.event(event_type) else { continue };
            for field in FormField::parameters(&reader, def, layout, Purpose::Step) {
                match fields.iter_mut().find(|other| other.name == field.name) {
                    Some(other) => other.count += count,
                    None => fields.push(FormField { count, ..field }),
                }
            }
        }
    }
    Ok(fields)
}

/// The fields of a new event that steps can change.
pub fn new_event_fields(project: &Project, view: u32, event_type: i32) -> Result<Vec<FormField>> {
    let reader = Reader::new(project)?;
    let def = plan::picker_def(project, view)?;
    let layout = def.and_then(|def| Some((def, def.event(event_type)?)));
    let fields = layout.map(|(def, layout)| FormField::parameters(&reader, def, layout, Purpose::Step).collect());
    Ok(fields.unwrap_or_default())
}

/// The fields to choose from for a condition.
pub fn condition_fields(
    project: &Project,
    view: u32,
    target: MassEditTarget,
    event_type: Option<i32>,
) -> Result<Vec<FormField>> {
    let def = plan::picker_def(project, view)?;
    Ok(filter::condition_fields(&Reader::new(project)?, def.map(|def| &**def), target, event_type))
}

/// The event types to choose from, in the order of their numbers: `(1, "[1] ChrActionFlag")`.
pub fn event_types(project: &Project, view: u32) -> Result<Vec<(i32, String)>> {
    let template = plan::picker_def(project, view)?.and_then(|def| def.template());
    let mut types: Vec<_> = template.iter().flat_map(|template| template.events.values()).collect();
    types.sort_by_key(|layout| layout.id);
    Ok(types.into_iter().map(|layout| (layout.id, format!("[{}] {}", layout.id, layout.name))).collect())
}
