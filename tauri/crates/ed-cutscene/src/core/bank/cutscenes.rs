//! The list of the cutscenes.

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{AppError, DocId, Part, Result};
use sb_edit::Edit;
use sb_project::vfs::VfsPath;

use crate::core::meta::Meta;
use crate::core::Content;

/// The cutscenes of an open project.
#[derive(Default)]
pub struct CutsceneBank {
    pub meta: Arc<Meta>,
    /// Also those that were deleted, as long as an undo can bring them back.
    pub(super) cutscenes: HashMap<DocId, Cutscene>,
    /// By name.
    pub(super) listed: Vec<DocId>,
    /// Those whose file the next save moves into the project's backup folder. They aren't listed any more.
    pub(super) deleted: Vec<DocId>,
}

impl Part for CutsceneBank {}

#[derive(Debug)]
pub struct Cutscene {
    pub doc: DocId,
    pub path: VfsPath,
    /// What scripts play it as: `s10_00_0020`.
    pub name: String,
    pub origin: Origin,
    /// The game has a file here too, so that it can't be deleted, only reverted to.
    pub in_game: bool,
    /// The next save moves the project's file into the backup folder, and the game's is used again. Can't be edited.
    pub is_reverting: bool,
    pub contents: Contents,
    /// The content as it was read, to tell whether it was edited.
    pub(super) as_read: Option<Arc<Content>>,
    /// The binder members and camera file last seen by the editor.
    pub(super) stored: Option<Arc<super::binder::Stored>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Game,
    /// The project has its own copy.
    Project,
    /// Made here and not saved yet. This is the binder it gets its header and what isn't of the editor from.
    New(Arc<Vec<u8>>),
}

#[derive(Debug, Clone, Default)]
pub enum Contents {
    #[default]
    NotRead,
    /// It isn't tried again.
    Failed(AppError),
    Read(Arc<Content>),
}

impl Cutscene {
    pub fn is_new(&self) -> bool {
        matches!(self.origin, Origin::New(_))
    }

    /// Whether it is as in the game's file. Its document can be unsaved then, after a rename for one, but there is nothing to
    /// write.
    pub(super) fn is_as_in_game(&self) -> bool {
        let is_as_read = |now| self.as_read.as_ref().is_some_and(|read| Arc::ptr_eq(read, now) || read == now);
        self.origin == Origin::Game && self.content().is_none_or(is_as_read)
    }

    /// `None` before it is read.
    pub fn content(&self) -> Option<&Arc<Content>> {
        match &self.contents {
            Contents::Read(content) => Some(content),
            _ => None,
        }
    }

    /// The path that one of another name would have beside this one.
    pub(super) fn path_for(&self, name: &str) -> Result<VfsPath> {
        let file = self.path.file_name();
        let extension = file.find('.').map_or("", |dot| &file[dot..]);
        self.path.parent().join(&format!("{name}{extension}"))
    }
}

/// As `StringComparer.OrdinalIgnoreCase`: by the capital letters.
pub(super) fn sort_key(name: &str) -> String {
    name.to_ascii_uppercase()
}

pub(super) fn no_cutscene() -> AppError {
    AppError::not_found("The cutscene isn't in the list any more")
}

impl CutsceneBank {
    /// In the order of the list.
    pub fn cutscenes(&self) -> impl Iterator<Item = &Cutscene> {
        self.listed.iter().filter_map(|doc| self.cutscenes.get(doc))
    }

    /// Fails when it isn't in the list any more.
    pub fn cutscene(&self, doc: DocId) -> Result<&Cutscene> {
        self.cutscenes.get(&doc).filter(|_| self.listed.contains(&doc)).ok_or_else(no_cutscene)
    }

    /// By name, in any case.
    pub fn find(&self, name: &str) -> Option<&Cutscene> {
        self.cutscenes().find(|cutscene| cutscene.name.eq_ignore_ascii_case(name))
    }

    /// Fails for one that isn't read, with the reason when it can't be.
    pub fn content(&self, doc: DocId) -> Result<&Arc<Content>> {
        match &self.cutscene(doc)?.contents {
            Contents::Read(content) => Ok(content),
            Contents::Failed(error) => Err(error.clone()),
            Contents::NotRead => Err(AppError::not_found("The cutscene isn't open")),
        }
    }

    /// Puts a cutscene into the list, where its name belongs.
    pub(super) fn list(&mut self, doc: DocId) {
        let Some(cutscene) = self.cutscenes.get(&doc).filter(|_| !self.listed.contains(&doc)) else { return };
        let key = sort_key(&cutscene.name);
        let is_before = |other: &DocId| self.cutscenes.get(other).is_some_and(|other| sort_key(&other.name) <= key);
        let place = self.listed.partition_point(is_before);
        self.listed.insert(place, doc);
        self.deleted.retain(|deleted| *deleted != doc);
    }

    /// Takes a cutscene out of the list. The next save deletes its file, if it has one.
    pub(super) fn unlist(&mut self, doc: DocId) {
        let Some(place) = self.listed.iter().position(|listed| *listed == doc) else { return };
        self.listed.remove(place);
        let has_file = self.cutscenes.get(&doc).is_some_and(|cutscene| cutscene.origin == Origin::Project);
        self.deleted.extend(has_file.then_some(doc));
    }

    /// Forgets a cutscene for good.
    pub(super) fn drop_cutscene(&mut self, doc: DocId) {
        self.cutscenes.remove(&doc);
        self.listed.retain(|listed| *listed != doc);
        self.deleted.retain(|deleted| *deleted != doc);
    }

    /// Whether the list, or a file that the next save deletes, has a path.
    pub(super) fn has_path(&self, path: &VfsPath) -> bool {
        let mut taken = self.listed.iter().chain(&self.deleted).filter_map(|doc| self.cutscenes.get(doc));
        taken.any(|cutscene| cutscene.path == *path)
    }
}

/// Everything that is unsaved: the cutscenes of the list, then the deleted ones.
pub(super) fn unsaved<'a>(project: &'a impl Edit, bank: &'a CutsceneBank) -> impl Iterator<Item = &'a Cutscene> {
    let documents = project.documents();
    let is_unsaved =
        |cutscene: &&Cutscene| documents.is_unsaved(cutscene.doc) || cutscene.is_reverting || cutscene.is_new();
    let deleted = bank.deleted.iter().filter_map(|doc| bank.cutscenes.get(doc));
    bank.cutscenes().filter(is_unsaved).chain(deleted)
}
