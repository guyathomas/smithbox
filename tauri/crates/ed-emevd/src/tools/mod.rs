//! The tools of the EMEVD Editor: search, who starts an event, mass edit and problems. Package `script-emevd-code-tools`
//! (tauri/docs/packages/script-emevd-code-tools.md).
//!
//! What a view found last stays in the project, by the number of the view.

mod callers;
pub mod code;
mod mass_edit;
mod problems;
mod search;
pub mod templates;
pub use problems::file_problems;

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::list::{ListSelection, SelectMode};
use sb_contract::{AppError, DocId, ListRow, Part, Project, Registry, Result, TaskContext};
use sb_settings::Localization;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

pub use callers::*;
pub use mass_edit::*;
pub use problems::*;
pub use search::*;

use crate::emevd_core::{read_file, At, EmevdData};
use crate::ui::EmevdViews;

pub fn register(r: &mut Registry) {
    search::register(r);
    callers::register(r);
    mass_edit::register(r);
    problems::register(r);
    templates::register(r);
    code::register(r);
}

/// Where to look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "EmevdScope")]
pub enum Scope {
    /// The event that the view shows.
    Event,
    File,
    AllFiles,
}

/// What the tools have for each view.
#[derive(Default)]
struct Tools {
    views: HashMap<u32, OfTools>,
    problems: problems::Checked,
    templates: templates::Loaded,
    names: code::Names,
    /// What a link asks the page to search for, until the page does.
    asked: Option<String>,
}

#[derive(Default)]
struct OfTools {
    search: Option<search::Last>,
    callers: Option<callers::Last>,
    mass_edit: Option<mass_edit::Last>,
    code: code::LastApplied,
}

impl Part for Tools {}

/// For a view that is closed: the next one can get its number.
pub(crate) fn forget(project: &mut Project, view: u32) {
    project.parts.get_or_default::<Tools>().views.remove(&view);
}

/// For an editor that is loaded.
pub(crate) fn prepare(project: &mut Project) {
    project.parts.insert(Tools::default());
}

/// For an editor that is closed or loaded again.
pub(crate) fn forget_all(project: &mut Project) {
    project.parts.remove::<Tools>();
}

/// Follows `search/<value>`: the page searches all files for it. Only the page can, as it takes a task.
pub(crate) fn ask(project: &mut Project, value: &str) -> Result<()> {
    let words = words(project);
    if value.parse::<i64>().is_err() {
        return Err(AppError::invalid(words.format("EMEVD_SearchTool_Value_Invalid", &[&value])));
    }
    project.parts.get_or_default::<Tools>().asked = Some(value.to_owned());
    Ok(())
}

fn of_view(project: &Project, view: u32) -> Option<&OfTools> {
    project.parts.get::<Tools>().ok()?.views.get(&view)
}

/// `NotFound` when the view was closed meanwhile.
fn of_view_mut(project: &mut Project, view: u32) -> Result<&mut OfTools> {
    EmevdViews::of(project, view)?;
    Ok(project.parts.get_or_default::<Tools>().views.entry(view).or_default())
}

fn words(project: &Project) -> Arc<Localization> {
    project.shared.get::<Localization>()
}

fn parsed<T: DeserializeOwned>(args: &Json) -> Result<T> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

/// Goes through the events of a scope and collects what `work` finds in each. Files that aren't read yet are read. One that can't
/// be is left out: the list of files says why.
fn scan<T>(
    cx: &TaskContext,
    view: u32,
    scope: Scope,
    work: impl Fn(&EmevdData, &At) -> Result<Vec<T>>,
) -> Result<Vec<T>> {
    let (files, event) = cx.read(|project| {
        let (data, view) = (EmevdData::of(project)?, EmevdViews::of(project, view)?);
        let shown = view.file(project)?.map(|file| file.id);
        let event = view.event(project)?.map(|at| at.event.uid);
        let nothing = || AppError::invalid(words(project).get("EMEVD_SearchTool_No_Scope"));
        match scope {
            Scope::Event => Ok((vec![shown.ok_or_else(nothing)?], Some(event.ok_or_else(nothing)?))),
            Scope::File => Ok((vec![shown.ok_or_else(nothing)?], None)),
            Scope::AllFiles => Ok((data.files().iter().map(|file| file.id).collect(), None)),
        }
    })?;
    scan_files(cx, &files, |data, at| match event.is_none_or(|event| event == at.event.uid) {
        true => work(data, at),
        false => Ok(Vec::new()),
    })
}

fn scan_files<T>(cx: &TaskContext, files: &[u32], work: impl Fn(&EmevdData, &At) -> Result<Vec<T>>) -> Result<Vec<T>> {
    let mut found = Vec::new();
    for (done, file) in files.iter().enumerate() {
        cx.progress(done, files.len())?;
        read_file(cx, *file)?;
        cx.read(|project| {
            let data = EmevdData::of(project)?;
            let Ok(file) = data.file(*file) else { return Ok(()) };
            let Some(content) = file.content() else { return Ok(()) };
            for event in content.events() {
                found.extend(work(data, &At { file, content, event, line: None })?);
            }
            Ok(())
        })?;
    }
    Ok(found)
}

/// A line that was found, and what there: `Set Event Flag: Event Flag ID`.
#[derive(Debug, Clone)]
struct Found {
    line: u32,
    what: String,
}

/// The arguments of the lists with what a view found.
#[derive(Debug, Clone, Copy, Deserialize)]
struct ListArgs {
    view: u32,
    /// Null for what is found without a search.
    run: Option<u32>,
}

/// `m10_00_00_00: event 10002000, line 3`, as it is now.
fn place(words: &Localization, at: &At) -> String {
    let (file, event) = (&at.file.name, at.event.event().id);
    match at.line {
        Some(line) => words.format("EMEVD_Scan_Hit_Line", &[file, &event, &line]),
        None => words.format("EMEVD_Scan_Hit_Event", &[file, &event]),
    }
}

/// The documents of the files that some lines are in: their changes move the lines.
fn docs_of(data: &EmevdData, lines: impl Iterator<Item = u32>) -> Vec<DocId> {
    let mut docs: Vec<_> = lines.filter_map(|line| Some(data.find(line).ok()?.content.doc)).collect();
    docs.sort_unstable_by_key(|doc| doc.0);
    docs.dedup();
    docs
}

/// Cells: where it is, and what was found.
fn found_rows(project: &Project, view: u32, found: &[Found], ids: &[u32]) -> Result<Vec<ListRow>> {
    let (data, words) = (EmevdData::of(project)?, words(project));
    let what: HashMap<_, _> = found.iter().map(|found| (found.line, &found.what)).collect();
    let active = active_line(project, view);
    let row = |id: &u32| {
        let (Ok(at), Some(what)) = (data.find(*id), what.get(id)) else { return ListRow::gone(*id) };
        let is_active = active == Some(*id);
        ListRow {
            selected: is_active,
            active: is_active,
            ..ListRow::new(*id, vec![place(&words, &at), (*what).clone()])
        }
    };
    Ok(ids.iter().map(row).collect())
}

/// The line that the properties are of.
fn active_line(project: &Project, view: u32) -> Option<u32> {
    let view = EmevdViews::of(project, view).ok()?;
    let event = view.event(project).ok()??.event;
    Some(event.lines()[view.active(event)?])
}

/// The row that was clicked.
fn clicked(selection: &ListSelection) -> Option<u32> {
    match selection.mode {
        SelectMode::Replace => selection.active.or(selection.ids.first().copied()),
        SelectMode::Add | SelectMode::Toggle => None,
    }
}

/// Shows the line that was clicked, so that the way back leads here.
fn show_clicked(project: &mut Project, view: u32, selection: &ListSelection) -> Result<()> {
    clicked(selection).map_or(Ok(()), |line| EmevdViews::jump_to(project, view, line))
}
