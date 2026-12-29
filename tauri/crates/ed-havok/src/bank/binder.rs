use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, DcxType};
use sb_contract::{AppError, DocId, Result};
use sb_havok::HavokDocument;
use sb_project::vfs::VfsPath;
use sha2::{Digest, Sha256};

use super::container::{is_loose, Container};
use super::names::is_dcx_name;
use super::Category;
use crate::behavior_core::GameBehavior;
use crate::doc_model::Comparison;

/// A binder with Havok files, or a loose file, whose list was read. It has all files of the binder, also those of other
/// editors.
#[derive(Debug)]
pub struct HavokBinder {
    pub path: VfsPath,
    /// `c0000` of `/chr/c0000.behbnd.dcx`.
    pub name: String,
    /// That of the list it was opened from first.
    pub category: Category,
    /// Those that opened it. Bloodborne's animations of a character are in one binder with its behaviors.
    pub(super) editors: BTreeSet<&'static str>,
    /// The document that is unsaved when files were added, removed, renamed or compressed in another way.
    pub id: DocId,
    pub(super) entries: Arc<Vec<BinderEntry>>,
    /// How many steps keep a file out of the list: those that deleted it, and that which added it when that is undone.
    pub(super) hidden: HashMap<u32, u32>,
    /// Where the contents of the files are, also of files that were deleted.
    pub(super) stored: HashMap<u32, Stored>,
    /// Only files touched by list actions need baselines independent of an open document.
    pub(super) list_seen: HashMap<u32, Revision>,
    pub(super) open: BTreeMap<u32, OpenFile>,
    pub(super) version: u64,
    /// How often it was written, which a save counts before others can read the file again.
    pub(super) writes: Arc<AtomicU64>,
    /// How many of these the list knows of. When they differ, `stored` isn't right.
    pub(super) known_writes: u64,
    pub(super) originals: HashMap<u32, Original>,
}

/// A file in a binder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinderEntry {
    /// An id of the project. A file keeps it when it is renamed, and when its deletion is undone.
    pub uid: u32,
    /// As in the binder, mostly with a folder: `N:\GR\data\...\c0000.hkx`.
    pub name: Arc<str>,
    /// That of the binder.
    pub id: i32,
    pub(super) flags: FileFlags,
    pub(super) binder_compression: DcxType,
    /// How the content is to be compressed. `None` for the way it is.
    pub(super) compression: Option<DcxType>,
}

/// Where the content of a file is.
#[derive(Debug, Clone)]
pub(super) enum Stored {
    /// In the binder on the disk, under this name. There can be several with it.
    Disk { name: Arc<str>, nth: usize },
    /// Added, or deleted and that was saved. It may not be compressed yet, although it has to be.
    Memory(Arc<[u8]>),
}

/// The list can be refreshed while a document and its undo history stay open.
/// Only opening or successfully saving that document changes its disk baseline.
#[derive(Clone, Copy, Debug)]
pub(super) struct OpenFile {
    pub doc: DocId,
    /// A newly added file has no on-disk version before its first save.
    pub seen: Option<Revision>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Revision {
    digest: [u8; 32],
    /// The ID when opened or saved, independent of a later list refresh.
    member_id: i32,
    /// An identical new occurrence could have displaced the selected one.
    copies: usize,
    /// When this entire project override disappears, the game is a template for restoring it.
    from_project: bool,
}

impl Revision {
    pub fn of(member: &BinderFile, copies: usize, from_project: bool) -> Self {
        Self { digest: Sha256::digest(&member.bytes).into(), member_id: member.id, copies, from_project }
    }

    pub fn matches(self, member: &BinderFile, copies: usize, game_only: bool, recovering: bool) -> bool {
        if self.copies != copies {
            return false;
        }
        if self.digest[..] == Sha256::digest(&member.bytes)[..] {
            return true;
        }
        if recovering {
            // Recovery writes into a separate folder. A changed graph can be
            // replaced there only under its unique original name and ID.
            copies == 1 && self.member_id == member.id
        } else {
            self.from_project && game_only
        }
    }
}

/// The game's copy of an open file.
#[derive(Debug)]
pub(crate) struct Original {
    /// `None` when the game doesn't have the file, and an error when it can't be read.
    pub document: Result<Option<Arc<HavokDocument>>>,
    /// The last comparison, for the state of the document with this number.
    pub comparison: Mutex<Option<(u64, Arc<Comparison>)>>,
    pub behavior: Arc<GameBehavior>,
}

impl Original {
    pub(super) fn new(document: Result<Option<Arc<HavokDocument>>>) -> Self {
        Self { document, comparison: Mutex::default(), behavior: Arc::default() }
    }
}

/// The files of a container as entries, without ids of the project.
pub(super) fn read_entries(container: &Container) -> Vec<(BinderEntry, Stored)> {
    entries_of(container.files())
}

pub(super) fn entries_of(files: &[BinderFile]) -> Vec<(BinderEntry, Stored)> {
    let mut seen: HashMap<Arc<str>, usize> = HashMap::new();
    let entry = |file: &BinderFile| {
        let name: Arc<str> = file.name.as_deref().unwrap_or_default().into();
        let count = seen.entry(name.clone()).or_default();
        let stored = Stored::Disk { name: name.clone(), nth: *count };
        *count += 1;
        let entry = BinderEntry {
            uid: 0,
            name,
            id: file.id,
            flags: file.flags,
            binder_compression: file.compression_type,
            compression: None,
        };
        (entry, stored)
    };
    files.iter().map(entry).collect()
}

/// Where the files of a container are in it, by name. Several can have the same one.
pub(super) fn places(container: &Container) -> HashMap<&str, Vec<usize>> {
    let mut places: HashMap<&str, Vec<usize>> = HashMap::with_capacity(container.files().len());
    for (index, file) in container.files().iter().enumerate() {
        places.entry(file.name.as_deref().unwrap_or_default()).or_default().push(index);
    }
    places
}

impl BinderEntry {
    pub fn is_compressed(&self) -> bool {
        is_dcx_name(&self.name)
    }
}

impl HavokBinder {
    /// Whether an editor has opened it, and so lists and saves what is unsaved in it.
    pub fn is_in(&self, editor: &str) -> bool {
        self.editors.contains(editor)
    }

    /// The files that a category lists, in the order of the binder. Of several with the same name it is the first.
    pub fn files(&self, category: Category) -> impl Iterator<Item = &BinderEntry> {
        let mut seen = HashSet::new();
        let listed = move |entry: &&BinderEntry| {
            category.lists(self.path.as_str(), &entry.name) && seen.insert(entry.name.clone())
        };
        self.entries.iter().filter(listed)
    }

    /// Also those that no category lists.
    pub fn all_files(&self) -> impl Iterator<Item = &BinderEntry> {
        self.entries.iter()
    }

    pub fn file(&self, file: u32) -> Option<&BinderEntry> {
        self.entries.iter().find(|entry| entry.uid == file)
    }

    /// The first file with this name.
    pub fn find(&self, name: &str) -> Option<&BinderEntry> {
        self.entries.iter().find(|entry| &*entry.name == name)
    }

    /// The document of a file, if it is open.
    pub fn doc(&self, file: u32) -> Option<DocId> {
        self.open.get(&file).map(|file| file.doc)
    }

    /// Goes up when the list of files changes.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Demon's Souls and Dark Souls: a file of its own instead of a binder.
    pub fn is_loose(&self) -> bool {
        is_loose(&self.path)
    }

    /// The list and the binder on the disk as of now. `None` while a save has written the binder and the list doesn't know yet.
    pub(super) fn state(&self) -> Option<(DocId, u64, u64)> {
        let writes = self.writes.load(SeqCst);
        (writes == self.known_writes).then_some((self.id, self.version, writes))
    }

    /// The game's copy of a file. `None` before [`load_original`](super::load_original).
    pub(crate) fn original(&self, file: u32) -> Option<&Original> {
        self.originals.get(&file)
    }

    /// What the list has now of each file that is in the binder on the disk, by the name there. `None` for one that was deleted.
    pub(crate) fn saved_files(&self) -> impl Iterator<Item = (&Arc<str>, Option<&BinderEntry>)> {
        self.stored.iter().filter_map(|(uid, stored)| match stored {
            Stored::Disk { name, nth: 0 } => Some((name, self.file(*uid))),
            _ => None,
        })
    }

    pub(super) fn existing(&self, file: u32) -> Result<&BinderEntry> {
        self.file(file).ok_or_else(gone)
    }

    /// `/chr/c0000.behbnd.dcx : N:\...\c0000.hkx`, as in the list of unsaved files.
    pub(super) fn title(&self, entry: &BinderEntry) -> String {
        format!("{} : {}", self.path, entry.name)
    }

    /// The files of the list whose documents are open.
    pub(super) fn open_files(&self) -> impl Iterator<Item = (&BinderEntry, DocId)> {
        self.entries.iter().filter_map(|entry| Some((entry, self.doc(entry.uid)?)))
    }
}

pub(super) fn gone() -> AppError {
    AppError::not_found("The file isn't in the binder any more")
}
