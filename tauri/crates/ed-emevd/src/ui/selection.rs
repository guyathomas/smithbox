//! Edits of the lines that a view has selected (`EmevdStructureEditor.cs`). A selected block takes what is in it along.

use sb_contract::event::ViewChange;
use sb_contract::{Changes, Project, Registry, Result};
use serde::Deserialize;
use ts_rs::TS;

use super::views::EmevdViews;
use super::{words, OfView};
use crate::emevd_core::edits::{self, LinePlace};
use crate::emevd_core::{decompile, run, unit_leads, unit_of, ClipLine, EditEvents, EmevdData};

pub(super) fn register(r: &mut Registry) {
    r.query("emevd/selection/can-wrap", |project, args: OfView| can_wrap(project, args.view));
    r.edit("emevd/selection/copy", |project, args: OfView| copy(project, args.view));
    r.edit("emevd/selection/cut", |project, args: OfView| {
        copy(project, args.view)?;
        edit(project, args.view, edits::delete_lines)
    });
    r.edit("emevd/selection/paste", |project, args: OfView| paste(project, args.view));
    r.edit("emevd/selection/insert", |project, args: InstructionInView| insert(project, args));
    r.edit("emevd/selection/delete", |project, args: OfView| edit(project, args.view, edits::delete_lines));
    r.edit("emevd/selection/duplicate", |project, args: OfView| edit(project, args.view, edits::duplicate_lines));
    r.edit("emevd/selection/step", |project, args: StepSelection| {
        edit(project, args.view, |project, lines| edits::step_lines(project, lines, args.down))
    });
    r.edit("emevd/selection/wrap", |project, args: InstructionInView| {
        edit(project, args.view, |project, lines| edits::wrap_lines(project, lines, args.bank, args.id))
    });
}

/// An instruction to put after the selected lines, or around them.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "EmevdInstructionInView")]
pub struct InstructionInView {
    pub view: u32,
    pub bank: i32,
    pub id: i32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "StepEmevdSelection")]
pub struct StepSelection {
    pub view: u32,
    pub down: bool,
}

/// The event that the view shows, and the selected lines in its order.
fn selected(project: &Project, view: u32) -> Result<Option<(u32, Vec<u32>)>> {
    let view = EmevdViews::of(project, view)?;
    Ok(view.event(project)?.map(|at| {
        let lines = view.selected(at.event).into_iter().map(|line| at.event.lines()[line]).collect();
        (at.event.uid, lines)
    }))
}

fn edit(
    project: &mut Project,
    view: u32,
    edit: impl FnOnce(&Project, &[u32]) -> Result<Option<EditEvents>>,
) -> Result<Option<Changes>> {
    run(project, view, |project| {
        let lines = selected(project, view)?.map(|(_, lines)| lines).unwrap_or_default();
        if lines.is_empty() {
            return Ok(None);
        }
        edit(project, &lines)
    })
}

/// How many lines were copied. Without a selection what was copied before stays.
fn copy(project: &mut Project, view: u32) -> Result<usize> {
    let lines = selected(project, view)?.map(|(_, lines)| lines).unwrap_or_default();
    if lines.is_empty() {
        return Ok(0);
    }
    let copied = edits::copy_lines(project, &lines)?;
    let count = copied.len();
    project.parts.get_mut::<EmevdViews>()?.copied = copied;
    tracing::info!("{}", words(project).format("EMEVD_Edit_Copied", &[&count]));
    // Every view can paste them
    let views: Vec<_> = project.parts.get::<EmevdViews>()?.open_views().map(|(view, _)| view).collect();
    for view in views {
        EmevdViews::change(project, view, ViewChange::Selection, |_| ())?;
    }
    Ok(count)
}

/// Puts lines after the last selected one, or at the top of the event.
pub(crate) fn add_lines(
    project: &mut Project,
    view: u32,
    lines: impl FnOnce(&Project, u32) -> Result<(Vec<ClipLine>, String)>,
) -> Result<Option<Changes>> {
    run(project, view, |project| {
        let Some((event, selected)) = selected(project, view)? else { return Ok(None) };
        let place = selected.last().map_or(LinePlace::Top, |line| LinePlace::After(*line));
        let (lines, name) = lines(project, event)?;
        edits::insert_lines(project, event, place, lines, name)
    })
}

fn paste(project: &mut Project, view: u32) -> Result<Option<Changes>> {
    add_lines(project, view, |project, _| {
        Ok((project.parts.get::<EmevdViews>()?.copied.clone(), edits::paste_name(project)))
    })
}

fn insert(project: &mut Project, args: InstructionInView) -> Result<Option<Changes>> {
    add_lines(project, args.view, |project, event| {
        let data = EmevdData::of(project)?;
        let def = edits::find_def(data, args.bank, args.id)?;
        let layouts = data.layouts(data.find_event(event)?.content);
        Ok((vec![ClipLine::new(layouts, def)], edits::insert_name(project, def)))
    })
}

/// Whether the selected lines are next to each other in one block.
fn can_wrap(project: &Project, view: u32) -> Result<bool> {
    let view = EmevdViews::of(project, view)?;
    let Some(at) = view.event(project)? else { return Ok(false) };
    let script = EmevdData::of(project)?.script(at.content, at.event.event());
    let tree = decompile(&script);
    let leads = unit_leads(&script, &tree, &view.selected(at.event));
    let Some(mut units) = leads.iter().map(|line| unit_of(&script, &tree, *line)).collect::<Option<Vec<_>>>() else {
        return Ok(false);
    };
    units.sort_by_key(|unit| unit.index);
    let is_next = |pair: &[_]| {
        let [first, second]: &[crate::emevd_core::Unit; 2] = pair.try_into().expect("windows of 2");
        first.list == second.list && first.index + first.count == second.index
    };
    Ok(!units.is_empty() && units.windows(2).all(is_next))
}
