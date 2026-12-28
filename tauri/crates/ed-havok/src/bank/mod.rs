//! The binders with Havok files: opening, saving, and adding, deleting, renaming and compressing files in them. Package
//! `havok-bank` (tauri/docs/map-havok.md).
//!
//! [`HavokBank`] is a part of the project. The Havok Editor and the Behavior Editor share it, so that a file that both list
//! is open once. In C# each has its own.
//!
//! A task opens a binder with [`open_binder`] and one of its files with [`open_file`]; the file is then a document in
//! [`HavokDocs`](crate::doc_model::HavokDocs). What nothing needs any more is closed when a view opens another binder: that is
//! what has no unsaved change, no step in a history, and is in no view. The changes to the list of a binder are steps too, see
//! [`FileChange`]. Nothing is written before a save.
//!
//! [`Source`] reads files without opening them, also those of the game and of other places.

mod binder;
mod category;
mod changes;
mod container;
mod editor;
mod loading;
mod names;
mod object_names;
mod saving;
mod source;
mod status;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use sb_contract::{AppError, DocId, HistoryId, Part, Project, Registry, Result, VanillaStatus};
use sb_edit::{Edit, IdBlocks};
use sb_project::vfs::VfsPath;

pub use binder::{BinderEntry, HavokBinder};
pub use category::{is_behavior_graph, Category};
pub use changes::{export, Clipboard, FileChange};
pub use editor::HavokEditor;
pub use loading::{load_original, open_binder, open_file, SavedHavokBinder};
pub use names::{file_name, is_dcx_name};
pub(crate) use names::{has_extension, stem};
pub use object_names::{set_object_name, ObjectNames};
pub use source::{From, Source};
pub use status::{binder_status, refresh_statuses};

use binder::gone;

/// The ids of the two editors, also for the keys of their documents.
pub const HAVOK: &str = "hkx";
pub const BEHAVIOR: &str = "behavior";

/// There are no commands: those of the lists are in the package of the Havok Editor's interface.
pub fn register(r: &mut Registry) {
    r.editor(Arc::new(HavokEditor::Havok));
}

/// The open binders of a project, what the views show of them, and the names that users gave to Havok objects.
#[derive(Debug, Default)]
pub struct HavokBank {
    binders: BTreeMap<VfsPath, HavokBinder>,
    /// The binder of each file.
    blocks: IdBlocks<VfsPath>,
    shown: BTreeMap<HistoryId, Shown>,
    pub names: ObjectNames,
    /// How the files of saved binders compare with the game's, by name. Also of binders that aren't open.
    statuses: HashMap<VfsPath, HashMap<String, VanillaStatus>>,
    /// Replacements by another editor, including while the first list is loading.
    external_writes: BTreeMap<VfsPath, u64>,
}

impl Part for HavokBank {}

/// What a view shows. It stays open, and is what the view saves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub category: Category,
    pub binder: VfsPath,
    pub file: Option<u32>,
}

impl HavokBank {
    pub fn binder(&self, path: &VfsPath) -> Option<&HavokBinder> {
        self.binders.get(path)
    }

    pub fn binders(&self) -> impl ExactSizeIterator<Item = &HavokBinder> {
        self.binders.values()
    }

    /// The binder of a file, also of one that was deleted from it and can come back.
    pub fn binder_of(&self, file: u32) -> Result<&HavokBinder> {
        self.blocks.get(file).and_then(|path| self.binders.get(path)).ok_or_else(gone)
    }

    pub fn file(&self, file: u32) -> Result<(&HavokBinder, &BinderEntry)> {
        let binder = self.binder_of(file)?;
        Ok((binder, binder.existing(file)?))
    }

    /// The file of a document, unless it was deleted.
    pub fn file_of(&self, doc: DocId) -> Option<(&HavokBinder, &BinderEntry)> {
        self.binders().find_map(|binder| {
            let (entry, _) = binder.open_files().find(|(_, open)| *open == doc)?;
            Some((binder, entry))
        })
    }

    pub fn shown(&self, view: HistoryId) -> Option<&Shown> {
        self.shown.get(&view)
    }

    /// Notes what a view shows. `None` when it is closed or shows nothing any more.
    pub fn show(&mut self, view: HistoryId, shown: Option<Shown>) {
        match shown {
            Some(shown) => self.shown.insert(view, shown),
            None => self.shown.remove(&view),
        };
    }

    /// After files went out of the list of a binder.
    fn hide_deleted(&mut self, path: &VfsPath) {
        let Some(binder) = self.binders.get(path) else { return };
        for shown in self.shown.values_mut().filter(|shown| shown.binder == *path) {
            shown.file = shown.file.filter(|file| binder.file(*file).is_some());
        }
    }

    fn binder_mut(&mut self, path: &VfsPath) -> Result<&mut HavokBinder> {
        let missing = || AppError::not_loaded(format!("{path} isn't open any more"));
        self.binders.get_mut(path).ok_or_else(missing)
    }

    /// The documents that must stay open: those with unsaved changes, those in a history and those that a view shows. Not those
    /// of a deleted file that no undo can bring back.
    fn needed(&self, project: &Project) -> BTreeSet<DocId> {
        let documents = project.documents();
        let in_history = project.docs_in_history();
        let mut needed: BTreeSet<_> = documents.ids().filter(|doc| documents.is_unsaved(*doc)).collect();
        for binder in self.binders.values().filter(|binder| !in_history.contains(&binder.id)) {
            for (_, open) in binder.open.iter().filter(|(file, _)| binder.file(**file).is_none()) {
                needed.remove(&open.doc);
            }
        }
        needed.extend(in_history);
        for shown in self.shown.values() {
            let binder = self.binders.get(&shown.binder);
            needed.extend(binder.and_then(|binder| binder.doc(shown.file?)));
        }
        needed
    }
}
