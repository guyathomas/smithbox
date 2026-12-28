//! The changes to the files of a binder that the Havok Editor's file list offers (`HavokBinderAction.cs` and the "File
//! Manipulation" of `HavokBank.cs`).
//!
//! C# changes a copy of the binder in memory. Here a change is one of the list only, which says where the content of each file
//! is. The content is copied and compressed when the binder is saved.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_containers::{is_dcx, unwrap_dcx, DcxType};
use sb_contract::{
    Action, AppError, ChangedIds, Changes, Description, DocId, HistoryId, InFile, Project, Result, TaskContext,
};
use sb_edit::Edit;
use sb_havok::HavokDocument;
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::{Text, VfsPath};

use super::binder::{gone, places, read_entries, BinderEntry, Revision, Stored};
use super::container::Container;
use super::loading::{content, missing, read_steadily, retry};
use super::names::{beside, file_name, is_dcx_name, is_file_name, renamed, stem, Names};
use super::saving::compressed;
use super::source::{From, Source};
use super::{HavokBank, HavokBinder};
use crate::doc_model::HavokDocs;

/// A change to the list of a binder's files. It is one step in the history of a view, and written with the next save.
///
/// As in C#, all files with the name of one that is chosen are changed with it, except by a deletion.
#[derive(Debug, Clone)]
pub enum FileChange {
    /// Copies files into the binder. One whose name is taken gets a number.
    Paste(Clipboard),
    Delete(Vec<u32>),
    /// The new name is without folder and without `.hkx` and `.dcx`.
    Rename {
        file: u32,
        name: String,
    },
    /// Adds files from elsewhere, each with its name. They get the folder and the flags of the last file.
    Insert(Vec<(String, Vec<u8>)>),
    /// Compresses files that aren't, like the others in the binder. That adds `.dcx` to their names.
    Compress(Vec<u32>),
    /// Changes how files are compressed.
    Recompress(Vec<u32>, DcxType),
}

/// Copied files. They are read when they are pasted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clipboard {
    binder: VfsPath,
    files: Vec<(u32, Arc<str>)>,
}

impl Clipboard {
    /// The files must be in one binder.
    pub fn copy(bank: &HavokBank, files: &[u32]) -> Result<Self> {
        let binder = bank.binder_of(*files.first().ok_or_else(gone)?)?;
        let entry = |file: &u32| Ok((*file, binder.existing(*file)?.name.clone()));
        Ok(Self { binder: binder.path.clone(), files: files.iter().map(entry).collect::<Result<_>>()? })
    }
}

impl FileChange {
    /// The localization key of what the history calls it.
    fn key(&self) -> &'static str {
        match self {
            Self::Paste(_) => "HAVOK_FileView_ContextAction_Paste",
            Self::Delete(_) => "HAVOK_FileView_ContextAction_Delete",
            Self::Rename { .. } => "HAVOK_FileView_ContextAction_Rename",
            Self::Insert(_) => "HAVOK_FileView_ContextAction_Insert",
            Self::Compress(_) => "HAVOK_FileView_ContextAction_Compress",
            Self::Recompress(..) => "HAVOK_FileView_ContextAction_ChangeCompression",
        }
    }

    /// The answer is the files that were changed or added. None when there is nothing to change; then there is no step. An error
    /// when nothing could be changed; what couldn't be changed beside others is in the log.
    pub fn execute(&self, cx: &TaskContext, view: HistoryId, binder: &VfsPath) -> Result<Vec<u32>> {
        let prepare = || {
            let files = cx.read(|project| Files::of(project, binder))?;
            if files.is_loose {
                let text = (files.source.text)("HAVOK_FileView_ContextAction_Loose_File", &[&files.name]);
                return Err(AppError::refused(text));
            }
            self.plan(cx, files)
        };
        retry(cx, binder, prepare, |project, plan| {
            let changed = plan.action.changed.clone();
            if !changed.is_empty() {
                project.execute(view, Box::new(plan.action))?;
            } else if let Some(error) = plan.failed.first() {
                return Err(error.clone());
            }
            plan.log.iter().for_each(|line| tracing::info!("{line}"));
            plan.failed.iter().for_each(|error| tracing::error!("{error}"));
            Ok(changed)
        })
    }

    fn plan(&self, cx: &TaskContext, files: Files) -> Result<Plan> {
        let mut plan = Plan::new(self, &files);
        let mut read = None;
        let (source, text) = (&files.source, &files.source.text);
        let log = |key: &str, arguments: &[&str]| text(&format!("HAVOK_FileView_ContextAction_{key}"), arguments);
        match self {
            Self::Paste(clipboard) => {
                let from = [clipboard.binder.clone()];
                let read = || cx.read(|project| Copies::of(project, clipboard))?.read(source);
                let copies = read_steadily(cx, &from, read)?;
                let mut names = Names::new(files.entries.iter().map(|entry| &*entry.name));
                for (copied, data) in copies {
                    let name = names.take(&copied.name);
                    plan.log.push(log("Paste_Log", &[&name, &files.name]));
                    plan.add(cx, BinderEntry { name: name.into(), ..copied }, data)?;
                }
            }
            Self::Delete(deleted) => {
                for uid in deleted {
                    let index = plan.after.iter().position(|entry| entry.uid == *uid).ok_or_else(gone)?;
                    let entry = plan.after.remove(index);
                    plan.log.push(log("Delete_Log", &[stem(&entry.name), &files.name]));
                    plan.action.changed.push(*uid);
                }
            }
            Self::Rename { file, name } => {
                let name = name.trim();
                if !is_file_name(name) {
                    return Err(AppError::refused(log("Rename_Invalid_Name", &[name])));
                }
                let entry = files.entry(*file)?;
                let renamed = renamed(&entry.name, name);
                let others = files.entries.iter().filter(|other| other.uid != *file && other.name != entry.name);
                if Names::new(others.map(|other| &*other.name)).has(&renamed) {
                    return Err(AppError::refused(log("Rename_Name_Taken", &[name, &files.name])));
                }
                if renamed != *entry.name {
                    let new: Arc<str> = renamed.into();
                    for entry in files.with_names_of(&[*file])? {
                        plan.log.push(log("Rename_Log", &[stem(&entry.name), stem(&new)]));
                        plan.change(BinderEntry { name: new.clone(), ..entry.clone() });
                    }
                }
            }
            Self::Insert(inserted) => {
                let Some(last) = files.entries.last() else {
                    return Err(AppError::refused(log("Insert_Empty_Binder", &[&files.name])));
                };
                let mut names = Names::new(files.entries.iter().map(|entry| &*entry.name));
                for (name, data) in inserted {
                    let name = names.take(&beside(&last.name, file_name(name)));
                    plan.log.push(log("Insert_Log", &[stem(&name), files.path.as_str()]));
                    let entry = BinderEntry { name: name.into(), compression: None, ..last.clone() };
                    plan.add(cx, entry, data.as_slice().into())?;
                }
            }
            Self::Compress(compressed) => {
                let container = read.insert(source.existing_container(From::Project, &files.path)?);
                let compression = files.usual_compression(container);
                let names = Names::new(files.entries.iter().map(|entry| &*entry.name));
                for entry in files.with_names_of(compressed)? {
                    let is_compressed = match entry.compression {
                        Some(compression) => compression != DcxType::None,
                        None => is_dcx(files.content(container, entry)?),
                    };
                    if entry.is_compressed() || is_compressed {
                        plan.log.push(log("Compress_Skipped_Log", &[stem(&entry.name)]));
                        continue;
                    }
                    // C# makes two files with one name, of which its list shows only one
                    let name = format!("{}.dcx", entry.name);
                    if names.has(&name) {
                        plan.failed.push(AppError::refused(log("Rename_Name_Taken", &[file_name(&name), &files.name])));
                        continue;
                    }
                    if let Err(error) = check_compression(compression) {
                        let key = "HAVOK_FileView_ContextAction_Compress_FAIL";
                        plan.failed.push(source.explain(key, stem(&entry.name), error));
                        continue;
                    }
                    plan.log.push(log("Compress_Log", &[stem(&entry.name), &name_of(compression)]));
                    // An undo after a save finds it compressed on the disk
                    plan.keep_undone(BinderEntry { compression: Some(DcxType::None), ..entry.clone() });
                    plan.change(BinderEntry { name: name.into(), compression: Some(compression), ..entry.clone() });
                }
            }
            Self::Recompress(changed, compression) => {
                let container = read.insert(source.existing_container(From::Project, &files.path)?);
                for entry in files.with_names_of(changed)? {
                    let name = stem(&entry.name);
                    if !entry.is_compressed() {
                        plan.log.push(log("ChangeCompression_Skipped_Log", &[name]));
                        continue;
                    }
                    // The save compresses it anew, and must be able to
                    let content = files.content(container, entry)?;
                    let old = unwrap_dcx(content, &source.options).map_err(AppError::from).and_then(|_| {
                        let old = files.compression(container, entry)?;
                        if old != *compression {
                            check_compression(*compression)?;
                        }
                        Ok(old)
                    });
                    let old = match old {
                        Ok(old) if old == *compression => continue,
                        Ok(old) => old,
                        Err(error) => {
                            let key = "HAVOK_FileView_ContextAction_ChangeCompression_FAIL";
                            plan.failed.push(source.explain(key, name, error));
                            continue;
                        }
                    };
                    let names = [name, &name_of(old), &name_of(*compression)];
                    plan.log.push(log("ChangeCompression_Log", &names));
                    plan.keep_undone(BinderEntry { compression: Some(old), ..entry.clone() });
                    plan.change(BinderEntry { compression: Some(*compression), ..entry.clone() });
                }
            }
        }
        plan.action.seen = files.revisions(&plan.action.changed, read)?;
        plan.action.after = Arc::new(plan.after.split_off(0));
        Ok(plan)
    }
}

/// Files with this compression can be written: not all kinds can, and some need the library of a game.
fn check_compression(compression: DcxType) -> Result<()> {
    Ok(sb_containers::compress(&[0; 16], compression).map(drop)?)
}

/// `DCX_KRAK`, as C# has it.
fn name_of(compression: DcxType) -> String {
    serde_json::to_value(compression).ok().and_then(|name| Some(name.as_str()?.to_owned())).unwrap_or_default()
}

/// The list of a binder when the change was planned.
struct Files {
    source: Source,
    path: VfsPath,
    name: String,
    id: DocId,
    is_loose: bool,
    entries: Arc<Vec<BinderEntry>>,
    stored: HashMap<u32, Stored>,
    seen: HashMap<u32, Revision>,
}

impl Files {
    fn of(project: &Project, path: &VfsPath) -> Result<Self> {
        let bank = project.parts.get::<HavokBank>()?;
        let binder = bank.binder(path).ok_or_else(|| AppError::not_loaded(format!("{path} isn't open")))?;
        let mut seen = binder.list_seen.clone();
        for (uid, file) in &binder.open {
            if let Some(revision) = file.seen {
                seen.entry(*uid).or_insert(revision);
            }
        }
        Ok(Self {
            source: Source::of(project)?,
            path: path.clone(),
            name: binder.name.clone(),
            id: binder.id,
            is_loose: binder.is_loose(),
            entries: binder.entries.clone(),
            stored: binder.stored.clone(),
            seen,
        })
    }

    fn entry(&self, file: u32) -> Result<&BinderEntry> {
        self.entries.iter().find(|entry| entry.uid == file).ok_or_else(gone)
    }

    /// Capture just the affected disk members before the action is installed.
    /// This runs outside the project lock and reuses a compression action's read.
    fn revisions(&self, changed: &[u32], read: Option<Container>) -> Result<Vec<(u32, Revision)>> {
        let mut seen = Vec::new();
        let mut members = Vec::new();
        for uid in changed {
            let Some(Stored::Disk { name, nth }) = self.stored.get(uid) else { continue };
            match self.seen.get(uid) {
                Some(revision) => seen.push((*uid, *revision)),
                None => members.push((*uid, name, *nth)),
            }
        }
        if members.is_empty() {
            return Ok(seen);
        }
        let container = match read {
            Some(container) => container,
            None => self.source.existing_container(From::Project, &self.path)?,
        };
        let known = places(&container);
        let from_project = self.source.files().project().exists(&self.path);
        for (uid, name, nth) in members {
            let group = known.get(&**name).ok_or_else(|| missing(&self.source, name))?;
            let index = *group.get(nth).ok_or_else(|| missing(&self.source, name))?;
            seen.push((uid, Revision::of(&container.files()[index].bytes, group.len(), from_project)));
        }
        Ok(seen)
    }

    /// These files and all others with their names, in the order of the binder.
    fn with_names_of(&self, files: &[u32]) -> Result<impl Iterator<Item = &BinderEntry>> {
        let names: HashSet<_> = files.iter().map(|file| Ok(&*self.entry(*file)?.name)).collect::<Result<_>>()?;
        Ok(self.entries.iter().filter(move |entry| names.contains(&*entry.name)))
    }

    fn content<'a>(&'a self, container: &'a Container, entry: &BinderEntry) -> Result<&'a [u8]> {
        let stored = self.stored.get(&entry.uid).ok_or_else(gone)?;
        content(container, stored).ok_or_else(|| missing(&self.source, &entry.name))
    }

    /// How a file is compressed when it is saved (`HavokBank.GetExistingDCXType`).
    fn compression(&self, container: &Container, entry: &BinderEntry) -> Result<DcxType> {
        let of_content = || Ok::<_, AppError>(self.source.compression_of(self.content(container, entry)?));
        let found = match entry.compression {
            Some(compression) => Some(compression),
            None => of_content()?,
        };
        Ok(found.unwrap_or_else(|| self.source.default_compression()))
    }

    /// That of the first compressed file, else that of the game (`HavokBank.DetectBinderDCXType`).
    fn usual_compression(&self, container: &Container) -> DcxType {
        let mut compressed = self.entries.iter().filter(|entry| entry.is_compressed());
        let found = compressed.find_map(|entry| {
            entry.compression.or_else(|| self.source.compression_of(self.content(container, entry).ok()?))
        });
        found.unwrap_or_else(|| self.source.default_compression())
    }
}

/// The files of a clipboard as the editors have them at the moment.
struct Copies {
    binder: VfsPath,
    /// `None` when the binder isn't open any more: then they are found by their names.
    open: Option<Vec<Copied>>,
    names: Vec<Arc<str>>,
}

pub(super) struct Copied {
    entry: BinderEntry,
    stored: Stored,
    /// When it has unsaved changes.
    document: Option<Arc<HavokDocument>>,
}

impl Copied {
    fn new(project: &Project, binder: &HavokBinder, entry: &BinderEntry) -> Result<Self> {
        let doc = binder.doc(entry.uid).filter(|doc| project.documents().is_unsaved(*doc));
        let docs = project.parts.get::<HavokDocs>().ok();
        let document = doc.zip(docs).map(|(doc, docs)| docs.get(doc)).transpose()?;
        Ok(Self {
            entry: entry.clone(),
            stored: binder.stored.get(&entry.uid).cloned().ok_or_else(gone)?,
            document: document.map(|doc| doc.shared()),
        })
    }

    /// The content, and how it is to be compressed when it isn't as it should be.
    fn read(&self, source: &Source, container: &Container) -> Result<(Arc<[u8]>, Option<DcxType>)> {
        let data = content(container, &self.stored).ok_or_else(|| missing(source, &self.entry.name))?;
        let Some(document) = &self.document else { return Ok((data.into(), self.entry.compression)) };
        let name = file_name(&self.entry.name);
        let written = document.write().map_err(|error| source.explain("EDITOR_Data_Failed_Write_File", name, error))?;
        tracing::info!("{}", (source.text)("HAVOK_FileView_ContextAction_Used_Unsaved_Changes_Log", &[name]));
        let compression = match self.entry.is_compressed() {
            true => self.entry.compression.or_else(|| source.compression_of(data)),
            false => Some(DcxType::None),
        };
        Ok((written.into(), Some(compression.unwrap_or_else(|| source.default_compression()))))
    }
}

impl Copies {
    fn of(project: &Project, clipboard: &Clipboard) -> Result<Self> {
        let bank = project.parts.get::<HavokBank>()?;
        let open = bank.binder(&clipboard.binder).map(|binder| {
            // Files that were renamed since then are copied all the same
            let name = |(uid, name): &(u32, Arc<str>)| binder.file(*uid).map_or(name, |entry| &entry.name).clone();
            let names: HashSet<Arc<str>> = clipboard.files.iter().map(name).collect();
            // In the order of the binder, as in C#
            let is_copied = |entry: &&BinderEntry| names.contains(&entry.name);
            binder.entries.iter().filter(is_copied).map(|entry| Copied::new(project, binder, entry)).collect()
        });
        Ok(Self {
            binder: clipboard.binder.clone(),
            open: open.transpose()?,
            names: clipboard.files.iter().map(|(_, name)| name.clone()).collect(),
        })
    }

    fn read(self, source: &Source) -> Result<Vec<(BinderEntry, Arc<[u8]>)>> {
        let container = source.existing_container(From::Project, &self.binder)?;
        let files = self.open.unwrap_or_else(|| {
            let read = read_entries(&container).into_iter().filter(|(entry, _)| self.names.contains(&entry.name));
            read.map(|(entry, stored)| Copied { entry, stored, document: None }).collect()
        });
        let read = files.into_iter().map(|file| {
            let (data, compression) = file.read(source, &container)?;
            Ok((BinderEntry { compression, ..file.entry }, data))
        });
        read.collect()
    }
}

struct Plan {
    action: ListChange,
    after: Vec<BinderEntry>,
    log: Vec<String>,
    /// Why files can't be changed. The others are changed all the same.
    failed: Vec<AppError>,
}

impl Plan {
    fn new(change: &FileChange, files: &Files) -> Self {
        let action = ListChange {
            description: Description::new((files.source.text)(change.key(), &[])),
            path: files.path.clone(),
            name: files.name.clone(),
            text: files.source.text.clone(),
            doc: files.id,
            before: files.entries.clone(),
            after: Arc::default(),
            added: Vec::new(),
            seen: Vec::new(),
            changed: Vec::new(),
        };
        Self { action, after: files.entries.to_vec(), log: Vec::new(), failed: Vec::new() }
    }

    /// Adds a file at the end, with an ID above all others.
    fn add(&mut self, cx: &TaskContext, entry: BinderEntry, data: Arc<[u8]>) -> Result<()> {
        let last = self.after.iter().map(|entry| entry.id).max().unwrap_or(-1);
        let id = last.checked_add(1).ok_or_else(|| AppError::refused("The binder has no higher file ID."))?;
        let uid = cx.read(|project| Ok(project.new_id()))?;
        self.after.push(BinderEntry { uid, id, ..entry });
        self.action.added.push((uid, data));
        self.action.changed.push(uid);
        Ok(())
    }

    fn change(&mut self, entry: BinderEntry) {
        self.action.changed.push(entry.uid);
        replace(&mut self.after, entry);
    }

    /// What an undo puts back, when that isn't quite what was there.
    fn keep_undone(&mut self, entry: BinderEntry) {
        replace(Arc::make_mut(&mut self.action.before).as_mut_slice(), entry);
    }
}

fn replace(entries: &mut [BinderEntry], entry: BinderEntry) {
    if let Some(old) = entries.iter_mut().find(|old| old.uid == entry.uid) {
        *old = entry;
    }
}

/// Changes the list of a binder.
struct ListChange {
    description: Description,
    path: VfsPath,
    name: String,
    text: Text,
    doc: DocId,
    before: Arc<Vec<BinderEntry>>,
    after: Arc<Vec<BinderEntry>>,
    /// The contents of new files, until they are in the bank.
    added: Vec<(u32, Arc<[u8]>)>,
    seen: Vec<(u32, Revision)>,
    changed: Vec<u32>,
}

impl ListChange {
    fn run(&mut self, project: &mut Project, is_undo: bool) -> Result<Changes> {
        let bank = project.parts.get_mut::<HavokBank>()?;
        let binder = bank.binders.get_mut(&self.path).filter(|binder| binder.id == self.doc);
        let binder = binder.ok_or_else(|| AppError::not_loaded(format!("{} isn't open any more", self.path)))?;
        let (from, to) = if is_undo { (&self.after, &self.before) } else { (&self.before, &self.after) };
        binder.switch(from, to).map_err(|name| {
            let key = "HAVOK_FileView_ContextAction_Rename_Name_Taken";
            AppError::refused((self.text)(key, &[file_name(&name), &self.name]))
        })?;
        for (uid, data) in self.added.drain(..) {
            binder.stored.insert(uid, Stored::Memory(data));
            bank.blocks.insert(uid..uid + 1, self.path.clone());
        }
        binder.list_seen.extend(self.seen.drain(..));
        bank.hide_deleted(&self.path);
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(self.changed.clone()), reveal: None })
    }
}

impl HavokBinder {
    /// Does to the list what makes `to` of `from`. The list isn't `from` when a step of another view came in between. C# puts
    /// back the whole list then, without what the other view added. The error is a name that another file has by now.
    fn switch(&mut self, from: &[BinderEntry], to: &Arc<Vec<BinderEntry>>) -> std::result::Result<(), Arc<str>> {
        let old: BTreeMap<u32, &BinderEntry> = from.iter().map(|entry| (entry.uid, entry)).collect();
        let new: BTreeMap<u32, &BinderEntry> = to.iter().map(|entry| (entry.uid, entry)).collect();
        let mut hidden = self.hidden.clone();
        old.keys().filter(|uid| !new.contains_key(uid)).for_each(|uid| *hidden.entry(*uid).or_default() += 1);
        for uid in new.keys().filter(|uid| !old.contains_key(uid)) {
            let steps = hidden.remove(uid).unwrap_or_default();
            if steps > 1 {
                hidden.insert(*uid, steps - 1);
            }
        }
        let is_hidden = |uid: &u32| hidden.contains_key(uid);
        self.entries = match *self.entries == *from && !new.keys().any(is_hidden) {
            true => to.clone(),
            false => {
                let list = switch(&self.entries, &old, &new, to, is_hidden);
                match taken_name(&list, &self.entries, &new) {
                    Some(name) => return Err(name),
                    None => Arc::new(list),
                }
            }
        };
        self.hidden = hidden;
        self.version += 1;
        Ok(())
    }
}

type Entries<'a> = BTreeMap<u32, &'a BinderEntry>;

fn switch(
    list: &[BinderEntry],
    old: &Entries,
    new: &Entries,
    to: &[BinderEntry],
    is_hidden: impl Fn(&u32) -> bool,
) -> Vec<BinderEntry> {
    let mut result = Vec::with_capacity(list.len() + 1);
    for entry in list.iter() {
        match (old.get(&entry.uid), new.get(&entry.uid)) {
            (Some(_), None) => {}
            (Some(old), Some(new)) => result.push(change_entry(entry, old, new)),
            _ => result.push(entry.clone()),
        }
    }
    let mut there: HashSet<u32> = result.iter().map(|entry| entry.uid).collect();
    for (index, entry) in to.iter().enumerate() {
        if old.contains_key(&entry.uid) || is_hidden(&entry.uid) || !there.insert(entry.uid) {
            continue;
        }
        // Behind the file that it comes after
        let place = |before: &BinderEntry| result.iter().position(|other| other.uid == before.uid);
        let at = to[..index].iter().rev().find_map(place).map_or(0, |index| index + 1);
        result.insert(at, entry.clone());
    }
    result
}

/// A name that a file gets although another one has it. Files that had the same name from the start can have it again.
fn taken_name(list: &[BinderEntry], before: &[BinderEntry], to: &Entries) -> Option<Arc<str>> {
    let old: HashMap<u32, &str> = before.iter().map(|entry| (entry.uid, &*entry.name)).collect();
    let mut names: HashMap<String, Vec<&BinderEntry>> = HashMap::with_capacity(list.len());
    list.iter().for_each(|entry| names.entry(to_lower_invariant(&entry.name)).or_default().push(entry));
    let has_new_name = |entry: &&BinderEntry| old.get(&entry.uid) != Some(&&*entry.name);
    let was_beside = |entry: &BinderEntry| to.get(&entry.uid).is_some_and(|old| old.name == entry.name);
    let is_taken = |entries: &&Vec<&BinderEntry>| {
        entries.len() > 1 && entries.iter().any(has_new_name) && !entries.iter().all(|entry| was_beside(entry))
    };
    names.values().find(is_taken).map(|entries| entries[0].name.clone())
}

/// Does to a file what makes `to` of `from`, and leaves the rest as it is. The ending `.dcx` of a name goes with the compression.
fn change_entry(entry: &BinderEntry, from: &BinderEntry, to: &BinderEntry) -> BinderEntry {
    let split = |entry: &BinderEntry| -> (String, String) {
        let (name, ending) = entry.name.split_at(entry.name.len() - if is_dcx_name(&entry.name) { 4 } else { 0 });
        (name.to_owned(), ending.to_owned())
    };
    let ((mut name, mut ending), old, new) = (split(entry), split(from), split(to));
    if old.0 != new.0 {
        name = new.0;
    }
    if old.1 != new.1 {
        ending = new.1;
    }
    let mut compression = if from.compression == to.compression { entry.compression } else { to.compression };
    if ending.is_empty() {
        // It was compressed by a step that is undone
        compression = compression.map(|_| DcxType::None);
    }
    BinderEntry { name: (name + &ending).into(), compression, ..entry.clone() }
}

impl Action for ListChange {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.run(project, false)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.run(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Writes files of binders into a folder, with their unsaved changes. They keep their names. The answer is their paths.
pub fn export(cx: &TaskContext, files: &[u32], folder: &Path) -> Result<Vec<PathBuf>> {
    let binders: BTreeSet<VfsPath> = cx.read(|project| {
        let bank = project.parts.get::<HavokBank>()?;
        files.iter().map(|file| Ok(bank.file(*file)?.0.path.clone())).collect()
    })?;
    let binders = Vec::from_iter(binders);
    let (source, files, containers) = read_steadily(cx, &binders, || {
        let (source, files) = cx.read(|project| {
            let bank = project.parts.get::<HavokBank>()?;
            let copied = files.iter().map(|file| {
                let (binder, entry) = bank.file(*file)?;
                Ok((binder.path.clone(), Copied::new(project, binder, entry)?))
            });
            Ok((Source::of(project)?, copied.collect::<Result<Vec<_>>>()?))
        })?;
        let read = |path: &VfsPath| Ok((path.clone(), source.existing_container(From::Project, path)?));
        let containers = binders.iter().map(read).collect::<Result<HashMap<_, _>>>()?;
        Ok((source, files, containers))
    })?;
    let mut written = Vec::new();
    for (done, (binder, file)) in files.iter().enumerate() {
        cx.progress(done, files.len())?;
        let (data, compression) = file.read(&source, &containers[binder])?;
        let data = compressed(&source, &data, compression)?;
        let path = folder.join(file_name(&file.entry.name));
        let name = path.display().to_string();
        if path.exists() {
            tracing::info!("{}", (source.text)("HAVOK_FileView_ContextAction_Export_Replaced_Log", &[&name]));
        }
        std::fs::write(&path, data).in_file(&path)?;
        tracing::info!("{}", (source.text)("HAVOK_FileView_ContextAction_Export_Log", &[&name]));
        written.push(path);
    }
    Ok(written)
}
