//! The effects of the project: finding them in the binders, reading, changing and saving them. Package `visual-fx-core`.
//!
//! [`FxBank`] is a part of the project. Opening the project only reads the schema of the game; [`index`] then finds the
//! effects, which takes seconds. Whoever changes an effect does so in an action, with the methods of [`FxBank`] that say so,
//! and names the entry's document in the `Changes` of the action.
//!
//! Each version of an effect is a document of `sb-edit`, and its `DocId` is what everything here goes by. An entry keeps
//! it when the effect is deleted, and has it again when that is undone.

pub mod binders;
mod changes;
mod entry;
mod format;
mod import;
mod indexing;
mod links;
mod loading;
mod resources;
mod saving;
mod staging;
mod text;

use sb_contract::{AppError, DocId, Part, Registry, Result, VanillaStatus};
use sb_core::reference_helpers::Resolver;
use sb_project::project_model::FileEntry;
use sb_project::vfs::Text;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

pub use changes::{close_unused, new_entry, NewEntry};
pub use entry::{BinderRef, FxEntry, KeptRecords, LoadState, RecordState, ResourceList};
pub use format::{EffectSource, GameFormat, Packed};
pub use import::{
    animation_from, extensions, import_resource, model_from, texture_from, ImportError, NewImport, TextureCodec,
};
pub use indexing::{index, index_binder};
pub use loading::{load, load_effect, open_effect, reload, unload, FxEditor};
pub use resources::{IndexedResource, ResourceIndex, ResourceKind, ResourceSample, SampleSource};
pub use saving::{save, unsaved_entries};
pub use staging::PendingResource;

pub(crate) use text::{ends_with as has_extension, general, parse_int, pretty_name};

use format::Content;
use links::EffectResolver;
use resources::{Facts, ResourceFiles, Samples};
use staging::Waiting;

/// The editor's id, also for the keys of its documents.
pub const EDITOR: &str = "fx";

/// There are no commands: those of the list, the tree and the inspector are in their packages.
pub fn register(r: &mut Registry) {
    r.editor(Arc::new(FxEditor));
    r.service::<dyn Resolver>(Arc::new(EffectResolver));
}

/// How far the effects are found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexState {
    /// Nobody asked for them yet, or a task is looking.
    Unread,
    /// There are none, for this reason. [`index`] tries again.
    Failed(AppError),
    Done,
}

/// The effects of an open project, with their textures, models and animations.
pub struct FxBank {
    format: Arc<GameFormat>,
    ignore_asserts: bool,
    text: Text,
    index: IndexState,
    /// The main version of each effect, by its id.
    effects: BTreeMap<i32, DocId>,
    /// All of them, also those that aren't in the bank now: deleted ones, and new ones whose making was undone.
    entries: HashMap<DocId, FxEntry>,
    /// The main versions of deleted effects that are still in a binder, in the order of their deletion.
    deleted: Vec<DocId>,
    textures: ResourceIndex,
    models: ResourceIndex,
    animations: ResourceIndex,
    /// The resource members read while indexing, updated only after their own successful saves.
    resource_files: HashMap<String, ResourceFiles>,
    /// Every binder that could have an effect.
    binders: Vec<FileEntry>,
    table_binders: Vec<FileEntry>,
    /// IDs created in this session without an existing effect. Only the DS2 rows we actually added
    /// belong to them. An existing row may have no effect at all.
    added_records: HashMap<i32, KeptRecords>,
    /// How many saves of effects have begun: see [`saves`](Self::saves).
    saves: AtomicU32,
    pending: Vec<Waiting>,
    samples: Samples,
    facts: OnceLock<Facts>,
    version: u32,
    resource_version: u32,
}

impl Part for FxBank {}

impl FxBank {
    /// An empty one, before the index is made.
    fn new(format: GameFormat, ignore_asserts: bool, text: Text) -> Self {
        Self {
            format: Arc::new(format),
            ignore_asserts,
            text,
            index: IndexState::Unread,
            effects: BTreeMap::new(),
            entries: HashMap::new(),
            deleted: Vec::new(),
            textures: ResourceIndex::default(),
            models: ResourceIndex::default(),
            animations: ResourceIndex::default(),
            resource_files: HashMap::new(),
            binders: Vec::new(),
            table_binders: Vec::new(),
            added_records: HashMap::new(),
            saves: AtomicU32::new(0),
            pending: Vec::new(),
            samples: Samples::default(),
            facts: OnceLock::new(),
            version: 0,
            resource_version: 0,
        }
    }

    /// The format of the game's effects, with its schema.
    pub fn format(&self) -> &Arc<GameFormat> {
        &self.format
    }

    /// Whether [`index`] is done. Until then there are no effects.
    pub fn is_indexed(&self) -> bool {
        self.index == IndexState::Done
    }

    /// How far [`index`] is.
    pub fn index_state(&self) -> &IndexState {
        &self.index
    }

    /// For what needs the effects.
    pub(crate) fn check_indexed(&self) -> Result<()> {
        match &self.index {
            IndexState::Done => Ok(()),
            IndexState::Unread => Err(AppError::not_loaded((self.text)("FX_Data_Not_Indexed", &[]))),
            IndexState::Failed(error) => Err(error.clone()),
        }
    }

    /// Another number once a save began that writes binders. Who reads a binder without holding the project notes this
    /// first, and doesn't keep what it read if the number is another afterwards. A file that is read after the save began
    /// is as the save left it, because it is reserved until then.
    pub(crate) fn saves(&self) -> u32 {
        self.saves.load(Ordering::Relaxed)
    }

    /// The project is only locked for reading when a save begins.
    fn note_save(&self) {
        self.saves.fetch_add(1, Ordering::Relaxed);
    }

    /// Goes up with every change of the entries, their binders and aliases, and of the index.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// Goes up with every change of the textures, models and animations.
    pub fn resource_version(&self) -> u32 {
        self.resource_version
    }

    // ---- Entries ----

    /// The main version of an effect.
    pub fn get(&self, effect_id: i32) -> Option<&FxEntry> {
        self.entries.get(self.effects.get(&effect_id)?)
    }

    /// Any entry, also a deleted one.
    pub fn entry(&self, doc: DocId) -> Result<&FxEntry> {
        self.entries.get(&doc).ok_or_else(|| self.gone())
    }

    /// The main version of every effect, by rising id.
    pub fn effects(&self) -> impl DoubleEndedIterator<Item = &FxEntry> {
        self.effects.values().filter_map(|doc| self.entries.get(doc))
    }

    /// Every version of every effect, by rising id.
    pub fn all(&self) -> impl Iterator<Item = &FxEntry> {
        self.effects().flat_map(|main| self.versions_of(main))
    }

    /// Every version of the id that an entry has, the main one first.
    pub fn versions_of<'a>(&'a self, entry: &'a FxEntry) -> impl Iterator<Item = &'a FxEntry> {
        entry.versions.iter().filter_map(|doc| self.entries.get(doc))
    }

    /// The main versions of the effects that were deleted and that the next save removes from the binders.
    pub fn deleted(&self) -> impl Iterator<Item = &FxEntry> {
        self.deleted.iter().filter_map(|doc| self.entries.get(doc))
    }

    /// Whether an entry is in the bank, and not deleted or taken back.
    pub fn has(&self, doc: DocId) -> bool {
        let Some(entry) = self.entries.get(&doc) else { return false };
        self.effects.get(&entry.effect_id) == entry.versions.first()
    }

    /// Whether an effect has this id, or had it when the project was last saved.
    pub fn is_id_taken(&self, effect_id: i32) -> bool {
        self.effects.contains_key(&effect_id) || self.deleted().any(|entry| entry.effect_id == effect_id)
    }

    /// The first id from this one up that no effect has. None if there is none.
    pub fn free_id(&self, from: i32) -> Option<i32> {
        (from.max(0)..=i32::MAX).find(|id| !self.is_id_taken(*id))
    }

    /// The name that a new effect with this id has in the game, without extension: `f0000030`, `f000620400`. The older
    /// games' effects have different numbers of digits, of which the lowest counts.
    pub fn stem_for(&self, effect_id: i32) -> String {
        if !self.format.is_ffx() {
            return fxr3_stem(effect_id);
        }
        let digits = self.effects().map(|entry| entry.stem.encode_utf16().count().saturating_sub(1));
        let width = digits.filter(|count| *count > 0).min().unwrap_or(9);
        let number = effect_id.to_string();
        format!("f{}{number}", "0".repeat(width.saturating_sub(number.len())))
    }

    /// The versions of an effect together against the game: modified if one of them is, else as the main one.
    pub fn vanilla_of(&self, main: &FxEntry) -> VanillaStatus {
        let is_modified = self.versions_of(main).any(|entry| entry.vanilla == VanillaStatus::Modified);
        if is_modified {
            VanillaStatus::Modified
        } else {
            main.vanilla
        }
    }

    // ---- Reading without a lock ----

    /// An effect as it is now, with what is unsaved.
    pub fn source(&self, doc: DocId) -> Result<EffectSource> {
        let content = self.entry(doc)?.content().ok_or_else(|| self.gone())?;
        Ok(self.source_of(content))
    }

    /// An effect as it was last read or saved. None if it is new.
    pub fn saved_source(&self, doc: DocId) -> Result<Option<EffectSource>> {
        Ok(self.entry(doc)?.packed.clone().map(|packed| self.source_of(Content::Packed(packed))))
    }

    /// The game's own copy of an effect. None if the game has none.
    pub fn vanilla_source(&self, doc: DocId) -> Result<Option<EffectSource>> {
        let entry = self.entry(doc)?;
        let packed = match entry.vanilla {
            VanillaStatus::Modified => entry.vanilla_packed.clone(),
            VanillaStatus::Unchanged => entry.packed.clone(),
            VanillaStatus::Added | VanillaStatus::NoVanilla | VanillaStatus::None => None,
        };
        Ok(packed.map(|packed| self.source_of(Content::Packed(packed))))
    }

    /// Every version of every effect as it is now, to look through all of them once without a lock. Read one at a time
    /// and dropped again they take little memory.
    pub fn sources(&self) -> Vec<(DocId, EffectSource)> {
        let sources = self.all().filter_map(|entry| Some((entry.id, self.source_of(entry.content()?))));
        sources.collect()
    }

    fn source_of(&self, content: Content) -> EffectSource {
        EffectSource { content, format: self.format.clone(), ignore_asserts: self.ignore_asserts }
    }

    // ---- Tables ----

    /// The binders with tables that have a record for each effect: only in Dark Souls II.
    pub fn table_binders(&self) -> &[FileEntry] {
        &self.table_binders
    }

    // ---- Changes ----

    fn entry_mut(&mut self, doc: DocId) -> Result<&mut FxEntry> {
        let text = &self.text;
        self.entries.get_mut(&doc).ok_or_else(|| gone(text))
    }

    /// The entries changed.
    fn touch(&mut self) {
        self.version += 1;
        self.facts = OnceLock::new();
    }

    fn touch_resources(&mut self) {
        self.resource_version += 1;
        self.facts = OnceLock::new();
    }

    fn gone(&self) -> AppError {
        gone(&self.text)
    }
}

fn gone(text: &Text) -> AppError {
    AppError::not_found(text("FX_Data_Effect_Gone", &[]))
}

/// `D9` of .NET: the sign isn't one of the nine digits.
fn fxr3_stem(effect_id: i32) -> String {
    let sign = if effect_id < 0 { "-" } else { "" };
    format!("f{sign}{:09}", effect_id.unsigned_abs())
}
