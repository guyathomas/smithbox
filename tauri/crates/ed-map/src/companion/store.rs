//! An immutable snapshot per companion document. The map lock only protects a pointer swap.
//! Saving retains the exact snapshot submitted to the save queue, even if another edit came
//! in while the writer was running. Shared NVC files have only one slot across the two maps.

use crate::session::{history, FileKind, MapSession, NewFile, OpenMap};
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Part, Project, Result};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_project::vfs::VfsPath;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// The game's dictionary includes files which might not be installed. Only a successful
/// filesystem scan can distinguish an absent optional file from a damaged one. Retain the
/// distinction for lazy creation without making a filesystem call in an edit.
#[derive(Default)]
struct Scans(HashMap<(DocId, FileKind), HashSet<String>>);
impl Part for Scans {}

pub(super) fn scanned(project: &mut Project, map: DocId, kind: FileKind, damaged: HashSet<String>) -> Result<()> {
    project.parts.get_or_default::<Scans>().0.insert((map, kind), damaged);
    Ok(())
}

pub(super) fn can_create(project: &Project, map: DocId, kind: FileKind, name: &str) -> bool {
    project
        .parts
        .get::<Scans>()
        .ok()
        .and_then(|scans| scans.0.get(&(map, kind)))
        .is_some_and(|damaged| !damaged.contains(name))
}

pub(super) struct Slot<T> {
    pub current: Arc<T>,
    pub saved: Arc<T>,
    pub first: Arc<T>,
    /// Workers serialize saves for a project. Keep new files' exact packed bytes even if another
    /// file in this save failed. An undo may remove only a file the same slot actually wrote.
    created: Arc<parking_lot::Mutex<Created>>,
}

#[derive(Default)]
pub(super) struct Created(HashMap<VfsPath, Arc<[u8]>>);

impl Created {
    pub fn contains(&self, path: &VfsPath) -> bool {
        self.0.contains_key(path)
    }

    pub fn check(&self, files: &SaveFiles, path: &VfsPath, creating: bool) -> Result<()> {
        if let Some(expected) = self.0.get(path) {
            if files.files().project().try_read(path)?.as_deref() != Some(expected.as_ref()) {
                return Err(AppError::conflict(format!("{path} changed outside Smithbox since the last save")));
            }
        } else if creating && files.files().fs().exists(path) {
            return Err(AppError::conflict(format!("{path} already exists")));
        }
        Ok(())
    }

    pub fn remember(&mut self, path: &VfsPath, bytes: Vec<u8>) {
        self.0.insert(path.clone(), bytes.into());
    }

    pub fn write(&mut self, files: &SaveFiles, path: &VfsPath, bytes: Vec<u8>) -> Result<()> {
        if self.contains(path) {
            let review = files.files().review_write(std::slice::from_ref(path))?;
            self.check(files, path, false)?;
            files.write_reviewed(review, &[(path, &bytes)])?;
        } else {
            files.write_new(path, &bytes)?;
        }
        self.remember(path, bytes);
        Ok(())
    }

    pub fn can_remove(&self, files: &SaveFiles, path: &VfsPath) -> Result<()> {
        if !self.contains(path) {
            return Err(AppError::conflict(format!("Cannot undo creation of {path} without its saved bytes")));
        }
        self.check(files, path, false)
    }

    pub fn remove(&mut self, files: &SaveFiles, path: &VfsPath) -> Result<()> {
        let review = files.files().review_write(std::slice::from_ref(path))?;
        self.can_remove(files, path)?;
        if files.files().remove_reviewed(review, path)?.is_some() {
            self.0.remove(path);
        }
        Ok(())
    }
}

struct Store<T>(HashMap<DocId, Slot<T>>);
impl<T: Send + Sync + 'static> Part for Store<T> {}
impl<T> Default for Store<T> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<T: Send + Sync + 'static> Slot<T> {
    pub fn open(project: &mut Project, map: DocId, kind: FileKind, path: VfsPath, data: T) -> Result<DocId> {
        let doc = MapSession::open_file(project, map, NewFile { kind, path, node: None })?;
        let first = Arc::new(data);
        let slot = Self { current: first.clone(), saved: first.clone(), first, created: Default::default() };
        project.parts.get_or_default::<Store<T>>().0.insert(doc, slot);
        Ok(doc)
    }

    pub fn get(project: &Project, doc: DocId) -> Option<&Self> {
        project.parts.get::<Store<T>>().ok()?.0.get(&doc)
    }

    pub fn find(project: &Project, map: DocId, kind: FileKind) -> Result<Option<(DocId, &Self)>> {
        let map = project.parts.get::<MapSession>()?.map(map)?;
        Ok(map
            .files()
            .iter()
            .filter(|file| file.kind == kind)
            .find_map(|file| Some((file.doc, Self::get(project, file.doc)?))))
    }

    pub fn unload(project: &mut Project, map: DocId, kind: FileKind) {
        if let Ok(scans) = project.parts.get_mut::<Scans>() {
            scans.0.remove(&(map, kind));
        }
        let Ok(session) = project.parts.get::<MapSession>() else { return };
        let Ok(open) = session.map(map) else { return };
        let drop: Vec<_> = open
            .files()
            .iter()
            .filter(|f| f.kind == kind)
            .map(|f| f.doc)
            .filter(|&doc| {
                !session.maps().iter().any(|m| m.id() != map && m.files().iter().any(|other| other.doc == doc))
            })
            .collect();
        if let Ok(store) = project.parts.get_mut::<Store<T>>() {
            for doc in drop {
                store.0.remove(&doc);
            }
        }
    }

    pub fn pending(
        &self,
        doc: DocId,
        paths: Vec<VfsPath>,
        write: impl FnOnce(&SaveFiles, Arc<T>, Arc<T>, &mut Created) -> Result<()> + Send + 'static,
    ) -> PendingFile {
        let (saved, current) = (self.saved.clone(), self.current.clone());
        let written = current.clone();
        let created = self.created.clone();
        PendingFile::new(paths[0].to_string(), vec![doc], paths, move |files| {
            write(files, saved, current, &mut created.lock())
        })
        .on_saved(move |project| {
            if let Some(slot) = project.parts.get_mut::<Store<T>>().ok().and_then(|s| s.0.get_mut(&doc)) {
                slot.saved = written;
            }
        })
    }

    pub fn replace(
        project: &mut Project,
        map: DocId,
        doc: DocId,
        next: T,
        description: Description,
    ) -> Result<Changes> {
        let open = project.parts.get::<MapSession>()?.map(map)?;
        owns(open, doc)?;
        let current = Self::get(project, doc).ok_or_else(closed)?.current.clone();
        let change = Swap { doc, current, next: Arc::new(next), description };
        project.execute(history(open.view()), Box::new(change))
    }
}

fn closed() -> AppError {
    AppError::not_found("The companion file is no longer open")
}
fn owns(map: &OpenMap, doc: DocId) -> Result<()> {
    if !map.files().iter().any(|f| f.doc == doc) {
        return Err(closed());
    }
    Ok(())
}

struct Swap<T> {
    doc: DocId,
    current: Arc<T>,
    next: Arc<T>,
    description: Description,
}

impl<T: Send + Sync + 'static> Swap<T> {
    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let slot = project.parts.get_mut::<Store<T>>()?.0.get_mut(&self.doc).ok_or_else(closed)?;
        if !Arc::ptr_eq(&self.current, &slot.current) {
            return Err(AppError::conflict("The companion file changed in another view"));
        }
        std::mem::swap(&mut self.current, &mut self.next);
        slot.current = self.current.clone();
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: None })
    }
}

impl<T: Send + Sync + 'static> Action for Swap<T> {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }
    fn describe(&self) -> Description {
        self.description.clone()
    }
}
