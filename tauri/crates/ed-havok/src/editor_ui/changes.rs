//! What is done with the files of a binder: `havok/files/copy`, `change` and `export` (`HavokFileView.cs`).

use std::path::Path;

use sb_containers::DcxType;
use sb_contract::event::ViewChange;
use sb_contract::{AppError, HistoryId, InFile, Project, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use serde::Deserialize;
use ts_rs::TS;

use super::views::{compressions, emit, HavokEditorId, HavokViews, OfHavokView};
use crate::bank::{export, Clipboard, FileChange, HavokBank};

pub(super) fn register(r: &mut Registry) {
    r.edit("havok/files/copy", |project, args: OfHavokView| copy(project, args.history()));
    r.task("havok/files/change", |cx, args: ChangeHavokFiles| change(&cx, args));
    r.task("havok/files/export", |cx, args: ExportHavokFiles| {
        let view = HistoryId { editor: args.editor.id(), view: args.view };
        let files = cx.read(|project| HavokViews::picked(project, view))?;
        Ok(export(&cx, &files, Path::new(&args.folder))?.len())
    });
}

/// Writes the selected files as they are now into a folder. The answer is their number.
#[derive(Debug, Clone, Deserialize, TS)]
struct ExportHavokFiles {
    editor: HavokEditorId,
    view: u32,
    folder: String,
}

/// Changes the list of the binder that a view shows. The answer is how many files were changed or added.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct ChangeHavokFiles {
    pub editor: HavokEditorId,
    pub view: u32,
    pub edit: HavokFileEdit,
}

/// Without a file it is for all that are selected.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HavokFileEdit {
    Paste,
    Delete,
    /// By its path in the binder.
    Rename {
        path: String,
        name: String,
    },
    /// Files of the computer.
    Insert {
        paths: Vec<String>,
    },
    Compress,
    Recompress {
        compression: String,
    },
}

fn copy(project: &mut Project, view: HistoryId) -> Result<()> {
    let picked = HavokViews::picked(project, view)?;
    let clipboard = Clipboard::copy(project.parts.get::<HavokBank>()?, &picked)?;
    let views = project.parts.get_mut::<HavokViews>()?;
    views.clipboard = Some(clipboard);
    for editor in [HavokEditorId::Havok, HavokEditorId::Behavior] {
        HavokViews::announce(project, editor.id());
    }
    Ok(())
}

fn change(cx: &TaskContext, args: ChangeHavokFiles) -> Result<usize> {
    let view = HistoryId { editor: args.editor.id(), view: args.view };
    let (binder, picked) = cx.read(|project| Ok((binder_of(project, view)?, HavokViews::picked(project, view)?)))?;
    let change = match args.edit {
        HavokFileEdit::Paste => FileChange::Paste(cx.read(|project| {
            let clipboard = project.parts.get::<HavokViews>()?.clipboard.clone();
            clipboard.ok_or_else(|| AppError::refused("No files were copied"))
        })?),
        HavokFileEdit::Delete => FileChange::Delete(picked),
        HavokFileEdit::Rename { path, name } => {
            let gone = || AppError::not_found(format!("{path} isn't in the binder any more"));
            let find = |project: &Project| {
                let file = project.parts.get::<HavokBank>()?.binder(&binder).and_then(|binder| binder.find(&path));
                Ok(file.ok_or_else(gone)?.uid)
            };
            FileChange::Rename { file: cx.read(find)?, name }
        }
        HavokFileEdit::Insert { paths } => {
            let read = |path: String| std::fs::read(&path).in_file(&path).map(|data| (path, data));
            FileChange::Insert(paths.into_iter().map(read).collect::<Result<_>>()?)
        }
        HavokFileEdit::Compress => FileChange::Compress(picked),
        HavokFileEdit::Recompress { compression } => {
            let game = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type))?;
            let wanted = serde_json::from_value::<DcxType>(compression.clone().into()).ok();
            let wanted = wanted.filter(|wanted| compressions(game).contains(wanted));
            let unknown = || AppError::invalid(format!("The game can't read {compression}"));
            FileChange::Recompress(picked, wanted.ok_or_else(unknown)?)
        }
    };
    let changed = change.execute(cx, view, &binder)?.len();
    cx.edit(|project| {
        for editor in [HavokEditorId::Havok, HavokEditorId::Behavior] {
            drop_deleted(project, editor.id())?;
        }
        Ok(changed)
    })
}

fn binder_of(project: &Project, view: HistoryId) -> Result<VfsPath> {
    let bank = project.parts.get::<HavokBank>()?;
    let binder = project.parts.get::<HavokViews>()?.get(view)?.binder.clone();
    let binder = binder.filter(|binder| bank.binder(binder).is_some());
    binder.ok_or_else(|| AppError::refused(super::text(project, "HAVOK_BinderView_No_Source_File_Selected", &[])))
}

/// The views show nothing of a file that was deleted, also when an undo brings it back.
fn drop_deleted(project: &mut Project, editor: &'static str) -> Result<()> {
    let is_gone = |bank: &HavokBank, file: u32| bank.file(file).is_err();
    let bank = project.parts.get::<HavokBank>()?;
    let views = project.parts.get::<HavokViews>()?;
    let changed: Vec<_> = views
        .open_views(editor)
        .filter(|(_, state)| state.file.iter().chain(&state.picked).any(|file| is_gone(bank, *file)))
        .map(|(view, state)| {
            let picked: Vec<_> = state.picked.iter().copied().filter(|file| !is_gone(bank, *file)).collect();
            (HistoryId { editor, view }, state.file.filter(|file| !is_gone(bank, *file)), picked)
        })
        .collect();
    for (view, file, picked) in changed {
        let state = project.parts.get_mut::<HavokViews>()?.get_mut(view)?;
        if state.file != file {
            state.outline = Default::default();
        }
        state.file = file;
        state.picked = picked;
        emit(project, view, ViewChange::Active);
    }
    Ok(())
}
