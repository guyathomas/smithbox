//! The texts of the project and of the game: loading, saving, comparing, finding, editing. Package `script-text-core`
//! (tauri/docs/packages/script-text-core.md).
//!
//! [`TextBanks`] is a part of the project. A [`Container`] is a file with FMGs, for one language; an FMG ([`FmgDoc`]) is a
//! list of texts by ID, and a document. Reading needs only a shared lock. Whoever changes a text does so in an action, with
//! [`TextBanks::edit`] or the actions of this module, and names the FMG's `id` in the `Changes` of the action.
//!
//! Each entry has an id of the project (tauri/docs/architecture/backend.md §4.6), called `entry` here. It stays the same
//! when others are added or the entry's ID in the game changes, and comes back when a deletion is undone.
//!
//! Only the texts of the primary language are read with the editor. A container of another one has no FMGs until it is read,
//! which a task does soon afterwards; who can't wait calls [`read_containers`].

mod actions;
mod assets;
mod commands;
mod containers;
mod diff;
mod doc;
mod groups;
mod loading;
mod lookup;
mod names;
mod reading;
mod saving;
mod search;
mod stored;
#[rustfmt::skip]
mod tables;

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::DcxType;
use sb_contract::{AppError, DocId, Part, Project, Registry, Result};
use sb_edit::IdBlocks;
use sb_project::project_model::FileEntry;
use sb_project::vfs::{FileSystem, ProjectFiles, Text, VfsPath};
use sb_scripts::fmg::Entry;
use sb_settings::localization::Argument;
use sb_settings::{Localization, TextContainerCategory};

pub use actions::{AddEntries, DeleteEntries, NewEntry, SetIds, SetTexts, SortEntries};
pub use assets::{
    ContainerDescriptor, EntryGroup, FmgDescriptor, FmgDescriptors, GroupSlot, IncrementalTemplate, LanguageDescriptor,
    TextAssets, MAX_SLOTS,
};
pub(crate) use commands::{container_info, fmg_info};
pub use commands::{
    AddArgs, AddedEntry, DeleteArgs, DeletedEntries, DeletedEntry, DuplicateArgs, EntryCopy, EntryWindow, FindText,
    FmgInfo, Found, OfContainer, OfContainers, OfEntry, OfFmg, SetIdArgs, SetTextArgs, TextChange, TextContainer,
    TextContainerInfo, TextContainers, TextEntries, TextEntry, TextEntryDetails, TextSlot,
};
pub use containers::{
    display_name, export_file_name, export_folder, folder_of, is_obsolete, is_unused, language_key, language_name,
    language_named, language_of, languages_of, primary_language, primary_language_of, stored_text_folder, TextFolder,
};
pub(crate) use diff::is_compared;
pub use diff::FmgDiff;
pub use doc::{DocEdit, FmgDoc};
pub(crate) use groups::{allows_duplicates, group_fmgs, slots_of};
pub use groups::{check_id, duplicates, group_of, with_groups, GroupMember};
pub(crate) use loading::add_other;
pub use loading::{load, load_other, preload, unload, TextEditor};
pub use lookup::{find_text, fmgs_of_role, reference_container, reference_of, texts_of_role, FoundText, Reference};
pub use names::{FmgGroup, GamePart, Kind, Name, Naming};
pub use reading::read_containers;
pub use saving::{pending_files, save_containers};
pub use search::{searched, searched_id, Hit, Search, SearchIn, SearchMatch};
pub use stored::{
    read_stored, write_stored, StoredEntry, StoredFmg, StoredFmgContainer, StoredFmgWrapper, TextExportEntry,
    TextExportList,
};

use diff::DiffCache;
use lookup::Roles;

pub fn register(r: &mut Registry) {
    r.editor(Arc::new(TextEditor));
    r.service::<dyn sb_contract::services::TextLookup>(Arc::new(lookup::Lookup));
    commands::register(r);
}

/// The texts of an open project, of its game, and of projects it is compared with.
#[derive(Debug, Default)]
pub struct TextBanks {
    pub primary: TextBank,
    pub vanilla: TextBank,
    /// By the names they were loaded with.
    pub others: Vec<TextBank>,
    /// The FMG of each entry, by blocks of ids.
    blocks: IdBlocks<DocId>,
    /// Entries of the project that an action took out. Kept until the texts are closed, as an undo in any view can bring one
    /// back, or change it before.
    removed: HashMap<u32, Entry>,
    places: HashMap<DocId, Place>,
    /// Goes up when a container is read or closed.
    reads: u64,
    diffs: DiffCache,
    roles: Roles,
}

impl Part for TextBanks {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    Primary,
    Vanilla,
    Other(usize),
}

#[derive(Debug, Clone, Copy)]
struct Place {
    which: Which,
    container: usize,
    fmg: usize,
}

/// The texts of one project or game.
#[derive(Default)]
pub struct TextBank {
    name: String,
    containers: Vec<Container>,
    origin: Option<Origin>,
}

/// Where the containers of a bank are read.
#[derive(Clone)]
struct Origin {
    files: ProjectFiles,
    is_vanilla: bool,
}

impl Origin {
    fn fs(&self) -> &dyn FileSystem {
        match self.is_vanilla {
            true => self.files.vanilla(),
            false => self.files.fs(),
        }
    }
}

/// A file with FMGs: a binder, or in Dark Souls II one FMG.
#[derive(Debug, Clone)]
pub struct Container {
    /// One of the project's ids.
    pub id: u32,
    /// Its path, and its name without the extensions: `item_dlc02`.
    pub file: FileEntry,
    pub language: TextContainerCategory,
    /// Dark Souls II.
    pub folder: Option<TextFolder>,
    /// It isn't in a binder.
    is_loose: bool,
    compression: DcxType,
    fmgs: Option<Vec<FmgDoc>>,
    problem: Option<AppError>,
    /// Held by whoever reads it.
    reading: Arc<Mutex<()>>,
}

impl Container {
    /// In the order of the file. Empty as long as it isn't read, which [`is_read`](Self::is_read) tells.
    pub fn fmgs(&self) -> &[FmgDoc] {
        self.fmgs.as_deref().unwrap_or_default()
    }

    pub fn is_read(&self) -> bool {
        self.fmgs.is_some()
    }

    /// Whether it is one FMG, which isn't in a binder.
    pub fn is_loose(&self) -> bool {
        self.is_loose
    }

    /// That of its file.
    pub fn compression(&self) -> &DcxType {
        &self.compression
    }

    /// Why it couldn't be read the last time.
    pub fn problem(&self) -> Option<&AppError> {
        self.problem.as_ref()
    }

    /// The first FMG with an ID, which is the only one in every file of the games.
    pub fn fmg(&self, id: i32) -> Option<&FmgDoc> {
        self.fmgs().iter().find(|fmg| fmg.fmg_id == id)
    }

    /// Whether both are the same file of the game, in another language or another project.
    fn is_twin(&self, other: &Self, language: TextContainerCategory) -> bool {
        other.language == language && other.folder == self.folder && other.file.name == self.file.name
    }
}

impl TextBank {
    pub fn name(&self) -> &str {
        &self.name
    }

    /// In the order of the list: by language, then by name.
    pub fn containers(&self) -> &[Container] {
        &self.containers
    }

    pub fn container(&self, id: u32) -> Option<&Container> {
        self.containers.iter().find(|container| container.id == id)
    }

    pub fn at(&self, path: &VfsPath) -> Option<&Container> {
        self.containers.iter().find(|container| container.file.path == *path)
    }

    pub fn of_language(&self, language: TextContainerCategory) -> impl Iterator<Item = &Container> {
        self.containers.iter().filter(move |container| container.language == language)
    }

    /// The container of this bank with the name of another one, in the same or another language: the game's copy of one of the
    /// project, or its French version.
    pub fn twin(&self, of: &Container, language: TextContainerCategory) -> Option<&Container> {
        let is_same_file = |other: &&Container| language == of.language && other.file.path == of.file.path;
        let by_path = self.containers.iter().find(is_same_file);
        by_path.or_else(|| self.containers.iter().find(|other| of.is_twin(other, language)))
    }

    /// All FMGs that were read.
    pub fn docs(&self) -> impl Iterator<Item = &FmgDoc> {
        self.containers.iter().flat_map(Container::fmgs)
    }
}

impl std::fmt::Debug for TextBank {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextBank").field("name", &self.name).field("containers", &self.containers).finish()
    }
}

impl TextBanks {
    fn bank(&self, which: Which) -> Option<&TextBank> {
        match which {
            Which::Primary => Some(&self.primary),
            Which::Vanilla => Some(&self.vanilla),
            Which::Other(index) => self.others.get(index),
        }
    }

    fn bank_mut(&mut self, which: Which) -> Option<&mut TextBank> {
        match which {
            Which::Primary => Some(&mut self.primary),
            Which::Vanilla => Some(&mut self.vanilla),
            Which::Other(index) => self.others.get_mut(index),
        }
    }

    /// A container of any bank, with the bank and its place there.
    fn place_of(&self, container: u32) -> Option<(Which, usize)> {
        let others = (0..self.others.len()).map(Which::Other);
        [Which::Primary, Which::Vanilla].into_iter().chain(others).find_map(|which| {
            let containers = &self.bank(which)?.containers;
            containers.iter().position(|other| other.id == container).map(|index| (which, index))
        })
    }

    /// An FMG of any bank.
    pub fn doc(&self, doc: DocId) -> Option<&FmgDoc> {
        let place = self.places.get(&doc)?;
        self.bank(place.which)?.containers.get(place.container)?.fmgs.as_ref()?.get(place.fmg)
    }

    /// The container that an FMG is in.
    pub fn container_of(&self, doc: DocId) -> Option<&Container> {
        let place = self.places.get(&doc)?;
        self.bank(place.which)?.containers.get(place.container)
    }

    /// The FMG that an entry is in, of any bank, and its index there. `None` when it was deleted.
    pub fn find(&self, entry: u32) -> Option<(&FmgDoc, usize)> {
        let doc = self.doc(*self.blocks.get(entry)?)?;
        Some((doc, doc.index(entry)?))
    }

    /// The FMG that an entry is or was in.
    pub fn doc_of(&self, entry: u32) -> Option<DocId> {
        self.blocks.get(entry).copied()
    }

    /// To change an FMG of the project. Only actions call it.
    pub fn edit(&mut self, doc: DocId) -> Result<DocEdit<'_>> {
        let place = *self.places.get(&doc).ok_or_else(gone)?;
        if place.which != Which::Primary {
            return Err(AppError::invalid("Only texts of the project can be edited"));
        }
        let fmgs = self.primary.containers.get_mut(place.container).and_then(|container| container.fmgs.as_mut());
        let doc = fmgs.and_then(|fmgs| fmgs.get_mut(place.fmg)).ok_or_else(gone)?;
        Ok(DocEdit { doc, blocks: &mut self.blocks, removed: &mut self.removed })
    }

    /// Makes the FMGs of a container that was read findable by their ids.
    fn add_places(&mut self, which: Which, container: usize) {
        self.reads += 1;
        let bank = match which {
            Which::Primary => &self.primary,
            Which::Vanilla => &self.vanilla,
            Which::Other(index) => &self.others[index],
        };
        for (fmg, doc) in bank.containers[container].fmgs().iter().enumerate() {
            self.places.insert(doc.id, Place { which, container, fmg });
            if let Some(first) = doc.uids().first() {
                self.blocks.insert(*first..first + doc.uids().len() as u32, doc.id);
            }
        }
    }

    /// Closes the texts of another project.
    pub fn remove_other(&mut self, name: &str) {
        let Some(index) = self.others.iter().position(|bank| bank.name == name) else { return };
        self.others.remove(index);
        self.reads += 1;
        self.places.retain(|_, place| match &mut place.which {
            Which::Other(other) if *other == index => false,
            Which::Other(other) => {
                *other -= usize::from(*other > index);
                true
            }
            _ => true,
        });
        let places = &self.places;
        self.blocks.retain(|doc| places.contains_key(doc));
        self.diffs.retain(|doc| places.contains_key(doc));
    }
}

fn gone() -> AppError {
    AppError::not_found("The text file isn't open any more")
}

fn no_entry() -> AppError {
    AppError::not_found("The text entry isn't there any more")
}

/// The localized text of a key.
fn words(project: &Project) -> Arc<Localization> {
    project.shared.get::<Localization>()
}

/// The texts in the user's language, for what runs outside of a lock.
fn text_of(localization: Arc<Localization>) -> Text {
    Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        localization.format(key, &arguments)
    })
}
