use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use sb_containers::BinderFile;
use sb_contract::{AppError, DocId, HistoryId, Project, Result, TaskContext};
use sb_edit::{wait_for_saves, DocKey, Edit, Replaced, UnsavedRule};
use sb_havok::HavokDocument;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;

use super::binder::{gone, places, read_entries, BinderEntry, OpenFile, Original, Revision, Stored};
use super::container::{compendium, is_compendium, read_document, Container};
use super::names::stem;
use super::source::{From, Source};
use super::{Category, HavokBank, HavokBinder, Shown, BEHAVIOR};
use crate::behavior_core::BehaviorFiles;
use crate::doc_model::{Comparison, HavokDocs};

/// Reads which files a binder has, and closes the binders that nothing needs any more (`HavokBank.PopulateFiles`). The view,
/// if there is one, shows the binder afterwards.
///
/// A binder that is open is read again, since another editor or program may have changed it. Files with unsaved changes, in
/// a history or in a view stay as they are, and so does the list while it has changes that aren't saved or can be undone.
pub fn open_binder(cx: &TaskContext, view: Option<HistoryId>, category: Category, path: &VfsPath) -> Result<()> {
    let prepare = || {
        let (source, is_kept) = cx.read(|project| {
            let bank = project.parts.get::<HavokBank>().ok();
            let is_kept = bank.is_some_and(|bank| bank.binder(path).is_some_and(|binder| is_changed(project, binder)));
            Ok((Source::of(project)?, is_kept))
        })?;
        match is_kept {
            true => Ok(None),
            false => Ok(Some(read_entries(&source.existing_container(From::Project, path)?))),
        }
    };
    retry(cx, path, prepare, |project, entries| {
        let changed = HavokBank::outside(project, |project, bank| {
            let changed = bank.place(project, category, path, entries)?;
            if let Some(view) = view {
                let shown = bank.shown(view).filter(|shown| shown.category == category && shown.binder == *path);
                let file = shown.and_then(|shown| shown.file).filter(|file| bank.file(*file).is_ok());
                bank.show(view, Some(Shown { category, binder: path.clone(), file }));
            }
            bank.close_unneeded(project, category.editor(), Some(path))?;
            Ok(changed)
        })?;
        match changed {
            // The other views that show it have to know
            Some(list) => project.replace(&[list], |_| Ok(Replaced::AsSaved)),
            None => Ok(()),
        }
    })
}

/// Reads something of a binder without a lock and then changes the project with it, again when the list of the binder
/// changed or was saved in between. What is read waits for a save by itself, and then the names in the list are the old ones.
pub(super) fn retry<T, R>(
    cx: &TaskContext,
    path: &VfsPath,
    prepare: impl Fn() -> Result<T>,
    change: impl Fn(&mut Project, T) -> Result<R>,
) -> Result<R> {
    let paths = [path.clone()];
    for _ in 0..10 {
        let before = states(cx, &paths)?;
        let prepared = prepare();
        let done = cx.edit(|project| match states_of(project, &paths).as_ref() == Some(&before) {
            true => change(project, prepared?).map(Some),
            false => Ok(None),
        })?;
        if let Some(done) = done {
            return Ok(done);
        }
    }
    Err(AppError::conflict(format!("{path} changes all the time")))
}

/// Reads something of several binders in the same way, without changing the project.
pub(super) fn read_steadily<T>(cx: &TaskContext, paths: &[VfsPath], read: impl Fn() -> Result<T>) -> Result<T> {
    for _ in 0..10 {
        let before = states(cx, paths)?;
        let found = read();
        if cx.read(|project| Ok(states_of(project, paths).as_ref() == Some(&before)))? {
            return found;
        }
    }
    Err(AppError::conflict("The files change all the time"))
}

/// External replacements of each path, and the state of its list if open.
type States = Vec<(u64, Option<(DocId, u64, u64)>)>;

/// `None` while a save has written one of them and the list doesn't know yet.
fn states_of(project: &Project, paths: &[VfsPath]) -> Option<States> {
    let bank = project.parts.get::<HavokBank>().ok();
    let state = |path: &VfsPath| {
        let writes = bank.and_then(|bank| bank.external_writes.get(path)).copied().unwrap_or_default();
        let listed = match bank.and_then(|bank| bank.binder(path)) {
            Some(binder) => Some(binder.state()?),
            None => None,
        };
        Some((writes, listed))
    };
    paths.iter().map(state).collect()
}

fn states(cx: &TaskContext, paths: &[VfsPath]) -> Result<States> {
    loop {
        if let Some(states) = cx.read(|project| Ok(states_of(project, paths)))? {
            return Ok(states);
        }
        wait_for_saves(cx)?;
    }
}

/// Whether the list of a binder isn't the one on the disk, or can be brought back to one that isn't.
fn is_changed(project: &Project, binder: &HavokBinder) -> bool {
    project.documents().is_unsaved(binder.id) || project.docs_in_history().contains(&binder.id)
}

/// The list from another editor's verified output. Keep only metadata, so a
/// large split collision binder need not be decoded again under the edit lock.
pub struct SavedHavokBinder {
    path: VfsPath,
    entries: Vec<(BinderEntry, Stored)>,
}

impl SavedHavokBinder {
    pub fn new(path: VfsPath, files: &[BinderFile]) -> Self {
        Self { path, entries: super::binder::entries_of(files) }
    }

    /// A clean file list can be refreshed. An open document or undoable list
    /// change could later overwrite the replacement.
    pub fn check(&self, project: &Project) -> Result<()> {
        let Some(binder) = project.parts.get::<HavokBank>().ok().and_then(|b| b.binder(&self.path)) else {
            return Ok(());
        };
        if !binder.open.is_empty() || is_changed(project, binder) || binder.state().is_none() {
            return Err(AppError::conflict(format!(
                "Save your changes and close {} in the Havok Editor before replacing it.",
                self.path
            )));
        }
        Ok(())
    }

    /// After a successful write, in the same project edit as the checks.
    pub fn apply_all(project: &mut Project, written: Vec<Self>) -> Result<()> {
        if written.is_empty() {
            return Ok(());
        }
        let lists = HavokBank::outside(project, |project, bank| {
            let mut lists = Vec::new();
            for Self { path, entries } in written {
                *bank.external_writes.entry(path.clone()).or_default() += 1;
                bank.statuses.remove(&path);
                let Some(category) = bank.binder(&path).map(|binder| binder.category) else { continue };
                if let Some(list) = bank.place(project, category, &path, Some(entries))? {
                    bank.hide_deleted(&path);
                    lists.push(list);
                }
            }
            Ok(lists)
        })?;
        if !lists.is_empty() {
            project.replace(&lists, |_| Ok(Replaced::AsSaved))?;
        }
        Ok(())
    }
}

/// Reads a file of an open binder, unless it is open, and gives its document (`HavokBank.LoadHavokFile`). The view, if there
/// is one, shows it afterwards.
pub fn open_file(cx: &TaskContext, view: Option<HistoryId>, file: u32) -> Result<DocId> {
    let show = |project: &mut Project| -> Result<()> {
        let bank = project.parts.get_mut::<HavokBank>()?;
        if let Some(view) = view {
            let binder = bank.file(file)?.0;
            let category = bank.shown(view).filter(|shown| shown.binder == binder.path).map(|shown| shown.category);
            let shown =
                Shown { category: category.unwrap_or(binder.category), binder: binder.path.clone(), file: Some(file) };
            bank.show(view, Some(shown));
        }
        Ok(())
    };
    let is_open = |project: &Project| -> Result<_> { Ok(project.parts.get::<HavokBank>()?.file(file)?.0.doc(file)) };

    let path = cx.read(|project| Ok(project.parts.get::<HavokBank>()?.file(file)?.0.path.clone()))?;
    // Nothing is read of a file that is open
    let prepare = || {
        let contents = cx.read(|project| match is_open(project)? {
            Some(_) => Ok(None),
            None => Contents::of(project, file).map(Some),
        })?;
        contents.map(|contents| contents.read()).transpose()
    };
    retry(cx, &path, prepare, |project, document| {
        if let Some(doc) = is_open(project)? {
            show(project)?;
            return Ok(doc);
        }
        let (document, seen) = document.ok_or_else(|| AppError::conflict(format!("{path} was closed")))?;
        let editor = project.parts.get::<HavokBank>()?.file(file)?.0.category.editor();
        // Not its name, which can change
        let key = DocKey::new(editor, format!("{path}|{file}"));
        let doc = HavokDocs::open(project, key, UnsavedRule::AnyEdit, document)?;
        project.parts.get_mut::<HavokBank>()?.binder_mut(&path)?.open.insert(file, OpenFile { doc, seen });
        show(project)?;
        Ok(doc)
    })
}

/// What it takes to read a file of the bank outside of the project's lock.
struct Contents {
    source: Source,
    binder: VfsPath,
    category: Category,
    name: Arc<str>,
    stored: Stored,
    compendium: Option<Stored>,
}

impl Contents {
    fn of(project: &Project, file: u32) -> Result<Self> {
        let (binder, entry) = project.parts.get::<HavokBank>()?.file(file)?;
        let stored = |entry: &BinderEntry| binder.stored.get(&entry.uid).cloned();
        Ok(Self {
            source: Source::of(project)?,
            binder: binder.path.clone(),
            category: binder.category,
            name: entry.name.clone(),
            stored: stored(entry).ok_or_else(gone)?,
            compendium: binder.entries.iter().find(|entry| is_compendium(&entry.name)).and_then(stored),
        })
    }

    fn read(&self) -> Result<(HavokDocument, Option<Revision>)> {
        let source = &self.source;
        let container = source.existing_container(From::Project, &self.binder)?;
        let bytes = |stored| content(&container, stored).ok_or_else(|| missing(source, &self.name));
        let compendium = || {
            let data = self.compendium.as_ref().map(bytes).transpose()?;
            data.map(|data| compendium(data, source.profile, &source.options)).transpose()
        };
        let (data, seen) = match &self.stored {
            Stored::Disk { name, nth } => {
                let matches = |file: &&BinderFile| file.name.as_deref().unwrap_or_default() == &**name;
                let mut group = container.files().iter().filter(matches);
                let member = group.nth(*nth).ok_or_else(|| missing(source, &self.name))?;
                let copies = *nth + 1 + group.count();
                let from_project = source.files().project().exists(&self.binder);
                (member.bytes.as_slice(), Some(Revision::of(member, copies, from_project)))
            }
            Stored::Memory(data) => (&data[..], None),
        };
        let document = read_document(data, source.profile, &source.options, compendium)
            .map_err(|error| source.explain(self.category.read_error(), stem(&self.name), error))?;
        Ok((document, seen))
    }
}

/// `None` when the binder on the disk no longer has the file.
pub(super) fn content<'a>(container: &'a Container, stored: &'a Stored) -> Option<&'a [u8]> {
    match stored {
        Stored::Memory(data) => Some(data),
        Stored::Disk { name, nth } => {
            let is_it = |file: &&BinderFile| file.name.as_deref().unwrap_or_default() == &**name;
            container.files().iter().filter(is_it).nth(*nth).map(|file| &*file.bytes)
        }
    }
}

pub(super) fn missing(source: &Source, file: &str) -> AppError {
    AppError::not_found((source.text)("EDITOR_Data_Failed_Locate_Internal_File", &[file]))
}

/// Reads the game's copy of an open file, for [`HavokBank::comparison`]. Does nothing when that was done. When it can't be read,
/// that is in the log and there is no comparison, until another call tries again.
pub fn load_original(cx: &TaskContext, file: u32) -> Result<()> {
    let is_wanted = |binder: &HavokBinder| {
        binder.doc(file).is_some() && binder.original(file).is_none_or(|original| original.document.is_err())
    };
    let wanted = cx.read(|project| {
        let (binder, entry) = project.parts.get::<HavokBank>()?.file(file)?;
        Ok(is_wanted(binder).then(|| (Source::of(project), binder.path.clone(), entry.name.clone())))
    })?;
    let Some((source, path, name)) = wanted else { return Ok(()) };
    let source = source?;
    let document = source.read_original(&path, &name).map(|document| document.map(Arc::new));
    if let Err(error) = &document {
        tracing::error!("{} {error}", (source.text)("HAVOK_Changes_Read_Failed", &[&name]));
    }
    cx.edit(|project| {
        let binder = project.parts.get_mut::<HavokBank>()?.binder_mut(&path)?;
        if is_wanted(binder) {
            binder.originals.insert(file, Original::new(document));
        }
        Ok(())
    })
}

impl HavokBank {
    /// How an open file compares with the game's copy, its unsaved changes included. `None` before [`load_original`], when that
    /// couldn't read it, and when the file isn't open.
    pub fn comparison(&self, project: &Project, file: u32) -> Option<Arc<Comparison>> {
        let binder = self.binder_of(file).ok()?;
        let original = binder.originals.get(&file)?;
        let vanilla = original.document.as_ref().ok()?;
        let doc = project.parts.get::<HavokDocs>().ok()?.get(binder.doc(file)?).ok()?;
        let mut last = original.comparison.lock();
        if let Some((_, comparison)) = last.as_ref().filter(|(changes, _)| *changes == doc.changes()) {
            return Some(comparison.clone());
        }
        let comparison = Arc::new(Comparison::new(doc.document(), vanilla.clone()));
        *last = Some((doc.changes(), comparison.clone()));
        Some(comparison)
    }

    /// Takes the bank out of the project, so that both can be changed. The unsaved files are none in the meantime.
    fn outside<R>(project: &mut Project, change: impl FnOnce(&mut Project, &mut Self) -> Result<R>) -> Result<R> {
        let mut bank = project.parts.remove::<Self>().unwrap_or_default();
        let result = change(project, &mut bank);
        project.parts.insert(bank);
        project.update_unsaved();
        result
    }

    /// Puts what was read of a binder into the bank. `None` keeps the list as it is. The answer is the document of the list when
    /// the binder was open with another one.
    fn place(
        &mut self,
        project: &mut Project,
        category: Category,
        path: &VfsPath,
        read: Option<Vec<(BinderEntry, Stored)>>,
    ) -> Result<Option<DocId>> {
        let needed = self.needed(project);
        let mut changed = None;
        if let Some(read) = read {
            let is_new = !self.binders.contains_key(path);
            if is_new {
                let id = project.open_doc(DocKey::new(category.editor(), path.as_str()), UnsavedRule::AnyEdit)?;
                let binder = HavokBinder {
                    path: path.clone(),
                    name: binder_name(project, path),
                    category,
                    editors: BTreeSet::new(),
                    id,
                    entries: Arc::default(),
                    hidden: HashMap::new(),
                    stored: HashMap::new(),
                    list_seen: HashMap::new(),
                    open: BTreeMap::new(),
                    version: 0,
                    writes: Arc::new(AtomicU64::new(0)),
                    known_writes: 0,
                    originals: HashMap::new(),
                };
                self.binders.insert(path.clone(), binder);
            }
            let binder = self.binder_mut(path)?;
            let version = binder.version;
            let new = binder.replace(project, read, &needed);
            changed = (binder.version != version && !is_new).then_some(binder.id);
            for uid in new {
                self.blocks.insert(uid..uid + 1, path.clone());
            }
            if changed.is_some() {
                self.statuses.remove(path);
            }
        }
        // They are read again when a view opens them
        let binder = self.binder_mut(path)?;
        binder.editors.insert(category.editor());
        let unneeded: Vec<_> =
            binder.open.iter().filter(|(_, file)| !needed.contains(&file.doc)).map(|(uid, _)| *uid).collect();
        for uid in unneeded {
            binder.close_file(project, uid)?;
        }
        Ok(changed)
    }

    /// Closes the other binders of an editor that nothing needs.
    fn close_unneeded(&mut self, project: &mut Project, editor: &str, except: Option<&VfsPath>) -> Result<()> {
        let needed = self.needed(project);
        let is_unneeded = |binder: &&HavokBinder| {
            Some(&binder.path) != except
                && binder.is_in(editor)
                && !needed.contains(&binder.id)
                && !binder.open.values().any(|file| needed.contains(&file.doc))
                && !self.shown.values().any(|shown| shown.binder == binder.path)
        };
        let unneeded: Vec<_> = self.binders().filter(is_unneeded).map(|binder| binder.path.clone()).collect();
        unneeded.iter().try_for_each(|path| self.close(project, path))
    }

    fn close(&mut self, project: &mut Project, path: &VfsPath) -> Result<()> {
        let Some(mut binder) = self.binders.remove(path) else { return Ok(()) };
        BehaviorFiles::closed(project, &binder);
        self.blocks.retain(|owner| owner != path);
        for uid in binder.open.keys().copied().collect::<Vec<_>>() {
            binder.close_file(project, uid)?;
        }
        project.close_doc(binder.id).map(drop)
    }

    /// Notes that a view shows nothing any more, and closes what was open only for it.
    pub(crate) fn hide(project: &mut Project, view: HistoryId) -> Result<()> {
        Self::outside(project, |project, bank| {
            bank.show(view, None);
            bank.close_unneeded(project, view.editor, None)
        })
    }

    /// Closes the binders that only this editor opened with all that is unsaved in them. Undo steps that touched them are dropped.
    pub(super) fn close_all(project: &mut Project, editor: &str) -> Result<()> {
        if editor == BEHAVIOR {
            project.parts.remove::<BehaviorFiles>();
        }
        if !project.parts.contains::<Self>() {
            return Ok(());
        }
        Self::outside(project, |project, bank| {
            bank.shown.retain(|view, _| view.editor != editor);
            let mut paths = Vec::new();
            for binder in bank.binders.values_mut() {
                if binder.editors.remove(editor) && binder.editors.is_empty() {
                    paths.push(binder.path.clone());
                }
            }
            paths.iter().try_for_each(|path| bank.close(project, path))
        })
    }
}

fn binder_name(project: &Project, path: &VfsPath) -> String {
    let known = project.parts.get::<ProjectModel>().ok().and_then(|model| model.locator.find(path));
    known.map_or_else(|| path.file_name().split('.').next().unwrap_or_default().to_owned(), |entry| entry.name.clone())
}

impl HavokBinder {
    fn close_file(&mut self, project: &mut Project, uid: u32) -> Result<()> {
        self.originals.remove(&uid);
        match self.open.remove(&uid) {
            Some(file) => HavokDocs::close(project, file.doc).map(drop),
            None => Ok(()),
        }
    }

    /// Takes over the list that was read from the disk. Files that were there keep their ids. The answer is the new ids.
    fn replace(&mut self, project: &Project, read: Vec<(BinderEntry, Stored)>, needed: &BTreeSet<DocId>) -> Vec<u32> {
        let mut known: HashMap<(Arc<str>, usize), u32> = HashMap::new();
        for (uid, stored) in &self.stored {
            if let Stored::Disk { name, nth } = stored {
                known.insert((name.clone(), *nth), *uid);
            }
        }
        let mut new = Vec::new();
        let (mut entries, mut stored) = (Vec::with_capacity(read.len()), HashMap::with_capacity(read.len()));
        for (mut entry, place) in read {
            let found = match &place {
                Stored::Disk { name, nth } => known.remove(&(name.clone(), *nth)),
                Stored::Memory(_) => None,
            };
            entry.uid = found.unwrap_or_else(|| {
                let uid = project.new_id();
                new.push(uid);
                uid
            });
            stored.insert(entry.uid, place);
            entries.push(entry);
        }
        // Another program took a file away that has changes here. C# forgets those, here the old list stays
        let is_lost = |(uid, file): (&u32, &OpenFile)| needed.contains(&file.doc) && !stored.contains_key(uid);
        if self.open.iter().any(is_lost) {
            return Vec::new();
        }
        if *self.entries != entries {
            self.version += 1;
        }
        self.list_seen.clear();
        (self.entries, self.stored) = (Arc::new(entries), stored);
        new
    }
}

#[cfg(test)]
#[test]
fn an_external_save_during_the_first_load_retries_only_that_binder() {
    use sb_contract::{Host, Registry, Shared};
    use std::cell::Cell;

    let host = Host::new(Shared::default(), Registry::default());
    let project = host.add_project(|_| Ok(())).unwrap();
    let cx = TaskContext::detached(&host, Some(project));
    let path = VfsPath::new("/map/a.hkxbhd").unwrap();
    for (saved, expected) in [(path.clone(), 2), (VfsPath::new("/map/b.hkxbhd").unwrap(), 1)] {
        let count = Cell::new(0);
        let read = || {
            count.set(count.get() + 1);
            if count.get() == 1 {
                let binder = SavedHavokBinder::new(saved.clone(), &[]);
                cx.edit(|p| SavedHavokBinder::apply_all(p, vec![binder]))?;
            }
            Ok(count.get())
        };
        assert_eq!(retry(&cx, &path, read, |_, result| Ok(result)).unwrap(), expected);
    }
}

/// The place of each file of a list in the binder on the disk. `None` for one that isn't there.
pub(super) fn find_places<'a>(container: &Container, stored: impl Iterator<Item = &'a Stored>) -> Vec<Option<usize>> {
    let places = places(container);
    let place = |stored: &Stored| match stored {
        Stored::Disk { name, nth } => places.get(&**name)?.get(*nth).copied(),
        Stored::Memory(_) => None,
    };
    stored.map(place).collect()
}
