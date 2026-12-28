//! Writes the effects into the binders of the project. Each binder that has a change is read again and written once, with
//! everything it needs: removed, new and changed effects, their resource lists and records, and imported resources.
//!
//! A save writes the state of the moment it began. What it wrote is noted for each binder when it is done; whatever was
//! edited, added, deleted, restored or imported meanwhile is compared with that and stays unsaved.

mod done;
mod effect;
mod write;

use super::binders::TableRecords;
use super::entry::{is_in, FxEntry};
use super::resources::StoredResource;
use super::{FxBank, PendingResource, EDITOR};
use effect::SavedEffect;
use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_containers::{BinderFile, ReadOptions};
use sb_contract::{DocId, FailedFile, Project, Result, SaveReport, TaskContext, UnsavedFile};
use sb_edit::{Edit, PendingFile};
use sb_project::project_model::{containers_game, read_options, FileEntry, ProjectModel};
use sb_project::vfs::{Text, VfsPath};
use sb_settings::Settings;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// The effects that a save of everything has to write: those with unsaved changes, by rising id.
pub fn unsaved_entries(project: &Project) -> Vec<DocId> {
    let Ok(bank) = project.parts.get::<FxBank>() else { return Vec::new() };
    let unsaved: HashSet<_> = project.documents().unsaved(EDITOR).map(|(doc, _)| doc).collect();
    bank.all().map(FxEntry::id).filter(|doc| unsaved.contains(doc)).collect()
}

/// What a save would write, for the question before the project is closed: each effect in each binder, the files to remove
/// and the imported resources.
pub(super) fn unsaved(project: &Project) -> Vec<UnsavedFile> {
    let Ok(bank) = project.parts.get::<FxBank>() else { return Vec::new() };
    let mut files: Vec<UnsavedFile> = Vec::new();
    let mut add = |name: String, doc| files.push(UnsavedFile { editor: EDITOR.to_owned(), name, doc });
    for doc in unsaved_entries(project) {
        let Ok(entry) = bank.entry(doc) else { continue };
        entry.binders.iter().for_each(|place| add(format!("{} ({})", place.path(), entry.stem), Some(doc)));
    }
    for Removal { doc, stem, place } in bank.removals() {
        let what = (bank.text)("FX_Unsaved_Removal", &[&stem]);
        add(format!("{} ({what})", place.path()), Some(doc));
    }
    // Those whose files are gone, but not their records
    for entry in bank.deleted().filter(|entry| entry.has_record && entry.on_disk.is_empty()) {
        let what = (bank.text)("FX_Unsaved_Removal", &[&entry.stem]);
        bank.table_binders.iter().for_each(|binder| add(format!("{} ({what})", binder.path), Some(entry.id)));
    }
    for resource in bank.pending_resources() {
        resource.binders().for_each(|binder| add(format!("{} ({})", binder.path, resource.file_name), None));
    }
    let mut known = HashSet::new();
    files.retain(|file| known.insert((file.name.clone(), file.doc)));
    files.sort_by(|a, b| super::text::compare(&a.name, &b.name));
    files
}

/// Saves these effects. Whatever they are, everything that isn't an edit of an effect is saved with them: files of deleted
/// effects and of those that left a binder, records in the tables, and imported resources.
///
/// An effect counts as saved when all its binders have it. A binder that can't be written doesn't hold the others, and an
/// effect that can't be written doesn't hold the others in the binder.
pub fn save(cx: &TaskContext, entries: impl FnOnce(&Project) -> Result<Vec<DocId>>) -> Result<SaveReport> {
    let failed = Arc::new(Mutex::new(Vec::new()));
    let mut report = sb_edit::save(cx, |project| pending_files(project, &entries(project)?, &failed))?;
    report.failed.append(&mut failed.lock());
    Ok(report)
}

/// The binders to write for a save of these effects. Those in `failed` afterwards are effects that aren't in a binder that
/// was written.
fn pending_files(
    project: &Project,
    entries: &[DocId],
    failed: &Arc<Mutex<Vec<FailedFile>>>,
) -> Result<Vec<PendingFile>> {
    let bank = project.parts.get::<FxBank>()?;
    let model = project.parts.get::<ProjectModel>()?;
    let save = Save {
        is_ffx: bank.format.is_ffx(),
        effect_extension: bank.format.extension(),
        options: read_options(containers_game(model.descriptor.project_type)?, &project.shared.get::<Settings>()),
        has_plain_twins: bank.format.is_ffx() && model.descriptor.project_type != sb_contract::ProjectType::DES,
        text: bank.text.clone(),
        failed: failed.clone(),
        progress: Mutex::default(),
    };
    let jobs = Jobs::collect(bank, entries);
    if !jobs.0.is_empty() {
        bank.note_save();
    }
    save.progress.lock().count(jobs.0.values());
    let save = Arc::new(save);
    jobs.in_order().into_iter().map(|job| job.into_pending(&save)).collect()
}

/// What all binders of a save share.
struct Save {
    is_ffx: bool,
    effect_extension: &'static str,
    options: ReadOptions,
    /// Dark Souls II has a binder both compressed and not. For Demon's Souls the project's files take care of that.
    has_plain_twins: bool,
    text: Text,
    failed: Arc<Mutex<Vec<FailedFile>>>,
    progress: Mutex<Progress>,
}

/// How many binders are still to come. One that failed is never noted, so that a count stays above 0.
#[derive(Default)]
struct Progress {
    effects: HashMap<DocId, usize>,
    /// By the address of the shared resource.
    resources: HashMap<usize, usize>,
    /// The binders with tables.
    tables: usize,
    has_unread_tables: bool,
    /// Effects that some binder was to get, and those that at least one has.
    tried: HashSet<DocId>,
    written: HashSet<DocId>,
}

impl Progress {
    fn count<'a>(&mut self, jobs: impl Iterator<Item = &'a Job>) {
        for job in jobs {
            job.docs_written().into_iter().for_each(|doc| *self.effects.entry(doc).or_default() += 1);
            job.resources.iter().for_each(|write| *self.resources.entry(address(&write.resource)).or_default() += 1);
            self.tables += usize::from(job.has_records());
        }
    }

    /// Whether an effect was to get into other binders of this save, and none has it.
    fn is_nowhere(&self, doc: DocId) -> bool {
        self.tried.contains(&doc) && !self.written.contains(&doc)
    }
}

fn address(resource: &Arc<PendingResource>) -> usize {
    Arc::as_ptr(resource) as usize
}

/// Everything to do in one binder.
struct Job {
    binder: FileEntry,
    removals: Vec<Removal>,
    writes: Vec<Write>,
    /// The documents that this file is part of, besides those in `writes`.
    docs: Vec<DocId>,
    add_records: Vec<NewRecord>,
    remove_records: Vec<(DocId, i32)>,
    added_records: BTreeMap<i32, TableRecords>,
    resources: Vec<ResourceWrite>,
    /// A list is shared by all occurrences of a stem in this binder.
    lists: BTreeMap<String, Option<StoredResource>>,
}

struct ResourceWrite {
    resource: Arc<PendingResource>,
    /// Missing at index time means the import can only add a file.
    previous: Option<StoredResource>,
}

/// A file of an effect that isn't to be in the binder any more.
struct Removal {
    doc: DocId,
    stem: Arc<str>,
    place: super::BinderRef,
}

struct Write {
    effect: Arc<SavedEffect>,
    name: Arc<str>,
    removed_list: Option<Arc<BinderFile>>,
    /// Whether the binder has it, or it is new there.
    is_on_disk: bool,
}

struct NewRecord {
    doc: DocId,
    /// What [`FxEntry::record_requests`] was.
    request: u32,
    id: i32,
    copy_of: Option<i32>,
    kept: Option<TableRecords>,
    /// See [`FxEntry::replaces_record`].
    is_replacing: bool,
}

impl Job {
    fn new(binder: &FileEntry) -> Self {
        Self {
            binder: binder.clone(),
            removals: Vec::new(),
            writes: Vec::new(),
            docs: Vec::new(),
            add_records: Vec::new(),
            remove_records: Vec::new(),
            added_records: BTreeMap::new(),
            resources: Vec::new(),
            lists: BTreeMap::new(),
        }
    }

    fn has_records(&self) -> bool {
        !self.add_records.is_empty() || !self.remove_records.is_empty()
    }

    /// Each effect once, also if it has several files in the binder.
    fn docs_written(&self) -> HashSet<DocId> {
        self.writes.iter().map(|write| write.effect.doc).collect()
    }

    fn into_pending(self, save: &Arc<Save>) -> Result<PendingFile> {
        let path = self.binder.path.clone();
        let twin = save.has_plain_twins.then(|| twin(&path)).flatten();
        let paths = [path.clone()].into_iter().chain(twin.clone()).collect();
        let mut docs: Vec<_> = self.docs_written().into_iter().chain(self.docs.iter().copied()).collect();
        docs.sort_unstable();
        docs.dedup();

        let (job, outcome) = (Arc::new(self), Arc::new(Mutex::new(None)));
        let (save_there, job_there, outcome_there) = (save.clone(), job.clone(), outcome.clone());
        let write = move |files: &sb_edit::SaveFiles| {
            *outcome_there.lock() = Some(save_there.write(&job_there, twin.as_ref(), files)?);
            Ok(())
        };
        let save = save.clone();
        Ok(PendingFile::new(path.as_str(), docs, paths, write).on_saved(move |project| {
            if let Some(outcome) = outcome.lock().take() {
                save.note(project, &job, outcome);
            }
        }))
    }
}

/// The same binder without compression.
fn twin(path: &VfsPath) -> Option<VfsPath> {
    VfsPath::new(super::text::strip_end(path.as_str(), ".dcx")?).ok()
}

/// By the binders' keys, in the order they come up.
struct Jobs(IndexMap<String, Job>);

impl Jobs {
    fn collect(bank: &FxBank, entries: &[DocId]) -> Self {
        let mut jobs = Self(IndexMap::new());
        let mut saved = HashSet::new();
        for entry in entries.iter().filter_map(|doc| bank.entry(*doc).ok()) {
            if !bank.has(entry.id) || !saved.insert(entry.id) {
                continue;
            }
            let Some(effect) = SavedEffect::new(bank, entry).map(Arc::new) else { continue };
            for place in entry.binders.iter() {
                let is_on_disk = is_in(&entry.on_disk, place.path());
                let removed_list = entry.removed_lists.get(place.path()).cloned();
                let write = Write { effect: effect.clone(), name: place.name.clone(), removed_list, is_on_disk };
                jobs.of(&place.binder).writes.push(write);
            }
        }
        for removal in bank.removals() {
            // One that stays in the bank and isn't saved now is still unsaved without this file
            let is_part = saved.contains(&removal.doc) || !bank.has(removal.doc);
            let job = jobs.of(&removal.place.binder);
            job.docs.extend(is_part.then_some(removal.doc));
            job.removals.push(removal);
        }
        if !bank.format.is_ffx() {
            for job in jobs.0.values_mut() {
                let files = bank.resource_files.get(job.binder.path.key());
                let writes = job.writes.iter().map(|write| &write.effect.stem);
                let removals = job.removals.iter().map(|removal| &removal.stem);
                for stem in writes.chain(removals) {
                    let key = super::text::fold(&format!("{stem}.ffxreslist"));
                    let previous = files.and_then(|files| files.get(&key)).cloned();
                    job.lists.insert(key, previous);
                }
            }
        }
        jobs.add_records(bank, &saved);
        for resource in bank.pending_resources() {
            let key = super::text::fold(&resource.file_name);
            for binder in resource.binders() {
                let previous = bank.resource_files.get(binder.path.key()).and_then(|files| files.get(&key)).cloned();
                jobs.of(binder).resources.push(ResourceWrite { resource: resource.clone(), previous });
            }
        }
        jobs
    }

    /// The binders that get an effect come before those that it leaves, so that it stays there if all of them fail. That
    /// isn't possible when effects change places.
    fn in_order(self) -> Vec<Job> {
        let mut left: Vec<Job> = self.0.into_values().collect();
        let mut sorted = Vec::with_capacity(left.len());
        let mut to_come: HashMap<DocId, usize> = HashMap::new();
        for doc in left.iter().flat_map(Job::docs_written) {
            *to_come.entry(doc).or_default() += 1;
        }
        while !left.is_empty() {
            let is_waiting = |removal: &Removal| to_come.get(&removal.doc).is_some_and(|count| *count > 0);
            let next = left.iter().position(|job| !job.removals.iter().any(is_waiting));
            let job = left.remove(next.unwrap_or_default());
            for doc in job.docs_written() {
                to_come.entry(doc).and_modify(|count| *count -= 1);
            }
            sorted.push(job);
        }
        sorted
    }

    fn of(&mut self, binder: &FileEntry) -> &mut Job {
        self.0.entry(binder.path.key().to_owned()).or_insert_with(|| Job::new(binder))
    }

    /// Dark Souls II: every table gets the records of new effects and loses those of deleted ones, whose id no other has.
    fn add_records(&mut self, bank: &FxBank, saved: &HashSet<DocId>) {
        let added: Vec<_> = bank.all().filter(|entry| entry.record.is_needed).collect();
        let removed: Vec<_> = bank.deleted().filter(|entry| entry.has_record).collect();
        if added.is_empty() && removed.is_empty() {
            return;
        }
        for binder in &bank.table_binders {
            let job = self.of(binder);
            job.docs.extend(removed.iter().map(|entry| entry.id));
            job.docs.extend(added.iter().map(|entry| entry.id).filter(|doc| saved.contains(doc)));
            job.remove_records = removed.iter().map(|entry| (entry.id, entry.effect_id)).collect();
            for entry in added.iter().chain(&removed) {
                if let Some(records) = bank.added_records.get(&entry.effect_id) {
                    let rows = records.get(binder.path.key()).cloned().unwrap_or_default();
                    job.added_records.insert(entry.effect_id, rows);
                }
            }
            let record = |entry: &&FxEntry| NewRecord {
                doc: entry.id,
                request: entry.record_requests,
                id: entry.effect_id,
                copy_of: entry.record.copy_of,
                kept: entry.record.kept.get(binder.path.key()).cloned(),
                is_replacing: entry.replaces_record,
            };
            job.add_records = added.iter().map(record).collect();
        }
    }
}

impl FxBank {
    /// Every file that the next save removes: those of effects that left a binder, and all of deleted ones.
    fn removals(&self) -> Vec<Removal> {
        let left = |entry: &&FxEntry| entry.is_moved();
        let moved = self.all().filter(left).flat_map(|entry| {
            let gone = entry.on_disk.iter().filter(|place| !entry.is_in_binder(place.path()));
            gone.map(move |place| (entry, place))
        });
        let deleted = self.deleted().flat_map(|main| self.versions_of(main));
        let deleted = deleted.flat_map(|entry| entry.on_disk.iter().map(move |place| (entry, place)));
        let removal = |(entry, place): (&FxEntry, &super::BinderRef)| Removal {
            doc: entry.id,
            stem: entry.stem.clone(),
            place: place.clone(),
        };
        moved.chain(deleted).map(removal).collect()
    }
}
