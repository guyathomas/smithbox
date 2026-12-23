//! Writes changed files (`BhvBinderWrapper.PrepareSave`). The project's binder is read again and only the bytes of the changed
//! entries are replaced, so that everything else in it stays: the `.tae` files, ids, flags, order and compression.

use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::{read_file_with, write_file, Bnd4, ReadOptions};
use sb_contract::{AppError, DocId, Project, Result, SaveScope};
use sb_edit::{is_automatic_save, Edit, PendingFile, SaveFiles};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::VfsPath;
use sb_scripts::bhv::Bhv;
use sb_settings::{Localization, Settings};

use super::file::Entry;
use super::{BhvBank, BhvBinder, BhvFile};

/// The binders with unsaved files. `SaveScope::Current` has all of them, too, and with
/// `BehaviorEditor_Allow_Unmodified_Save` also the file that is shown, unless it is an automatic save.
pub fn pending_files(project: &Project, scope: SaveScope) -> Result<Vec<PendingFile>> {
    let bank = project.parts.get::<BhvBank>()?;
    let documents = project.documents();
    let settings = project.shared.get::<Settings>();
    let is_unmodified_allowed = matches!(scope, SaveScope::Current { .. })
        && !is_automatic_save()
        && settings.behavior_editor.BehaviorEditor_Allow_Unmodified_Save;
    let shown = bank.shown.filter(|_| is_unmodified_allowed);
    let is_due = |file: &&BhvFile| documents.is_unsaved(file.id) || shown == Some(file.id);
    let options = ReadOptions { ignore_asserts: settings.program.System_Ignore_Read_Asserts, dcx_fallback: None };

    let mut pending = Vec::new();
    for binder in bank.binders() {
        let files: Vec<_> = binder.files().iter().filter(is_due).map(Snapshot::new).collect();
        if !files.is_empty() {
            pending.push(pending_binder(binder, files, options, project.shared.get::<Localization>()));
        }
    }
    Ok(pending)
}

/// A file as it was when the save began.
struct Snapshot {
    doc: DocId,
    entry: Entry,
    bhv: Arc<Bhv>,
}

impl Snapshot {
    fn new(file: &BhvFile) -> Self {
        Self { doc: file.id, entry: file.entry.clone(), bhv: file.bhv.clone() }
    }
}

fn pending_binder(
    binder: &BhvBinder,
    files: Vec<Snapshot>,
    options: ReadOptions,
    words: Arc<Localization>,
) -> PendingFile {
    let path = binder.path.clone();
    let docs = files.iter().map(|file| file.doc).collect();
    let written = Arc::new(Mutex::new(Vec::new()));
    let saved = written.clone();
    let write = {
        let path = path.clone();
        move |target: &SaveFiles| {
            *written.lock() = write_binder(target, &path, &files, &options, &words)?;
            Ok(())
        }
    };
    PendingFile::new(binder.path.as_str(), docs, vec![path], write).on_saved(move |project| {
        let Ok(bank) = project.parts.get_mut::<BhvBank>() else { return };
        for (doc, bytes) in saved.lock().drain(..) {
            // It can be closed in the meantime
            if let Ok(file) = bank.file_mut(doc) {
                file.saved = bytes;
            }
            if let Ok(binder) = bank.binder_of(doc) {
                binder.game.changed();
            }
        }
    })
}

/// The answer is the new bytes of the entries.
fn write_binder(
    target: &SaveFiles,
    path: &VfsPath,
    files: &[Snapshot],
    options: &ReadOptions,
    words: &Localization,
) -> Result<Vec<(DocId, Arc<[u8]>)>> {
    let named = |key: &str| {
        let message = words.format(key, &[&path.as_str()]);
        move |error: AppError| AppError { message: format!("{message}: {}", error.message), ..error }
    };
    let failed = "EDITOR_Data_Failed_Write_Container";
    let written = files.iter().map(|file| {
        let bytes = write_file(&*file.bhv, file.entry.compression).map_err(AppError::from).map_err(named(failed))?;
        Ok((file.doc, Arc::from(bytes)))
    });
    let written: Vec<(DocId, Arc<[u8]>)> = written.collect::<Result<_>>()?;

    let unreadable = "EDITOR_Data_Failed_Read_Container";
    let data = target.files().fs().try_read(path).map_err(named(unreadable))?;
    let data = data.ok_or_else(|| AppError::not_found(words.format(unreadable, &[&path.as_str()])))?;
    let binder = read_file_with::<Bnd4>(&data, options).map_err(AppError::from);
    let (mut binder, compression) = binder.map_err(named(unreadable))?;

    for (file, (_, bytes)) in files.iter().zip(&written) {
        let name = to_lower_invariant(&file.entry.name);
        let mut same = binder
            .files
            .iter_mut()
            .filter(|entry| entry.name.as_deref().is_some_and(|found| to_lower_invariant(found) == name));
        let entry = same.nth(file.entry.nth).ok_or_else(|| {
            AppError::not_found(words.format("BHV_Data_Log_Entry_Missing", &[&file.entry.name, &path.as_str()]))
        })?;
        entry.bytes = bytes.to_vec();
    }
    let data = write_file(&binder, compression).map_err(AppError::from).map_err(named(failed))?;
    target.write(path, &data)?;
    Ok(written)
}
