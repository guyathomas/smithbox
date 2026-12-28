//! Saving binders (`HavokBank.PrepareBinder`). A binder is read again and only what changed here is replaced, because the
//! editors of events, params and textures save into the same ones.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::binder::FileFlags;
use sb_containers::{unwrap_dcx, BinderFile, DcxType};
use sb_contract::{AppError, DocId, HistoryId, Project, Result, SaveReport, SaveScope, Shared, TaskContext};
use sb_core::app_host::crash::guarded;
use sb_edit::{is_automatic_save, Edit, PendingFile, SaveFiles};
use sb_havok::HavokDocument;
use sb_project::project_model::compress_for_save;
use sb_project::vfs::VfsPath;
use sb_settings::{Localization, Settings};

use super::binder::{gone, places, BinderEntry, OpenFile, Revision, Stored};
use super::category::is_behavior_graph;
use super::container::{paths, Container};
use super::loading::{find_places, missing};
use super::names::{file_name, Names};
use super::source::{From, Source};
use super::{HavokBank, HavokBinder, BEHAVIOR};
use crate::behavior_core::{Behavior, SavedNames, Symbols};
use crate::doc_model::{HavokDocs, HavokMeta};
use crate::scripts;

/// Saves the binders of an editor with unsaved changes, or only the one that a view shows. The file that the view shows is saved in
/// any case when the user wants that (`HavokEditor_Allow_Unmodified_Save`).
///
/// Behavior files that changed are checked once they are written, and their names added to the name tables of the game
/// (`HavokEditorScreen.ValidateSaved`).
pub(super) fn save(cx: &TaskContext, editor: &'static str, scope: SaveScope) -> Result<SaveReport> {
    let names = Arc::new(SavedNames::default());
    let mut report = sb_edit::save(cx, |project| {
        let mut files = pending_files(project, editor, scope, &names)?;
        let settings = project.shared.get::<Settings>();
        if editor == BEHAVIOR && !files.is_empty() && settings.behavior_editor.BehaviorEditor_Update_Name_Tables {
            files.extend(names.files(&project.shared.get::<Localization>())?);
        }
        Ok(files)
    })?;
    names.finish(&mut report);
    Ok(report)
}

fn pending_files(
    project: &Project,
    editor: &'static str,
    scope: SaveScope,
    names: &Arc<SavedNames>,
) -> Result<Vec<PendingFile>> {
    let Ok(bank) = project.parts.get::<HavokBank>() else { return Ok(Vec::new()) };
    let source = Source::of(project)?;
    let SaveScope::Current { view } = scope else {
        let binders = bank.binders().filter(|binder| binder.is_in(editor));
        let jobs = binders.map(|binder| Job::new(project, &source, binder, names, None));
        let mut files: Vec<_> = jobs.collect::<Result<Vec<_>>>()?.into_iter().flatten().map(Job::into_file).collect();
        if editor == BEHAVIOR {
            files.extend(scripts::pending_files(project, None)?);
        }
        return Ok(files);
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
    let mut files = match shown.file.filter(|_| editor == BEHAVIOR) {
        Some(file) => scripts::pending_files(project, Some(file))?,
        None => Vec::new(),
    };
    match Job::new(project, &source, binder, names, shown.file.filter(|_| is_always))? {
        Some(job) => {
            files.insert(0, job.into_file());
            Ok(files)
        }
        None if !files.is_empty() => Ok(files),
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
    list_seen: HashMap<u32, Revision>,
    /// The documents being replaced, including those affected by file actions.
    open: BTreeMap<u32, OpenFile>,
    /// Files were added, removed, renamed or compressed in another way.
    is_list_changed: bool,
    /// Only a job prepared for recovery may substitute changed graph bytes.
    recovering: bool,
    files: Vec<ChangedFile>,
    writes: Arc<AtomicU64>,
    names: Arc<SavedNames>,
    shared: Shared,
}

struct ChangedFile {
    uid: u32,
    doc: DocId,
    document: Arc<HavokDocument>,
    /// A behavior that was edited, and is checked when it is written.
    is_checked: bool,
}

/// What the bank has to know after a save.
#[derive(Default)]
struct Written {
    /// Baselines for a later save or undo. Installed only after a successful write.
    revisions: Vec<(u32, Option<DocId>, Revision)>,
    /// The files as they are in the binder now, when its list was written.
    list: Option<Vec<WrittenFile>>,
    /// The contents of files that are no longer in the binder.
    deleted: Vec<(u32, Arc<[u8]>)>,
    /// These couldn't be written and are still unsaved.
    failed: Vec<DocId>,
}

struct WrittenFile {
    uid: u32,
    /// `None` for one that couldn't be written, because another program took it away.
    name: Option<Arc<str>>,
    /// Refreshed metadata from another editor, independent of our name and contents.
    header: Option<(i32, FileFlags, DcxType)>,
    /// Clear only the compression request that was actually written.
    compression: Option<DcxType>,
}

impl Job {
    /// `None` when there is nothing to write.
    fn new(
        project: &Project,
        source: &Source,
        binder: &HavokBinder,
        names: &Arc<SavedNames>,
        always: Option<u32>,
    ) -> Result<Option<Self>> {
        let documents = project.documents();
        let is_list_changed = documents.is_unsaved(binder.id);
        // A recovery copy is for unsaved edits only. A clean selected graph may
        // have newer bytes on disk even when the user normally forces a save.
        let recovering = source.files().writes_redirected();
        let always = always.filter(|_| !recovering);
        let is_due = |(entry, doc): &(&BinderEntry, DocId)| documents.is_unsaved(*doc) || always == Some(entry.uid);
        let files = binder.open_files().filter(is_due).map(|(entry, doc)| {
            let document = project.parts.get::<HavokDocs>()?.get(doc)?.shared();
            let is_checked = binder.category.editor() == BEHAVIOR && documents.is_unsaved(doc);
            Ok(ChangedFile { uid: entry.uid, doc, document, is_checked: is_checked && is_behavior_graph(&entry.name) })
        });
        let files = files.collect::<Result<Vec<_>>>()?;
        if files.is_empty() && !is_list_changed {
            return Ok(None);
        }
        let open = if is_list_changed {
            binder.open.clone()
        } else {
            files.iter().map(|file| (file.uid, binder.open[&file.uid])).collect()
        };
        Ok(Some(Self {
            source: source.clone(),
            path: binder.path.clone(),
            name: binder.name.clone(),
            id: binder.id,
            entries: binder.entries.clone(),
            stored: binder.stored.clone(),
            list_seen: if is_list_changed { binder.list_seen.clone() } else { HashMap::new() },
            open,
            is_list_changed,
            recovering,
            files,
            writes: binder.writes.clone(),
            names: names.clone(),
            shared: project.shared.clone(),
        }))
    }

    fn into_file(self) -> PendingFile {
        let list = self.is_list_changed.then_some(self.id);
        let docs = list.into_iter().chain(self.files.iter().map(|file| file.doc)).collect();
        let written = Arc::new(Mutex::new(Written::default()));
        let (path, id) = (self.path.clone(), self.id);
        let (result, name) = (written.clone(), path.as_str().to_owned());
        PendingFile::new(name, docs, paths(&path), move |files| {
            *written.lock() = self.write(files)?;
            // While nobody can read it yet
            self.writes.fetch_add(1, SeqCst);
            Ok(())
        })
        .on_saved(move |project| {
            let mut written = mem::take(&mut *result.lock());
            if let Ok(bank) = project.parts.get_mut::<HavokBank>() {
                if let Some(binder) = bank.binders.get_mut(&path).filter(|binder| binder.id == id) {
                    let list_written = written.list.is_some();
                    binder.saved(written.list.take(), mem::take(&mut written.deleted));
                    for (uid, doc, saved) in written.revisions {
                        // Undo can remove a saved insertion without ever opening it.
                        if list_written || binder.list_seen.contains_key(&uid) {
                            binder.list_seen.insert(uid, saved);
                        }
                        if let Some(open) = binder.open.get_mut(&uid).filter(|file| doc.is_none_or(|id| file.doc == id))
                        {
                            open.seen = Some(saved);
                        }
                    }
                    bank.statuses.remove(&path);
                    bank.hide_deleted(&path);
                }
            }
            written.failed.into_iter().for_each(|doc| project.mark_unsaved(doc));
        })
    }

    fn write(&self, files: &SaveFiles) -> Result<Written> {
        // Even unrelated members come from this read. If the project changes
        // before publication, retry by rebuilding from the new container.
        let review = files.files().review_write(&paths(&self.path))?;
        let mut container = self.source.existing_container(From::Project, &self.path)?;
        self.validate(&container)?;
        let mut written = Written::default();
        let stored = |entry: &BinderEntry| self.stored.get(&entry.uid).ok_or_else(gone);
        let places = match self.is_list_changed {
            true => {
                let (list, deleted) = self.write_list(&mut container, files)?;
                let mut next = 0..;
                let places = list.iter().map(|file| file.name.as_ref().and_then(|_| next.next())).collect();
                (written.list, written.deleted) = (Some(list), deleted);
                places
            }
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
        written.revisions = self.revisions(&container, &places);
        let write = container.write(files, review, &self.path, &self.source.text);
        write.map_err(|error| self.source.explain("EDITOR_Data_Failed_Write_Container", self.path.as_str(), error))?;
        tracing::info!("{}", (self.source.text)("EDITOR_Data_Save_File", &[&self.name]));
        let is_checked = |file: &&ChangedFile| file.is_checked && !written.failed.contains(&file.doc);
        for file in self.files.iter().filter(is_checked) {
            // It is written already, whatever happens here
            guarded(|| self.check(file, files));
        }
        Ok(written)
    }

    /// A name and occurrence locate a candidate, but a new duplicate can shift
    /// all the old positions. A missing group retains the normal missing-file handling.
    fn validate(&self, container: &Container) -> Result<()> {
        let known = places(container);
        let redirected = self.source.files().writes_redirected();
        let recovering = self.recovering && redirected;
        let game_only = !redirected && paths(&self.path).iter().all(|path| !self.source.files().project().exists(path));
        if self.is_list_changed {
            // A deletion or rename can target a file that was never opened.
            // Inserting a duplicate ahead of it would redirect that action.
            let entries: HashMap<_, _> = self.entries.iter().map(|entry| (entry.uid, entry)).collect();
            let mut groups = HashMap::<_, (usize, bool)>::new();
            for (uid, stored) in &self.stored {
                let Stored::Disk { name, nth } = stored else { continue };
                let (count, edited) = groups.entry(&**name).or_default();
                *count += 1;
                if entries.get(uid).is_some_and(|entry| {
                    entry.compression.is_none() && container.written_name(&entry.name).as_ref() == &**name
                }) {
                    continue;
                }
                *edited = true;
                let Some(seen) = self.list_seen.get(uid) else { continue };
                let found = known.get(&**name).map(Vec::as_slice).unwrap_or_default();
                // Only an actual document write can recover a newer graph.
                // A deletion or rename alone must never consume a replacement.
                let writing = self.files.iter().any(|file| file.uid == *uid);
                let matched = found.get(*nth).is_some_and(|&index| {
                    seen.matches(&container.files()[index], found.len(), game_only && writing, recovering && writing)
                });
                if !matched {
                    return Err(self.changed(name));
                }
            }
            for (name, (count, edited)) in groups {
                if edited && known.get(name).is_some_and(|group| group.len() != count) {
                    return Err(self.changed(name));
                }
            }
        }
        for (uid, open) in &self.open {
            let Some(Stored::Disk { name, nth }) = self.stored.get(uid) else { continue };
            let found = known.get(&**name).map(Vec::as_slice).unwrap_or_default();
            if found.is_empty() && !recovering {
                continue;
            }
            let matches = found.get(*nth).is_some_and(|&index| {
                open.seen
                    .is_some_and(|seen| seen.matches(&container.files()[index], found.len(), game_only, recovering))
            });
            if !matches {
                return Err(self.changed(name));
            }
        }
        Ok(())
    }

    fn changed(&self, name: &str) -> AppError {
        AppError::conflict(format!("{} changed on disk at {name}. Review the binder before saving.", self.path))
    }

    fn revisions(&self, container: &Container, positions: &[Option<usize>]) -> Vec<(u32, Option<DocId>, Revision)> {
        let mut copies = HashMap::new();
        for file in container.files() {
            let name = container.written_name(file.name.as_deref().unwrap_or_default());
            *copies.entry(name).or_default() += 1;
        }
        // Removing or renaming a duplicate changes its siblings' occurrence
        // count, including any sibling first opened while this save runs.
        let mut duplicates = HashSet::new();
        if self.is_list_changed {
            for stored in self.stored.values() {
                if let Stored::Disk { name, nth: 1 } = stored {
                    duplicates.insert(name);
                }
            }
        }
        let mut revisions = Vec::with_capacity(self.open.len());
        for (entry, position) in self.entries.iter().zip(positions) {
            let Some(index) = position else { continue };
            // A view can first open an inserted or recompressed file while
            // this save is writing it. Its previous bytes may exist only in memory.
            let doc = self.open.get(&entry.uid).map(|file| file.doc);
            let changed = self.is_list_changed
                && match self.stored.get(&entry.uid) {
                    Some(Stored::Memory(_)) => true,
                    Some(Stored::Disk { name, .. }) => {
                        *name != entry.name || entry.compression.is_some() || duplicates.contains(name)
                    }
                    None => false,
                };
            if doc.is_none() && !changed {
                continue;
            }
            let member = &container.files()[*index];
            let name = container.written_name(member.name.as_deref().unwrap_or_default());
            revisions.push((entry.uid, doc, Revision::of(member, copies[&name], true)));
        }
        revisions
    }

    /// Warns about the problems of a behavior that was written, and notes its names for the name tables.
    fn check(&self, file: &ChangedFile, files: &SaveFiles) {
        let Some(symbols) = Symbols::new(&file.document) else { return };
        let behavior = Behavior::new(&file.document, &symbols);
        let count = behavior.problems(&HavokMeta::of(&self.shared)).len();
        if count > 0 {
            let entry = self.entries.iter().find(|entry| entry.uid == file.uid);
            let title = format!("{}/{}", self.name, entry.map_or("", |entry| file_name(&entry.name)));
            files.warn((self.source.text)("HAVOK_Save_Problems", &[&title, &count.to_string()]));
        }
        self.names.add(&behavior);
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
    /// them. The answer is the files, and the contents of those that aren't in the list any more, for an undo.
    fn write_list(&self, container: &mut Container, files: &SaveFiles) -> Result<(Vec<WrittenFile>, Deleted)> {
        let known: Vec<(&u32, &Stored)> = self.stored.iter().collect();
        let places = find_places(container, known.iter().map(|(_, stored)| *stored));
        let mut old: Vec<Option<BinderFile>> = mem::take(container.files_mut()).into_iter().map(Some).collect();
        let mut on_disk: HashMap<u32, BinderFile> = HashMap::new();
        for ((uid, _), place) in known.iter().zip(places) {
            if let Some(file) = place.and_then(|place| old[place].take()) {
                on_disk.insert(**uid, file);
            }
        }

        // Insert and paste select unused IDs and names when the action is
        // staged. Recheck outside additions and IDs reassigned on disk, so
        // duplicate IDs already in the source remain valid. -1 means no ID.
        let outside = old.iter().flatten();
        let names = Names::new(outside.clone().filter_map(|file| file.name.as_deref()));
        let reassigned = self.entries.iter().filter_map(|entry| {
            let member = on_disk.get(&entry.uid)?;
            (member.id != entry.id).then_some(member.id)
        });
        let ids: HashSet<_> = outside.map(|file| file.id).chain(reassigned).filter(|id| *id != -1).collect();
        for entry in self.entries.iter() {
            let taken = match self.stored.get(&entry.uid) {
                Some(Stored::Memory(_)) => ids.contains(&entry.id) || names.has(&container.written_name(&entry.name)),
                Some(Stored::Disk { name, .. }) if *name != entry.name => {
                    names.has(&container.written_name(&entry.name))
                }
                _ => false,
            };
            if taken {
                return Err(AppError::conflict(format!(
                    "{} changed on disk. Review the name and ID of {} before saving.",
                    self.path, entry.name
                )));
            }
        }

        let mut new = Vec::with_capacity(self.entries.len());
        let mut list = Vec::with_capacity(self.entries.len());
        for entry in self.entries.iter() {
            let mut file = match self.stored.get(&entry.uid) {
                Some(Stored::Memory(data)) => new_member(entry, data.to_vec()),
                _ => match on_disk.remove(&entry.uid).or_else(|| self.open_file(entry)) {
                    Some(file) => file,
                    // The others are saved all the same
                    None => {
                        files.warn(missing(&self.source, &entry.name).message);
                        list.push(WrittenFile { uid: entry.uid, name: None, header: None, compression: None });
                        continue;
                    }
                },
            };
            if file.name.as_deref().unwrap_or_default() != &*entry.name {
                file.name = Some(entry.name.to_string());
            }
            let current = (file.id, file.flags, file.compression_type);
            let header = (current != (entry.id, entry.flags, entry.binder_compression)).then_some(current);
            if let Cow::Owned(data) = compressed(&self.source, &file.bytes, entry.compression)
                .map_err(|error| self.source.explain("EDITOR_Data_Failed_Write_File", &entry.name, error))?
            {
                file.bytes = data;
            }
            let name = match container.written_name(&entry.name) {
                name if name == *entry.name => entry.name.clone(),
                name => name.into(),
            };
            list.push(WrittenFile { uid: entry.uid, name: Some(name), header, compression: entry.compression });
            new.push(file);
        }
        new.extend(old.into_iter().flatten());
        *container.files_mut() = new;
        Ok((list, on_disk.into_iter().map(|(uid, file)| (uid, file.bytes.into())).collect()))
    }

    /// A file with changes that another program took away. `None` when it has none, or can't be written.
    fn open_file(&self, entry: &BinderEntry) -> Option<BinderFile> {
        let file = self.files.iter().find(|file| file.uid == entry.uid)?;
        let data = self.file_bytes(file, entry, &[]).ok()?;
        Some(new_member(entry, data))
    }
}

fn new_member(entry: &BinderEntry, bytes: Vec<u8>) -> BinderFile {
    BinderFile {
        flags: entry.flags,
        id: entry.id,
        name: Some(entry.name.to_string()),
        bytes,
        compression_type: entry.binder_compression,
    }
}

type Deleted = Vec<(u32, Arc<[u8]>)>;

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
    /// After a save, with the list if that was written: every file of it is in the binder now, and the others are only here.
    fn saved(&mut self, list: Option<Vec<WrittenFile>>, deleted: Deleted) {
        let mut seen: HashMap<Arc<str>, usize> = HashMap::new();
        let mut lost = HashSet::new();
        let mut refreshed = HashMap::new();
        for WrittenFile { uid, name, header, compression } in list.into_iter().flatten() {
            let Some(name) = name else {
                self.stored.remove(&uid);
                lost.insert(uid);
                continue;
            };
            if header.is_some() || compression.is_some() {
                refreshed.insert(uid, (header, compression));
            }
            let count = seen.entry(name.clone()).or_default();
            self.stored.insert(uid, Stored::Disk { name, nth: *count });
            *count += 1;
        }
        if !lost.is_empty() || !refreshed.is_empty() {
            Arc::make_mut(&mut self.entries).retain_mut(|entry| {
                if let Some(&(header, compression)) = refreshed.get(&entry.uid) {
                    if let Some(header) = header {
                        (entry.id, entry.flags, entry.binder_compression) = header;
                    }
                    if entry.compression == compression {
                        entry.compression = None;
                    }
                }
                !lost.contains(&entry.uid)
            });
        }
        self.stored.extend(deleted.into_iter().map(|(uid, data)| (uid, Stored::Memory(data))));
        self.list_seen.retain(|uid, _| matches!(self.stored.get(uid), Some(Stored::Disk { .. })));
        self.version += 1;
        self.known_writes = self.writes.load(SeqCst);
    }
}
