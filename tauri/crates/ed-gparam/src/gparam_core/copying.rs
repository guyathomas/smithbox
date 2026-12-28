//! Files of the project that are made and deleted by hand: `CopyAs` and `DeleteGparamFile` of `GparamFileList.cs`.

use sb_contract::{AppError, ErrorCode, Project, Result, TaskContext};
use sb_edit::{wait_for_saves, Edit};
use sb_io::SoulsFile;
use sb_project::project_model::{FileData, FileEntry, ProjectModel};
use sb_project::vfs::{VfsPath, WriteOptions};
use sb_settings::{Localization, Settings};

use super::files::{close, find_entry, find_open, is_binder, is_named, list, reload, GparamFiles, Reader};
use super::saving::{check_counts, compress};

/// Characters that Windows doesn't allow in the name of a file.
const FORBIDDEN: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// One of the files in the [`list`].
fn entry_of(project: &Project, path: &VfsPath) -> Result<FileEntry> {
    let found = list(project)?.iter().find(|file| file.path == *path).cloned();
    found.ok_or_else(|| {
        let words = project.shared.get::<Localization>();
        AppError::not_found(words.format("GPARAM_File_Not_In_List", &[&path.as_str()]))
    })
}

/// Writes a copy of a file into the project under a new name and puts it into the list. The copy has what is unsaved in the
/// editor. The answer is its path.
pub fn copy_as(cx: &TaskContext, path: &VfsPath, name: &str) -> Result<VfsPath> {
    let words = cx.shared().get::<Localization>();
    let refuse = |key: &str, what: &str| Err(AppError::refused(words.format(key, &[&what])));
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::refused(words.get("GPARAM_FileList_CopyAs_Filename_Empty")));
    }
    if name.contains(FORBIDDEN) || name.contains(char::is_control) {
        return refuse("GPARAM_FileList_CopyAs_Filename_Invalid", name);
    }
    let (reader, source, open, options) = cx.read(|project| {
        let open = find_open(project, path).and_then(|doc| project.parts.get::<GparamFiles>().ok()?.doc(doc));
        let settings = project.shared.get::<Settings>();
        let options = WriteOptions {
            prev: settings.project.Project_Enable_Backup_Saves,
            backup: settings.project.Project_Enable_Comprehensive_Backups,
        };
        let open = open.map(|doc| (doc.to_gparam(), doc.compression()));
        Ok((Reader::new(project)?, entry_of(project, path)?, open, options))
    })?;

    // Only the name changes, not the folder and the extensions
    let old = source.path.file_name();
    let rest = old.get(..source.name.len()).filter(|start| start.eq_ignore_ascii_case(&source.name));
    let Some(rest) = rest.map(|start| &old[start.len()..]) else {
        return refuse("GPARAM_FileList_CopyAs_Unexpected_Path", source.path.as_str());
    };
    let Ok(new) = source.path.parent().join(&format!("{name}{rest}")) else {
        return refuse("GPARAM_FileList_CopyAs_Filename_Invalid", name);
    };
    let is_taken = |project: &Project| -> Result<bool> {
        let same = |file: &FileEntry| file.name.eq_ignore_ascii_case(name) && file.extension == source.extension;
        Ok(list(project)?.iter().any(same) || project.parts.get::<ProjectModel>()?.files.fs().exists(&new))
    };
    if cx.read(is_taken)? {
        return refuse("GPARAM_FileList_CopyAs_Exists", new.as_str());
    }

    let files = reader.files();
    let missing = || {
        let message = words.format("GPARAM_FileList_CopyAs_Missing_Source_Path", &[&source.path.as_str()]);
        AppError { message, ..files.fs().missing(&source.path) }
    };
    let plain = open.map(|(gparam, compression)| {
        check_counts(&gparam, &words)?;
        compress(&words, gparam.to_bytes()?, compression)
    });
    let plain = plain.transpose()?;
    let data = match plain {
        Some(data) if !is_binder(&source) => data,
        plain => {
            let data = files.fs().try_read(&source.path)?.ok_or_else(missing)?;
            if is_binder(&source) {
                // The file in it is found by its name, so it gets the new one too
                let (mut binder, compression) = reader.read_binder(&source, &data)?;
                let index = find_entry(&binder, &source.name).ok_or_else(missing)?;
                if let Some(plain) = plain {
                    binder.files[index].bytes = plain;
                }
                for file in binder.files.iter_mut().filter(|file| is_named(file, &source.name)) {
                    file.name = file.name.as_deref().map(|old| renamed(old, &source.name, name));
                }
                compress(&words, binder.to_bytes()?, compression)?
            } else {
                data.to_vec()
            }
        }
    };
    cx.check()?;
    files.write(&new, &data, &options).map_err(|error| {
        let message = words.format("GPARAM_FileList_CopyAs_Failed", &[&new.as_str()]);
        AppError { message, ..error.clone() }.with_details(error.message)
    })?;
    cx.edit(|project| {
        let entry = FileData {
            path: new.clone(),
            name: name.to_owned(),
            extension: source.extension.clone(),
            archive: source.archive.clone(),
            is_added: true,
        };
        project.parts.get_mut::<ProjectModel>()?.locator.add(vec![entry.into()]);
        ed_map::scene::rendering::invalidate(project);
        Ok(())
    })?;
    tracing::info!("{}", words.format("GPARAM_FileList_CopyAs_Done", &[&source.name.as_str(), &new.as_str()]));
    Ok(new)
}

/// The name of a file in a binder with another stem.
fn renamed(old: &str, stem: &str, name: &str) -> String {
    let start = old.rfind(['/', '\\']).map_or(0, |slash| slash + 1);
    format!("{}{name}{}", &old[..start], &old[start + stem.len()..])
}

/// Whether the project has a copy of its own, which can be deleted.
pub fn is_in_project(project: &Project, path: &VfsPath) -> bool {
    project.parts.get::<ProjectModel>().is_ok_and(|model| model.files.project().exists(path))
}

/// Deletes the project's copy of a file: it goes to `.backup`. The game's takes its place, or else the file leaves the list. What
/// is unsaved in it is lost, with the steps that touched it. The answer is whether the game has it.
pub fn delete_copy(cx: &TaskContext, path: &VfsPath) -> Result<bool> {
    wait_for_saves(cx)?;
    let (files, words) = cx.read(|project| {
        entry_of(project, path)?;
        Ok((project.parts.get::<ProjectModel>()?.files.clone(), project.shared.get::<Localization>()))
    })?;
    let removed = files.remove(path).map_err(|error| {
        let message = words.format("GPARAM_FileList_Delete_Failed", &[&path.as_str()]);
        AppError { message, ..error.clone() }.with_details(error.message)
    })?;
    if removed.is_none() {
        let message = words.format("GPARAM_FileList_Delete_Failed", &[&path.as_str()]);
        return Err(AppError::new(ErrorCode::NotFound, message));
    }
    let has_vanilla = files.vanilla().exists(path);
    let open = cx.read(|project| Ok(find_open(project, path)))?;
    if has_vanilla {
        cx.uncancellable().edit(|project| {
            ed_map::scene::rendering::invalidate(project);
            Ok(())
        })?;
        if let Some(doc) = open {
            reload(cx, doc)?;
        }
    } else {
        cx.edit(|project| {
            if let Some(doc) = find_open(project, path) {
                close(project, doc)?;
            }
            project.parts.get_mut::<ProjectModel>()?.locator.remove(path);
            ed_map::scene::rendering::invalidate(project);
            project.update_unsaved();
            Ok(())
        })?;
    }
    let done = if has_vanilla { "GPARAM_FileList_Delete_Done_Revert" } else { "GPARAM_FileList_Delete_Done_Remove" };
    tracing::info!("{}", words.format(done, &[&path.as_str()]));
    Ok(has_vanilla)
}
