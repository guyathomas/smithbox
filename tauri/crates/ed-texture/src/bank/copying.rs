//! Copies of containers in the project: "Copy to Project" and "Copy As" (`TextureBank.CopyToProject`, `CopyAs`).

use sb_contract::{AppError, Project, Result, TaskContext};
use sb_edit::{save, Edit, PendingFile};
use sb_project::project_model::{FileData, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::Localization;

use super::reading::{data_path, Reader};
use super::saving::{build, written, NewName};
use super::{containers, open, pending_file, TextureBank};
use crate::edit::stem_problem;

/// Puts a container of the game into the project as it is, so that the game loads that one. One with unsaved edits is saved
/// instead.
pub fn copy_to_project(cx: &TaskContext, path: &VfsPath) -> Result<()> {
    let prepare = |project: &Project| {
        entry_of(project, path)?;
        let container = project.parts.get::<TextureBank>()?.find(path);
        if let Some(container) = container.filter(|container| project.documents().is_unsaved(container.doc)) {
            return Ok(vec![pending_file(project, container.doc)?]);
        }
        let reader = Reader::new(project)?;
        let paths = super::paths_of(path);
        let (targets, saved, words) = (paths.clone(), paths.clone(), reader.words.clone());
        let write = move |files: &sb_edit::SaveFiles| {
            // A partial override can be copied verbatim. Check both destinations
            // before reading either, so a newer project half will survive.
            let review = files.files().review_write(&targets)?;
            let fs = files.files().fs();
            let data = targets.iter().map(|path| reader.data(fs, path)).collect::<Result<Vec<_>>>()?;
            let writes: Vec<_> = targets.iter().zip(data.iter().map(AsRef::as_ref)).collect();
            files.write_reviewed(review, &writes)
        };
        let name = path.as_str().to_owned();
        let copied = words.format("TEXVIEW_Copy_Log_Copied_To_Project", &[&name]);
        Ok(vec![PendingFile::new(name, Vec::new(), paths, write).on_saved(move |project| {
            written(project, &saved);
            tracing::info!("{copied}");
        })])
    };
    finish(cx, path, prepare)
}

/// The path of a copy with another name: in the folder of the container, with its extensions.
pub fn copy_as_path(source: &VfsPath, name: &str) -> Result<VfsPath> {
    let extensions = source.file_name().split_once('.').map_or("", |(_, extensions)| extensions);
    let dot = if extensions.is_empty() { "" } else { "." };
    source.parent().join(&format!("{name}{dot}{extensions}"))
}

/// Why a copy of a container can't have a name, for the user.
pub fn copy_as_problem(project: &Project, source: &VfsPath, name: &str) -> Result<Option<String>> {
    let words = project.shared.get::<Localization>();
    let model = project.parts.get::<ProjectModel>()?;
    entry_of(project, source)?;
    if let Some(key) = stem_problem(name) {
        return Ok(Some(words.get(key).to_owned()));
    }
    let path = copy_as_path(source, name)?;
    if containers(project)?.any(|entry| entry.path == path) || model.files.fs().exists(&path) {
        return Ok(Some(words.format("TEXVIEW_Copy_Exists", &[&path.as_str()])));
    }
    // Links find containers by the name of the file. C# doesn't look at the packed ones either
    let mut others = model.locator.list(FileKind::Textures).iter();
    let is_taken = others.any(|entry| entry.name.eq_ignore_ascii_case(name));
    Ok(is_taken.then(|| words.format("TEXVIEW_Copy_Name_Taken", &[&name])))
}

/// Writes a copy of a container, with its unsaved edits, under another name into the project. The files in it that have its name
/// get the new one. Gives the path of the copy, which is among the [`containers`] from then on. Packed ones can't be copied.
pub fn copy_as(cx: &TaskContext, source: &VfsPath, name: &str) -> Result<VfsPath> {
    if data_path(source).is_some() {
        return Err(AppError::unsupported("Packed containers can't be copied under another name"));
    }
    let target = copy_as_path(source, name)?;
    let check = |project: &Project| match copy_as_problem(project, source, name)? {
        Some(problem) => Err(AppError::refused(problem)),
        None => Ok(()),
    };
    cx.read(check)?;
    let doc = open(cx, source)?;
    let prepare = |project: &Project| {
        check(project)?;
        let container = project.parts.get::<TextureBank>()?.container(doc)?.clone();
        let reader = Reader::new(project)?;
        let copied = reader.words.format("TEXVIEW_Copy_Log_Copied_As", &[&source.as_str(), &target.as_str()]);
        let entry = &container.entry;
        let entry = FileEntry::from(FileData {
            path: target.clone(),
            name: name.to_owned(),
            extension: entry.extension.clone(),
            archive: entry.archive.clone(),
            is_added: true,
        });
        let new_name = name.to_owned();
        let path = target.clone();
        let write = move |files: &sb_edit::SaveFiles| {
            let name = NewName { path, old: &container.entry.name, new: &new_name };
            // A second writer can create the target after the name check, even while the copy is encoded.
            build(&reader, &container, Some(&name))?
                .parts
                .iter()
                .try_for_each(|(path, data)| files.write_new(path, data))
        };
        // The source is read again, and nobody may write it meanwhile
        let paths = vec![target.clone(), source.clone()];
        let saved = target.clone();
        Ok(vec![PendingFile::new(target.as_str(), Vec::new(), paths, write).on_saved(move |project| {
            if let Ok(model) = project.parts.get_mut::<ProjectModel>() {
                model.locator.add(vec![entry]);
            }
            written(project, &[saved]);
            tracing::info!("{copied}");
        })])
    };
    finish(cx, &target, prepare)?;
    Ok(target)
}

fn entry_of<'a>(project: &'a Project, path: &VfsPath) -> Result<&'a FileEntry> {
    let missing = || AppError::not_found("It isn't one of the texture containers");
    containers(project)?.find(|entry| entry.path == *path).ok_or_else(missing)
}

/// Writes the one file. An error has the message for the user, and what went wrong as its details.
fn finish(cx: &TaskContext, path: &VfsPath, prepare: impl FnOnce(&Project) -> Result<Vec<PendingFile>>) -> Result<()> {
    let report = save(cx, prepare)?;
    let Some(failed) = report.failed.into_iter().next() else { return Ok(()) };
    let words = cx.shared().get::<Localization>();
    let message = words.format("TEXVIEW_Copy_Log_Failed", &[&path.as_str()]);
    let details = failed.error.message.clone();
    Err(AppError { message, ..failed.error }.with_details(details))
}
