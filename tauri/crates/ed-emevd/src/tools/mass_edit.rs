//! Mass Edit (`EmevdMassEditTool.cs`): what a change of many values would do, first as a list to choose from.

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_scripts::emevd::ArgRole;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{active_line, clicked, docs_of, of_view, of_view_mut, parsed, place, scan, words, ListArgs, Scope};
use crate::emevd_core::{plan, run as run_edit, EmevdData, EventEdit, MassChange, MassQuery, PlannedChange};
use crate::ui::{EmevdViews, OfView};

pub(super) fn register(r: &mut Registry) {
    r.task("emevd/mass-edit/preview", |cx, args: PreviewMassEdit| preview(&cx, args));
    r.query("emevd/mass-edit/state", |project, args: OfView| Ok(last(project, args.view).map(Last::state)));
    r.edit("emevd/mass-edit/include", include);
    r.edit("emevd/mass-edit/clear", |project, args: OfView| {
        of_view_mut(project, args.view)?.mass_edit = None;
        Ok(())
    });
    r.edit("emevd/mass-edit/apply", apply);
    r.list("emevd/mass-edit", Arc::new(Results));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdMassEdit")]
pub struct MassEdit {
    #[ts(type = "number")]
    pub from: i64,
    /// Null for one value.
    #[ts(type = "number | null")]
    pub to: Option<i64>,
    /// Null for any argument, `None` for those without a known role.
    #[ts(type = "\"None\" | \"Entity\" | \"EventFlag\" | \"Param\" | \"Text\" | \"MapId\" | \"MapPart\" | null")]
    pub role: Option<ArgRole>,
    /// Only rows of this param. Empty for any.
    pub param: String,
    /// The key of an instruction, or a part of its name. Empty for any.
    pub instruction: String,
    /// Also the events that an Initialize Event starts.
    pub call_targets: bool,
    /// Adds the number to each value, instead of putting it there.
    pub add: bool,
    #[ts(type = "number")]
    pub number: i64,
    pub scope: Scope,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "PreviewEmevdMassEdit")]
pub struct PreviewMassEdit {
    pub view: u32,
    pub edit: MassEdit,
}

/// The preview of a view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdMassEditState")]
pub struct MassEditState {
    /// For the list `emevd/mass-edit`. Each preview has another.
    pub run: u32,
    /// What it was made with, and what is applied.
    pub edit: MassEdit,
    /// `100-199 plus 1000`
    pub subject: String,
    pub found: usize,
    pub files: usize,
    /// Those whose argument can't hold the new value. They are never changed.
    pub misfits: usize,
    /// How many are going to be changed.
    pub included: usize,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "IncludeEmevdChanges")]
pub struct IncludeChanges {
    pub view: u32,
    pub run: u32,
    /// The ids of rows. Null for all.
    pub changes: Option<Vec<u32>>,
    pub included: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfEmevdMassEdit")]
pub struct OfMassEdit {
    pub view: u32,
    pub run: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdMassEdited")]
pub struct MassEdited {
    pub changed: usize,
    pub files: usize,
    /// Those that were edited since the preview, and left alone.
    pub stale: usize,
}

struct Change {
    file: u32,
    line: u32,
    planned: PlannedChange,
}

pub(super) struct Last {
    run: u32,
    edit: MassEdit,
    subject: String,
    /// A row of the list is the place here.
    changes: Vec<Change>,
    left_out: HashSet<u32>,
}

impl Last {
    fn state(&self) -> MassEditState {
        let misfits = self.changes.iter().filter(|change| change.planned.new_bytes.is_none()).count();
        MassEditState {
            run: self.run,
            edit: self.edit.clone(),
            subject: self.subject.clone(),
            found: self.changes.len(),
            files: count_files(self.changes.iter()),
            misfits,
            included: self.included().count(),
        }
    }

    fn included(&self) -> impl Iterator<Item = &Change> {
        let changes = (0..).zip(&self.changes);
        changes.filter(|(row, change)| self.is_included(*row, change)).map(|(_, change)| change)
    }

    fn is_included(&self, row: u32, change: &Change) -> bool {
        change.planned.new_bytes.is_some() && !self.left_out.contains(&row)
    }
}

fn count_files<'a>(changes: impl Iterator<Item = &'a Change>) -> usize {
    changes.map(|change| change.file).collect::<HashSet<_>>().len()
}

fn last(project: &Project, view: u32) -> Option<&Last> {
    of_view(project, view)?.mass_edit.as_ref()
}

fn known(project: &mut Project, view: u32, run: u32) -> Result<&mut Last> {
    let last = of_view_mut(project, view)?.mass_edit.as_mut().filter(|last| last.run == run);
    last.ok_or_else(|| AppError::not_found("There is a newer preview, or none"))
}

fn preview(cx: &TaskContext, args: PreviewMassEdit) -> Result<MassEditState> {
    let PreviewMassEdit { view, edit } = args;
    let words = cx.shared().get::<Localization>();
    let to = edit.to.unwrap_or(edit.from);
    if to < edit.from {
        return Err(AppError::invalid(words.get("EMEVD_MassEditTool_Bad_Range")));
    }
    cx.title(words.get("EMEVD_MassEditTool_Header"));
    let given = |text: &str| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
    let query = MassQuery {
        from: edit.from,
        to,
        role: edit.role,
        param: given(&edit.param),
        instruction: given(&edit.instruction),
        call_targets: edit.call_targets,
        change: if edit.add { MassChange::Add(edit.number) } else { MassChange::Set(edit.number) },
    };
    let range = if to == edit.from { to.to_string() } else { format!("{}\u{2013}{to}", edit.from) };
    let subject = if edit.add { "EMEVD_MassEditTool_Subject_Add" } else { "EMEVD_MassEditTool_Subject_Set" };
    let subject = words.format(subject, &[&range, &edit.number]);
    let changes = scan(cx, view, edit.scope, |data, at| {
        let planned = plan(data.layouts(at.content), at.event.event(), &query);
        let lines = at.event.lines();
        Ok(planned.into_iter().map(|planned| Change { file: at.file.id, line: lines[planned.line], planned }).collect())
    })?;
    cx.uncancellable().edit(|project| {
        let last = Last { run: project.new_id(), edit, subject, changes, left_out: HashSet::new() };
        let state = last.state();
        of_view_mut(project, view)?.mass_edit = Some(last);
        Ok(state)
    })
}

fn include(project: &mut Project, args: IncludeChanges) -> Result<MassEditState> {
    let last = known(project, args.view, args.run)?;
    let all = 0..last.changes.len() as u32;
    let changes = args.changes.unwrap_or_else(|| all.clone().collect());
    if args.included {
        let changes: HashSet<_> = changes.into_iter().collect();
        last.left_out.retain(|change| !changes.contains(change));
    } else {
        last.left_out.extend(changes.into_iter().filter(|change| all.contains(change)));
    }
    Ok(last.state())
}

/// Makes the changes as one step. The preview is gone then, as its old values don't count any more.
fn apply(project: &mut Project, args: OfMassEdit) -> Result<MassEdited> {
    known(project, args.view, args.run)?;
    let last = of_view_mut(project, args.view)?.mass_edit.take().expect("it was just found");
    let words = words(project);
    let mut done = MassEdited { changed: 0, files: 0, stale: 0 };
    let made = run_edit(project, args.view, |project| {
        let mut step = EventEdit::new(project)?;
        let mut files = HashSet::new();
        for Change { file, line, planned } in last.included() {
            let Some(bytes) = &planned.new_bytes else { continue };
            let at = step.data().find(*line).ok().and_then(|at| Some((at.event, at.line?)));
            let args = at.map(|(event, line)| &event.event().instructions[line].arg_data);
            if !args.is_some_and(|args| planned.is_current(args)) {
                done.stale += 1;
                continue;
            }
            if planned.new == planned.old {
                continue;
            }
            step.set_args(*line, planned.offset, bytes)?;
            files.insert(*file);
            done.changed += 1;
        }
        done.files = files.len();
        Ok(step.finish(words.get("EMEVD_MassEditTool_Header").to_owned()))
    });
    if let Err(error) = made {
        // Nothing was changed, so the preview still counts
        of_view_mut(project, args.view)?.mass_edit = Some(last);
        return Err(error);
    }
    tracing::info!("{}", words.format("EMEVD_MassEditTool_Applied", &[&done.changed, &done.files]));
    if done.stale > 0 {
        tracing::warn!("{}", words.format("EMEVD_MassEditTool_Stale", &[&done.stale]));
    }
    Ok(done)
}

/// `emevd/mass-edit` with `{ view, run }`. Cells: where, which argument, its old value, the new one, and `1` when it is going to be
/// changed, `x` when it can't. A click goes there.
struct Results;

fn shown(project: &Project, args: ListArgs) -> Option<&Last> {
    last(project, args.view).filter(|last| Some(last.run) == args.run)
}

impl ListSource for Results {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let Some(last) = shown(project, parsed(args)?) else { return Ok(ListContent::default()) };
        let lines = last.changes.iter().map(|change| change.line);
        Ok(ListContent {
            rows: (0..last.changes.len() as u32).collect(),
            docs: docs_of(EmevdData::of(project)?, lines),
        })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let (last, data, words) = (shown(project, args), EmevdData::of(project)?, words(project));
        let active = active_line(project, args.view);
        let row = |id: &u32| {
            let change = last.and_then(|last| Some((last, last.changes.get(*id as usize)?)));
            let Some((last, change)) = change else { return ListRow::gone(*id) };
            let Ok(at) = data.find(change.line) else { return ListRow::gone(*id) };
            let planned = &change.planned;
            let new = match planned.new_bytes {
                Some(_) => planned.new.to_string(),
                None => words.format("EMEVD_MassEditTool_Doesnt_Fit", &[&planned.new, &planned.arg_type.name()]),
            };
            let mark = match (&planned.new_bytes, last.is_included(*id, change)) {
                (None, _) => "x",
                (_, true) => "1",
                (_, false) => "",
            };
            let cells = vec![place(&words, &at), planned.what.clone(), planned.old.to_string(), new, mark.to_owned()];
            let is_active = active == Some(change.line);
            ListRow { selected: is_active, active: is_active, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let change = clicked(&selection).and_then(|row| shown(project, args)?.changes.get(row as usize));
        let line = change.map(|change| change.line);
        line.map_or(Ok(()), |line| EmevdViews::jump_to(project, args.view, line))
    }
}
