//! The list of the containers, and what is in them.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::Arc;

use sb_containers::BinderFile;
use sb_contract::{AppError, DocId, Part, Result};
use sb_edit::Edit;
use sb_fx::esd::binder::{entry_name, is_esd};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::VfsPath;

use super::comments::{FileComments, Sidecar};
use super::links::{Opener, TalkFiles};
use super::loading::EddNames;
use crate::esd_core::catalog::Catalog;
use crate::esd_core::{Block, EsdModel, ScriptKind};
use sha2::{Digest, Sha256};

/// The ESD files of an open project.
#[derive(Default)]
pub struct EsdBank {
    /// The names of commands and functions. `None` for a game without, whose ids are shown as they are.
    pub catalog: Option<Catalog>,
    /// Also those that were deleted, as long as an undo can bring them back.
    pub(super) containers: HashMap<DocId, Container>,
    /// In the order of the list: by kind, then by name.
    pub(super) listed: Vec<DocId>,
    /// Files of the project that the next save moves into its backup folder. They aren't listed any more.
    pub(super) deleted: Vec<DocId>,
    /// By id, also those that were deleted.
    pub(super) files: HashMap<u32, EsdFile>,
    /// New files are in the format of Demon's Souls.
    pub(super) is_des: bool,
    pub(super) opener: Opener,
    pub(super) talk_files: TalkFiles,
}

impl Part for EsdBank {}

/// A file that holds ESDs: a binder of them, or a loose one.
#[derive(Debug)]
pub struct Container {
    pub doc: DocId,
    pub path: VfsPath,
    /// `m10_00_00_00.talkesdbnd`, or `c0000` for a loose one.
    pub name: String,
    pub kind: ScriptKind,
    pub is_binder: bool,
    pub origin: Origin,
    /// The game has this file too, so that it can't be deleted, only reverted to.
    pub in_game: bool,
    /// The next save moves the project's file into the backup folder, and the game's is used again.
    pub is_reverting: bool,
    pub contents: Contents,
    /// What was read or last saved. Undo only changes the editor's copy.
    pub(super) disk: Option<DiskImage>,
    /// Dark Souls II: the file with the names of the machines and states.
    pub edd: Option<VfsPath>,
    pub(super) comments: Sidecar,
}

/// A save replaces the scripts. A deletion or a revert moves the whole file.
#[derive(Clone, Copy, Debug)]
pub(super) struct DiskImage {
    pub whole: Scripts,
    pub members: Option<BinderImage>,
}

impl DiskImage {
    pub fn new(bytes: &[u8], members: Option<BinderImage>) -> Self {
        Self { whole: Scripts::file(bytes), members }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BinderImage {
    contents: Scripts,
    /// Only an unambiguous script list can accept different bytes in a
    /// recovery copy. Live saves always require the full contents to match.
    names_and_ids: Option<Scripts>,
}

impl BinderImage {
    pub fn matches(self, current: Self, recovering: bool) -> bool {
        self == current || recovering && self.names_and_ids.is_some() && self.names_and_ids == current.names_and_ids
    }
}

/// The binder rebuild replaces the entire set of ESDs, including removals.
/// Other entries and the binder header come from the latest file on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Scripts([u8; 32]);

impl Scripts {
    pub(super) fn file(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    pub(super) fn binder(files: &[BinderFile]) -> BinderImage {
        let mut digest = Sha256::new();
        let mut identity = Sha256::new();
        let mut names = HashSet::new();
        let mut unique = true;
        for file in files.iter().filter(|file| is_esd(file)) {
            let name = file.name.as_deref().unwrap_or_default();
            unique &= names.insert(to_lower_invariant(entry_name(file)));
            identity.update(file.id.to_le_bytes());
            identity.update((name.len() as u64).to_le_bytes());
            identity.update(name.as_bytes());
            digest.update(file.id.to_le_bytes());
            for field in [name.as_bytes(), file.bytes.as_slice()] {
                digest.update((field.len() as u64).to_le_bytes());
                digest.update(field);
            }
        }
        BinderImage {
            contents: Self(digest.finalize().into()),
            names_and_ids: unique.then(|| Self(identity.finalize().into())),
        }
    }
}

/// Where a container comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Game,
    /// The project has its own copy.
    Project,
    /// Made here and not saved yet. A binder has the one whose header and other files it gets.
    New(Option<Template>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub path: VfsPath,
    /// Its stem, and that of the new binder. A folder in the binder that is named after the stem is renamed.
    pub stem: String,
    pub new_stem: String,
}

#[derive(Debug, Default)]
pub enum Contents {
    #[default]
    NotRead,
    /// It isn't tried again.
    Failed(AppError),
    /// The ids of its files, in the order of the binder.
    Read(Vec<u32>),
}

/// One ESD: a binder entry, or a loose file.
#[derive(Debug)]
pub struct EsdFile {
    pub id: u32,
    pub container: DocId,
    /// `t100000`
    pub name: String,
    /// `t100000.esd`, or `None` for a loose file.
    pub entry_name: Option<String>,
    /// The error for the user when it couldn't be read. Such a file keeps its bytes when its binder is saved.
    pub content: Result<Arc<EsdModel>>,
    /// Only a binder entry that couldn't be decoded. Undo may need to put
    /// it back after a save removed it or changed what its name refers to.
    pub(super) unreadable: Option<Arc<[u8]>>,
    /// The document covers the whole binder. Recovery also needs to distinguish
    /// changed entries from their untouched siblings, including after undo.
    pub(super) revision: u64,
    pub(super) saved: Option<u64>,
    /// It is saved in the format of Demon's Souls.
    pub is_dlse: bool,
    pub(super) names: EddNames,
    pub(super) comments: FileComments,
}

/// The two versions of a script on either side of an undoable change.
#[derive(Default)]
pub(super) struct ScriptChange {
    from: u64,
    to: u64,
}

impl ScriptChange {
    pub fn swap(&mut self, file: &mut EsdFile) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        // The first use and an undo across intervening edits in a different
        // view both produce a new version. Only a matching undo can restore one.
        if self.from == self.to || self.from != file.revision {
            self.to = NEXT.fetch_add(1, AtomicOrdering::Relaxed);
        }
        self.from = self.to;
        std::mem::swap(&mut self.to, &mut file.revision);
    }
}

impl EsdFile {
    pub(super) fn new(id: u32, container: DocId, name: &str, is_binder: bool, model: EsdModel, is_des: bool) -> Self {
        Self {
            id,
            container,
            name: name.to_owned(),
            entry_name: is_binder.then(|| format!("{name}.esd")),
            is_dlse: is_des,
            content: Ok(Arc::new(model)),
            unreadable: None,
            revision: 0,
            saved: None,
            names: EddNames::default(),
            comments: FileComments::default(),
        }
    }

    pub fn model(&self) -> Option<&EsdModel> {
        self.content.as_deref().ok()
    }

    /// The user's comment on a state, condition or command.
    pub fn comment(&self, block: u32) -> Option<&str> {
        self.comments.texts.get(&block).map(String::as_str)
    }

    /// The name that Dark Souls II ships for a state.
    pub fn state_name(&self, machine: i64, state: i64) -> Option<&str> {
        self.names.states.get(&(machine, state)).map(String::as_str)
    }
}

impl Container {
    /// The name without what follows the first dot: `m10_00_00_00`.
    pub fn stem(&self) -> &str {
        self.name.split('.').next().unwrap_or_default()
    }

    pub fn is_new(&self) -> bool {
        matches!(self.origin, Origin::New(_))
    }

    /// The ids of its files. None before it is read.
    pub fn files(&self) -> &[u32] {
        match &self.contents {
            Contents::Read(files) => files,
            _ => &[],
        }
    }

    pub fn is_read(&self) -> bool {
        matches!(self.contents, Contents::Read(_))
    }

    /// Equal names stay in the order in which they were found.
    pub(super) fn order(&self, other: &Self) -> Ordering {
        (self.kind.cmp(&other.kind)).then_with(|| compare_names(&self.name, &other.name)).then(self.doc.cmp(&other.doc))
    }
}

/// As `StringComparer.OrdinalIgnoreCase`: by the capital letters, so that `_` comes after all letters.
fn compare_names(a: &str, b: &str) -> Ordering {
    let key = |name: &str| {
        let upper = |c: char| {
            let mut upper = c.to_uppercase();
            upper.next().filter(|_| upper.next().is_none()).unwrap_or(c)
        };
        name.chars().map(upper).collect::<String>().encode_utf16().collect::<Vec<_>>()
    };
    key(a).cmp(&key(b))
}

/// What the ESDs of a file script, which only its path tells.
pub fn kind_of(path: &VfsPath) -> ScriptKind {
    let path = path.key();
    if path.contains("talkesdbnd") || path.starts_with("/script/talk/") {
        ScriptKind::Talk
    } else if path.contains("menuesdbnd") || path.starts_with("/menu/") {
        ScriptKind::Menu
    } else if path.contains("/chr/") || path.contains("chresdbnd") {
        ScriptKind::Chr
    } else if path.contains("/ezstate/") {
        match path.rsplit('/').next().unwrap_or_default() {
            name if name.starts_with("ai") => ScriptKind::AI,
            name if name.starts_with("event") => ScriptKind::Event,
            name if name.starts_with("talk") => ScriptKind::Talk,
            _ => ScriptKind::Other,
        }
    } else {
        ScriptKind::Other
    }
}

pub(super) fn is_same_name(a: &str, b: &str) -> bool {
    to_lower_invariant(a) == to_lower_invariant(b)
}

pub(super) fn no_container() -> AppError {
    AppError::not_found("The file isn't in the list any more")
}

pub(super) fn no_block() -> AppError {
    AppError::not_found("The block isn't there any more")
}

pub(super) fn no_file() -> AppError {
    AppError::not_found("The ESD isn't open any more")
}

impl EsdBank {
    /// In the order of the list.
    pub fn containers(&self) -> impl Iterator<Item = &Container> {
        self.listed.iter().filter_map(|doc| self.containers.get(doc))
    }

    /// Fails when it isn't in the list any more.
    pub fn container(&self, doc: DocId) -> Result<&Container> {
        self.containers.get(&doc).filter(|_| self.listed.contains(&doc)).ok_or_else(no_container)
    }

    /// The first with this name, in any case.
    pub fn find(&self, name: &str) -> Option<&Container> {
        self.containers().find(|container| is_same_name(&container.name, name))
    }

    pub fn file(&self, id: u32) -> Option<&EsdFile> {
        self.files.get(&id)
    }

    /// The files of a container that was read.
    pub fn files_of<'a>(&'a self, container: &'a Container) -> impl Iterator<Item = &'a EsdFile> {
        container.files().iter().filter_map(|id| self.files.get(id))
    }

    /// The file that a state, condition or command is or was in.
    pub fn find_block(&self, uid: u32) -> Option<(&EsdFile, Block)> {
        self.files.values().find_map(|file| Some((file, file.model()?.find(uid)?)))
    }

    /// The model of a file that is open.
    pub fn model(&self, file: u32) -> Result<&Arc<EsdModel>> {
        self.files.get(&file).ok_or_else(no_file)?.content.as_ref().map_err(Clone::clone)
    }

    /// Puts a container into the list, where its name belongs.
    pub(super) fn list(&mut self, doc: DocId) {
        let Some(container) = self.containers.get(&doc) else { return };
        let is_before = |other: &DocId| self.containers.get(other).is_some_and(|other| other.order(container).is_lt());
        let place = self.listed.partition_point(is_before);
        self.listed.insert(place, doc);
    }

    /// Forgets a container with its files, for good.
    pub(super) fn drop_container(&mut self, doc: DocId) {
        self.containers.remove(&doc);
        self.listed.retain(|listed| *listed != doc);
        self.deleted.retain(|deleted| *deleted != doc);
        self.files.retain(|_, file| file.container != doc);
    }

    /// Whether a new file can have this path as far as the list tells: a file that the next save deletes has it still.
    pub(super) fn is_free(&self, path: &VfsPath) -> bool {
        let mut taken = self.listed.iter().chain(&self.deleted).filter_map(|doc| self.containers.get(doc));
        !taken.any(|container| container.path == *path)
    }

    /// A listed container can still need a save after its scripts were written.
    pub(crate) fn is_unsaved(&self, project: &impl Edit, container: &Container) -> bool {
        container.is_reverting || project.documents().is_unsaved(container.doc) || self.pending_comments(container)
    }
}

/// Everything that is unsaved: the containers of the list, then the deleted ones.
pub(super) fn unsaved<'a>(project: &'a impl Edit, bank: &'a EsdBank) -> impl Iterator<Item = &'a Container> {
    let deleted = bank.deleted.iter().filter_map(|doc| bank.containers.get(doc));
    bank.containers().filter(|container| bank.is_unsaved(project, container)).chain(deleted)
}
