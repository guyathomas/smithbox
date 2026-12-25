//! "Register in Behavior" (`HavokBehaviorActionsView_Register.cs`): adds the clips that animations of a time act need. The Time Act
//! Editor asks for it by a link with the character and the numbers of the animations. The dialog lists what would be added, for one
//! behavior file of the character at a time.

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::event::ViewChange;
use sb_contract::list::{ListContent, ListRow, ListSelection, ListSource};
use sb_contract::props::Choice;
use sb_contract::{AppError, HistoryId, Project, Registry, Result};
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::super::objects::animations;
use super::super::{text, OfBehaviorView, Shown};
use super::{act, Made};
use crate::bank::{file_name, is_behavior_graph, HavokBank, BEHAVIOR};
use crate::behavior_ops::{RegisterRow, RegisterStatus};
use crate::doc_model::gone;
use crate::editor_ui::{args, emit, flag, show_file, HavokViews};

pub(super) fn register(r: &mut Registry) {
    r.list("behavior/registration", Arc::new(Rows));
    r.query("behavior/registration/info", |project, args: OfRegistration| {
        let Some((shown, registration)) = find(project, args.view)? else { return Ok(None) };
        info(&shown, registration, args.all).map(Some)
    });
    r.edit("behavior/registration/include", |project, args: IncludeRegistration| {
        let Some((_, registration)) = find(project, args.view)? else { return Ok(()) };
        let animation = *registration.animations.get(place_of(args.row)?).ok_or_else(gone)?;
        change(project, args.view, |registration| {
            if let Some(registration) = registration {
                registration.included.insert(animation, args.included);
            }
        })
    });
    r.edit("behavior/registration/file", |project, args: FileOfRegistration| {
        show_file(project, HistoryId { editor: BEHAVIOR, view: args.view }, args.file)
    });
    r.edit("behavior/registration/close", |project, args: OfBehaviorView| {
        change(project, args.view, |registration| *registration = None)
    });
    r.task("behavior/registration/apply", |cx, args: OfRegistration| {
        act(&cx, args.view, "HAVOK_Register_Title", |shown, edit| {
            let registration = registration(shown.project, args.view)?.ok_or_else(gone)?;
            let rows = registration.plan(shown)?;
            let added = edit.register(&rows, args.all);
            let mut reasons: Vec<_> = added.errors.iter().map(|error| error.message.clone()).collect();
            reasons.dedup();
            if added.count == 0 {
                let nothing = || text(shown.project, "HAVOK_Register_Nothing", &[]);
                return Err(AppError::refused(reasons.into_iter().next().unwrap_or_else(nothing)));
            }
            for reason in reasons.iter().take(10) {
                tracing::error!("{reason}");
            }
            let counts = [added.count, added.errors.len()].map(|count| count.to_string());
            let done = text(shown.project, "HAVOK_Register_Done", &[&counts[0], &registration.character, &counts[1]]);
            tracing::info!("{done}");
            Ok(Made::Nothing)
        })?;
        cx.edit(|project| change(project, args.view, |registration| *registration = None))
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct OfRegistration {
    view: u32,
    /// Also for the selectors whose offset type doesn't have the category.
    all: bool,
}

/// Whether the clips of an animation are added, by its row in `behavior/registration`.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct IncludeRegistration {
    view: u32,
    row: u32,
    included: bool,
}

/// Another behavior file of the character.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct FileOfRegistration {
    view: u32,
    file: u32,
}

/// What the Time Act Editor asked for. It is kept until the dialog is closed, or the view shows another binder.
#[derive(Debug, Clone)]
pub(crate) struct Registration {
    pub binder: VfsPath,
    character: String,
    /// The full ids of the animations, each once.
    animations: Vec<i64>,
    /// What the user chose for some of them.
    included: HashMap<i64, bool>,
}

impl Registration {
    /// `ids` has commas between. What isn't a number is left out, as in C#.
    fn new(binder: VfsPath, character: &str, ids: &str) -> Self {
        let mut seen = std::collections::HashSet::new();
        let ids = ids.split(',').filter_map(|id| id.trim().parse::<i64>().ok());
        let animations = ids.filter(|id| *id >= 0 && seen.insert(*id)).collect();
        Self { binder, character: character.to_owned(), animations, included: HashMap::new() }
    }

    /// One row for each animation.
    fn plan(&self, shown: &Shown) -> Result<Vec<RegisterRow>> {
        let mut rows = shown.behavior().plan_registration(shown.game()?, &self.animations);
        for row in &mut rows {
            // Nothing can be added for the others
            if matches!(row.status, RegisterStatus::Add | RegisterStatus::NotAdmitted) {
                row.include = self.included.get(&row.full_id).copied().unwrap_or(row.include);
            }
        }
        Ok(rows)
    }
}

/// The view has been told to show the file. The dialog opens once it does.
pub(crate) fn ask(project: &mut Project, view: HistoryId, binder: VfsPath, character: &str, ids: &str) -> Result<()> {
    let registration = Registration::new(binder, character, ids);
    change(project, view.view, |current| *current = Some(registration))
}

fn change(project: &mut Project, view: u32, change: impl FnOnce(&mut Option<Registration>)) -> Result<()> {
    let view = HistoryId { editor: BEHAVIOR, view };
    change(&mut project.parts.get_mut::<HavokViews>()?.get_mut(view)?.registration);
    emit(project, view, ViewChange::Active);
    Ok(())
}

pub(in super::super) fn registration(project: &Project, view: u32) -> Result<Option<&Registration>> {
    let view = HistoryId { editor: BEHAVIOR, view };
    Ok(project.parts.get::<HavokViews>()?.get(view)?.registration.as_ref())
}

fn find(project: &Project, view: u32) -> Result<Option<(Shown<'_>, &Registration)>> {
    Ok(Shown::of(project, view)?.zip(registration(project, view)?))
}

/// What the dialog says around its list.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorRegistration {
    pub character: String,
    /// The behavior files of the character, by their ids.
    pub files: Vec<Choice>,
    pub file: u32,
    pub animations: usize,
    pub to_add: usize,
    pub registered: usize,
    pub not_admitted: usize,
    pub no_selector: usize,
    /// How many clips would be added.
    pub clips: usize,
}

fn info(shown: &Shown, registration: &Registration, all: bool) -> Result<BehaviorRegistration> {
    let rows = registration.plan(shown)?;
    let count = |status| rows.iter().filter(|row| row.status == status).count();
    let (binder, _) = shown.project.parts.get::<HavokBank>()?.file(shown.file)?;
    let mut files: Vec<_> = binder.all_files().filter(|file| is_behavior_graph(&file.name)).collect();
    files.sort_by_cached_key(|file| file.name.to_uppercase());
    let choice = |(id, name): (u32, &str)| Choice { value: id.to_string(), label: file_name(name).to_owned() };
    Ok(BehaviorRegistration {
        character: registration.character.clone(),
        files: files.into_iter().map(|file| choice((file.uid, &file.name))).collect(),
        file: shown.file,
        animations: rows.len(),
        to_add: count(RegisterStatus::Add),
        registered: count(RegisterStatus::Registered),
        not_admitted: count(RegisterStatus::NotAdmitted),
        no_selector: count(RegisterStatus::NoSelector),
        clips: rows.iter().map(|row| row.adds(all).count()).sum(),
    })
}

/// `behavior/registration`: `{ view, all, registered, noSelector }`, the last two for rows that nothing is done for. The rows are
/// numbered from 1. Cells: the animation, `1` when the character has no file for it, the end of the key of the status, the
/// selectors with what is done for each, the same in words, and `1` or `0` for whether it is added, which is empty when it can't be.
struct Rows;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Args {
    view: u32,
    all: bool,
    registered: bool,
    no_selector: bool,
}

fn place_of(row: u32) -> Result<usize> {
    (row as usize).checked_sub(1).ok_or_else(gone)
}

fn key(status: RegisterStatus) -> &'static str {
    match status {
        RegisterStatus::Registered => "Registered",
        RegisterStatus::Add => "Add",
        RegisterStatus::NotAdmitted => "Not_Admitted",
        RegisterStatus::NoSelector => "No_Selector",
    }
}

impl ListSource for Rows {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let args: Args = args(of)?;
        let Some((shown, registration)) = find(project, args.view)? else { return Ok(ListContent::default()) };
        let is_shown = |row: &RegisterRow| match row.status {
            RegisterStatus::Registered => args.registered,
            RegisterStatus::NoSelector => args.no_selector,
            RegisterStatus::Add | RegisterStatus::NotAdmitted => true,
        };
        let rows = registration.plan(&shown)?;
        let rows = (1..).zip(&rows).filter(|(_, row)| is_shown(row)).map(|(number, _)| number).collect();
        Ok(ListContent { rows, docs: vec![shown.doc.id] })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let args: Args = args(of)?;
        let Some((shown, registration)) = find(project, args.view)? else {
            return Ok(rows.iter().copied().map(ListRow::gone).collect());
        };
        let (plan, known) = (registration.plan(&shown)?, animations(&shown));
        let cells = |row: &RegisterRow| {
            let is_forced = args.all || row.status == RegisterStatus::NotAdmitted;
            let (mut short, mut long) = (Vec::new(), Vec::new());
            for target in &row.targets {
                let name = shown.behavior().text(&target.selector, "name");
                let mark = match (target.has_clip, target.is_admitted || is_forced) {
                    (true, _) => "=",
                    (_, true) => "+",
                    _ => "-",
                };
                short.push(format!("{mark}{name}"));
                let what = match (target.has_clip, target.is_admitted) {
                    (true, _) => text(project, "HAVOK_Register_Target_Has", &[]),
                    (_, true) => text(project, "HAVOK_Register_Target_Add", &[]),
                    _ => {
                        let category = row.category.to_string();
                        text(project, "HAVOK_Register_Target_Not_Admitted", &[&target.offset_type, &category])
                    }
                };
                long.push(format!("{name} ({}): {what}", target.offset_type));
            }
            let can_be = matches!(row.status, RegisterStatus::Add | RegisterStatus::NotAdmitted);
            vec![
                row.name.clone(),
                flag(known.as_ref().is_some_and(|known| !known.has_file(&row.name))),
                key(row.status).to_owned(),
                short.join("  "),
                long.join("\n"),
                if can_be { i32::from(row.include).to_string() } else { String::new() },
            ]
        };
        let row = |id: &u32| {
            let found = place_of(*id).ok().and_then(|at| plan.get(at));
            found.map_or_else(|| ListRow::gone(*id), |row| ListRow::new(*id, cells(row)))
        };
        Ok(rows.iter().map(row).collect())
    }

    fn select(&self, _: &mut Project, _: &Json, _: ListSelection) -> Result<()> {
        Ok(())
    }
}
