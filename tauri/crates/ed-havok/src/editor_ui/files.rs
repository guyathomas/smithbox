//! `havok/files`: the files of the chosen binder (`HavokFileView.cs`).

use std::sync::Arc;

use sb_contract::event::ViewChange;
use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{HistoryId, ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_core::filter::Candidate;
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::ProjectFiles;
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::Value as Json;

use super::names::{bare_name, file_alias, is_havok_file};
use super::show::{ask, HavokLinkTo, ShowHavok};
use super::views::{emit, without_statuses, HavokEditorId, HavokViews, OfHavokView};
use super::{args, flag, Search};
use crate::bank::{refresh_statuses, BinderEntry, Category, HavokBank, HavokBinder, HAVOK};

pub(super) fn register(r: &mut Registry) {
    r.list("havok/files", Arc::new(Files));
    r.task("havok/files/compare", |cx, args: OfHavokView| compare(&cx, args.history()));
}

/// `{ view, text, exact }`, for a view of the Havok Editor. The rows are the ids of the files. Cells: the name or the path, the
/// alias if the settings show it, whether the file isn't saved, the path, and the name without folder and extension.
struct Files;

#[derive(Deserialize)]
struct Args {
    view: u32,
    #[serde(flatten)]
    search: Search,
}

fn listed(project: &Project, view: u32) -> Result<Option<(Category, &HavokBinder)>> {
    let state = project.parts.get::<HavokViews>()?.get(HistoryId { editor: HAVOK, view })?;
    let bank = project.parts.get::<HavokBank>()?;
    let binder = state.binder.as_ref().and_then(|binder| bank.binder(binder));
    Ok(state.category.zip(binder))
}

/// What a file is called in the list, and its alias.
struct Called<'a> {
    name: &'a str,
    alias: &'a str,
}

fn called<'a>(project: &'a Project, category: Category, binder: &str, file: &'a BinderEntry) -> Result<Called<'a>> {
    let settings = &project.shared.get::<Settings>().havok_editor;
    let aliases = &project.parts.get::<ProjectModel>()?.aliases;
    let is_path = settings.HavokEditor_FileList_Display_Full_Path;
    let has_alias = settings.HavokEditor_FileList_Display_Aliases;
    Ok(Called {
        name: if is_path { &file.name } else { bare_name(&file.name) },
        alias: if has_alias { file_alias(aliases, category, binder, &file.name) } else { "" },
    })
}

impl ListSource for Files {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let Args { view, search } = args(of)?;
        let Some((category, binder)) = listed(project, view)? else { return Ok(ListContent::default()) };
        let (bank, files) = (project.parts.get::<HavokBank>()?, project.parts.get::<ProjectFiles>()?);
        let filter = search.filter();
        let mut rows = Vec::new();
        for file in binder.files(category).filter(|file| is_havok_file(&file.name)) {
            let Called { name, alias } = called(project, category, &binder.name, file)?;
            let status = || bank.status_of(files, file.uid);
            if filter.matches(&Candidate::new(name).alias(alias).status(&status)) {
                rows.push(file.uid);
            }
        }
        Ok(ListContent { rows, docs: vec![binder.id] })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let view = args::<Args>(of)?.view;
        let state = project.parts.get::<HavokViews>()?.get(HistoryId { editor: HAVOK, view })?;
        let (bank, files) = (project.parts.get::<HavokBank>()?, project.parts.get::<ProjectFiles>()?);
        let listed = listed(project, view)?;
        let row = |row: &u32| {
            let found = listed.and_then(|(category, binder)| Some((category, binder, binder.file(*row)?)));
            let Some((category, binder, file)) = found else { return Ok(ListRow::gone(*row)) };
            let Called { name, alias } = called(project, category, &binder.name, file)?;
            let cells = vec![
                name.to_owned(),
                alias.to_owned(),
                flag(binder.doc(*row).is_some_and(|doc| project.documents().is_unsaved(doc))),
                file.name.to_string(),
                bare_name(&file.name).to_owned(),
            ];
            Ok(ListRow {
                vanilla: bank.status_of(files, *row),
                selected: state.picked.contains(row),
                active: state.file == Some(*row),
                ..ListRow::new(*row, cells)
            })
        };
        rows.iter().map(row).collect()
    }

    /// The page starts `havok/view/show` for one that is clicked. Those that are added to it aren't read.
    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let view = args::<Args>(of)?.view;
        let Some((category, binder)) = listed(project, view)? else { return Ok(()) };
        let binder = binder.path.to_string();
        let ids: Vec<u32> = selection.ids.iter().copied().filter(|id| listed_file(project, *id)).collect();
        let clicked = selection.active.filter(|id| ids.contains(id)).or(ids.last().copied());
        let show = |file| ShowHavok {
            editor: HavokEditorId::Havok,
            view,
            category,
            binder,
            file: Some(HavokLinkTo::File { file }),
        };
        pick(project, HistoryId { editor: HAVOK, view }, ids, clicked, selection.mode, show)
    }
}

fn listed_file(project: &Project, file: u32) -> bool {
    project.parts.get::<HavokBank>().is_ok_and(|bank| bank.file(file).is_ok())
}

/// Marks files for the commands of a list, and shows the clicked one if it replaces the others.
pub(super) fn pick(
    project: &mut Project,
    view: HistoryId,
    files: Vec<u32>,
    clicked: Option<u32>,
    mode: SelectMode,
    show: impl FnOnce(u32) -> ShowHavok,
) -> Result<()> {
    let state = project.parts.get_mut::<HavokViews>()?.get_mut(view)?;
    let is_shown = state.file.is_some();
    match mode {
        SelectMode::Toggle if is_shown => {
            for file in files {
                match state.picked.iter().position(|other| *other == file) {
                    Some(index) => _ = state.picked.remove(index),
                    None => state.picked.push(file),
                }
            }
        }
        SelectMode::Add if is_shown => {
            let new: Vec<_> = files.into_iter().filter(|file| !state.picked.contains(file)).collect();
            state.picked.extend(new);
        }
        _ => {
            let Some(clicked) = clicked else { return Ok(()) };
            // The one that is shown isn't read again, unless that failed
            let is_same = state.file == Some(clicked) && state.error.is_none();
            if !is_same {
                ask(project, view, show(clicked))?;
            }
            let state = project.parts.get_mut::<HavokViews>()?.get_mut(view)?;
            state.picked = files;
        }
    }
    emit(project, view, ViewChange::Selection);
    Ok(())
}

/// Compares the files of the binders that a view lists with the game's, for their colours.
fn compare(cx: &TaskContext, view: HistoryId) -> Result<()> {
    let binders = cx.read(|project| without_statuses(project, view))?;
    for (done, binder) in binders.iter().enumerate() {
        cx.progress(done, binders.len())?;
        refresh_statuses(cx, binder)?;
    }
    cx.edit(|project| {
        HavokViews::announce(project, view.editor);
        Ok(())
    })
}
