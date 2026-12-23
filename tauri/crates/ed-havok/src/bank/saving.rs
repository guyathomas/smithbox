//! Saving binders (`HavokBank.PrepareBinder`). A binder is read again and only what changed here is replaced, because the
//! editors of events, params and textures save into the same ones.

use std::borrow::Cow;
use std::collections::HashMap;
use std::mem;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::{unwrap_dcx, BinderFile, DcxType};
use sb_contract::{AppError, DocId, HistoryId, Project, Result, SaveScope};
use sb_edit::{is_automatic_save, Edit, PendingFile, SaveFiles};
use sb_havok::HavokDocument;
use sb_project::project_model::compress_for_save;
use sb_project::vfs::VfsPath;
use sb_settings::Settings;

use super::binder::{gone, BinderEntry, Stored};
use super::container::{paths, Container};
use super::loading::{find_places, missing};
use super::source::{From, Source};
use super::{HavokBank, HavokBinder, BEHAVIOR};
use crate::doc_model::HavokDocs;

/// The binders of an editor with unsaved changes, or only the one that a view shows. The file that the view shows is saved in any
/// case when the user wants that (`HavokEditor_Allow_Unmodified_Save`).
pub fn pending_files(project: &Project, editor: &'static str, scope: SaveScope) -> Result<Vec<PendingFile>> {
    let Ok(bank) = project.parts.get::<HavokBank>() else { return Ok(Vec::new()) };
    let source = Source::of(project)?;
    let SaveScope::Current { view } = scope else {
        let binders = bank.binders().filter(|binder| binder.is_in(editor));
        let jobs = binders.map(|binder| Job::new(project, &source, binder, None));
        return Ok(jobs.collect::<Result<Vec<_>>>()?.into_iter().flatten().map(Job::into_file).collect());
    };

    let shown = bank.shown(HistoryId { editor, view });
    let Some((shown, binder)) = shown.and_then(|shown| Some((shown, bank.binder(&shown.binder)?))) else {
        return nothing_to_save(&source, "HAVOK_Data_Save_File_NO_BINDER_SELECT");
    };
    let settings = project.shared.get::<Settings>();
    let is_always = match editor {
        BEHAVIOR => settings.behavior_editor.BehaviorEditor_Allow_Unmodified_Save,
        _ => settings.havok_editor.HavokEditor_Allow_Unmodified_Save,
    };
    match Job::new(project, &source, binder, shown.file.filter(|_| is_always))? {
        Some(job) => Ok(vec![job.into_file()]),
        None if shown.file.is_none() => nothing_to_save(&source, "HAVOK_Data_Save_File_NO_FILE_SELECT"),
        None => {
            tracing::info!("{}", (source.text)("EDITOR_Data_Skip_File_Save", &[&binder.name]));
            Ok(Vec::new())
        }
    }
}

/// An automatic save says nothing.
fn nothing_to_save(source: &Source, key: &str) -> Result<Vec<PendingFile>> {
    match is_automatic_save() {
        true => Ok(Vec::new()),
        false => Err(AppError::refused((source.text)(key, &[]))),
    }
}

/// A binder to write, as it was when the save began.
struct Job {
    source: Source,
    path: VfsPath,
    name: String,
    id: DocId,
    entries: Arc<Vec<BinderEntry>>,
    stored: HashMap<u32, Stored>,
    /// Files were added, removed, renamed or compressed in another way.
    is_list_changed: bool,
    files: Vec<ChangedFile>,
}

struct ChangedFile {
    uid: u32,
    doc: DocId,
    document: Arc<HavokDocument>,
}

/// What the bank has to know after a save.
#[derive(Default)]
struct Written {
    /// The contents of files that are no longer in the binder.
    deleted: Vec<(u32, Arc<[u8]>)>,
    /// These couldn't be written and are still unsaved.
    failed: Vec<DocId>,
}

impl Job {
    /// `None` when there is nothing to write.
    fn new(project: &Project, source: &Source, binder: &HavokBinder, always: Option<u32>) -> Result<Option<Self>> {
        let documents = project.documents();
        let is_list_changed = documents.is_unsaved(binder.id);
        let is_due = |(entry, doc): &(&BinderEntry, DocId)| documents.is_unsaved(*doc) || always == Some(entry.uid);
        let files = binder.open_files().filter(is_due).map(|(entry, doc)| {
            let document = project.parts.get::<HavokDocs>()?.get(doc)?.shared();
            Ok(ChangedFile { uid: entry.uid, doc, document })
        });
        let files = files.collect::<Result<Vec<_>>>()?;
        if files.is_empty() && !is_list_changed {
            return Ok(None);
        }
        Ok(Some(Self {
            source: source.clone(),
            path: binder.path.clone(),
            name: binder.name.clone(),
            id: binder.id,
            entries: binder.entries.clone(),
            stored: binder.stored.clone(),
            is_list_changed,
            files,
        }))
    }

    fn into_file(self) -> PendingFile {
        let list = self.is_list_changed.then_some(self.id);
        let docs = list.into_iter().chain(self.files.iter().map(|file| file.doc)).collect();
        let written = Arc::new(Mutex::new(Written::default()));
        let (path, id, entries) = (self.path.clone(), self.id, self.is_list_changed.then(|| self.entries.clone()));
        let (result, name) = (written.clone(), path.as_str().to_owned());
        PendingFile::new(name, docs, paths(&path), move |files| {
            *written.lock() = self.write(files)?;
            Ok(())
        })
        .on_saved(move |project| {
            let written = mem::take(&mut *result.lock());
            if let Ok(bank) = project.parts.get_mut::<HavokBank>() {
                if let Some(binder) = bank.binders.get_mut(&path).filter(|binder| binder.id == id) {
                    binder.saved(entries.as_deref(), written.deleted);
                    bank.statuses.remove(&path);
                }
            }
            written.failed.into_iter().for_each(|doc| project.mark_unsaved(doc));
        })
    }

    fn write(&self, files: &SaveFiles) -> Result<Written> {
        let mut container = self.source.existing_container(From::Project, &self.path)?;
        let mut written = Written::default();
        if self.is_list_changed {
            written.deleted = self.write_list(&mut container)?;
        }
        let stored = |entry: &BinderEntry| self.stored.get(&entry.uid).ok_or_else(gone);
        let places = match self.is_list_changed {
            true => (0..self.entries.len()).map(Some).collect(),
            false => find_places(&container, self.entries.iter().map(stored).collect::<Result<Vec<_>>>()?.into_iter()),
        };

        let mut first_error = None;
        for file in &self.files {
            let index = self.entries.iter().position(|entry| entry.uid == file.uid).ok_or_else(gone)?;
            let entry = &self.entries[index];
            let place = places[index].and_then(|place| container.files_mut().get_mut(place));
            let place = place.ok_or_else(|| missing(&self.source, &entry.name));
            let result = place.and_then(|place| {
                place.bytes = self
                    .file_bytes(file, entry, &place.bytes)
                    .map_err(|error| self.source.explain("EDITOR_Data_Failed_Write_File", &entry.name, error))?;
                Ok(())
            });
            if let Err(error) = result {
                files.warn(error.message.clone());
                written.failed.push(file.doc);
                first_error.get_or_insert(error);
            }
        }
        // The other files of the binder are written all the same
        match first_error {
            Some(error) if !self.is_list_changed && written.failed.len() == self.files.len() => return Err(error),
            _ => {}
        }
        let write = container.write(files, &self.path, &self.source.text);
        write.map_err(|error| self.source.explain("EDITOR_Data_Failed_Write_Container", self.path.as_str(), error))?;
        tracing::info!("{}", (self.source.text)("EDITOR_Data_Save_File", &[&self.name]));
        Ok(written)
    }

    /// The document as it was read: with its container, SDK, header and compendium, and compressed like the stored file.
    fn file_bytes(&self, file: &ChangedFile, entry: &BinderEntry, stored: &[u8]) -> Result<Vec<u8>> {
        let plain = file.document.write()?;
        if !entry.is_compressed() {
            return Ok(plain);
        }
        let compression = entry.compression.or_else(|| self.source.compression_of(stored));
        let compression = compression.unwrap_or_else(|| self.source.default_compression());
        compress_for_save(plain, compression, &self.source.text)
    }

    /// Gives the binder the files of the list, in its order. What another editor added since the list was read stays, behind
    /// them. The answer is the contents of those that aren't in the list any more, for an undo.
    fn write_list(&self, container: &mut Container) -> Result<Vec<(u32, Arc<[u8]>)>> {
        let known: Vec<(&u32, &Stored)> = self.stored.iter().collect();
        let places = find_places(container, known.iter().map(|(_, stored)| *stored));
        let mut old: Vec<Option<BinderFile>> = mem::take(container.files_mut()).into_iter().map(Some).collect();
        let mut on_disk: HashMap<u32, BinderFile> = HashMap::new();
        for ((uid, _), place) in known.iter().zip(places) {
            if let Some(file) = place.and_then(|place| old[place].take()) {
                on_disk.insert(**uid, file);
            }
        }

        let files = container.files_mut();
        for entry in self.entries.iter() {
            let mut file = match self.stored.get(&entry.uid) {
                Some(Stored::Memory(data)) => {
                    let name = Some(String::new());
                    BinderFile::new(entry.flags, entry.id, name, data.to_vec())
                }
                _ => on_disk.remove(&entry.uid).ok_or_else(|| missing(&self.source, &entry.name))?,
            };
            if file.name.as_deref().unwrap_or_default() != &*entry.name {
                file.name = Some(entry.name.to_string());
            }
            (file.id, file.flags, file.compression_type) = (entry.id, entry.flags, entry.binder_compression);
            if let Cow::Owned(data) = compressed(&self.source, &file.bytes, entry.compression)
                .map_err(|error| self.source.explain("EDITOR_Data_Failed_Write_File", &entry.name, error))?
            {
                file.bytes = data;
            }
            files.push(file);
        }
        files.extend(old.into_iter().flatten());
        Ok(on_disk.into_iter().map(|(uid, file)| (uid, file.bytes.into())).collect())
    }
}

/// The content of a file, compressed as it has to be. `None` leaves it as it is.
pub(super) fn compressed<'a>(source: &Source, data: &'a [u8], wanted: Option<DcxType>) -> Result<Cow<'a, [u8]>> {
    let Some(wanted) = wanted else { return Ok(data.into()) };
    let (plain, found) = unwrap_dcx(data, &source.options)?;
    if found == wanted {
        return Ok(data.into());
    }
    Ok(compress_for_save(plain.into_owned(), wanted, &source.text)?.into())
}

impl HavokBinder {
    /// After a save of the list `entries`, if that was written: every file of it is in the binder now, and the others are
    /// only here.
    fn saved(&mut self, entries: Option<&Vec<BinderEntry>>, deleted: Vec<(u32, Arc<[u8]>)>) {
        let mut seen: HashMap<Arc<str>, usize> = HashMap::new();
        for entry in entries.into_iter().flatten() {
            let count = seen.entry(entry.name.clone()).or_default();
            self.stored.insert(entry.uid, Stored::Disk { name: entry.name.clone(), nth: *count });
            *count += 1;
        }
        self.stored.extend(deleted.into_iter().map(|(uid, data)| (uid, Stored::Memory(data))));
        self.version += 1;
    }
}
