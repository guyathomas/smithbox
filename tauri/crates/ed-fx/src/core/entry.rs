use super::binders::TableRecords;
use super::format::{Content, Packed};
use super::text;
use sb_containers::BinderFile;
use sb_contract::{AppError, DocId, VanillaStatus};
use sb_fxmodel::fx_model::FxEffect;
use sb_project::project_model::FileEntry;
use sb_project::vfs::VfsPath;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Where an effect or resource is: a binder and the name of the file in it.
#[derive(Debug, Clone)]
pub struct BinderRef {
    pub binder: FileEntry,
    pub name: Arc<str>,
}

impl BinderRef {
    pub fn new(binder: FileEntry, name: &str) -> Self {
        Self { binder, name: name.into() }
    }

    pub fn path(&self) -> &VfsPath {
        &self.binder.path
    }
}

/// The same place: the names in a binder are exact.
impl PartialEq for BinderRef {
    fn eq(&self, other: &Self) -> bool {
        self.path() == other.path() && self.name == other.name
    }
}

impl Eq for BinderRef {}

/// Whether one of the places is in a binder.
pub(super) fn is_in(places: &[BinderRef], binder: &VfsPath) -> bool {
    places.iter().any(|place| place.path() == binder)
}

/// In the order of the binders' paths, each place once.
pub(super) fn sorted(places: Vec<BinderRef>) -> Arc<[BinderRef]> {
    let mut places = places;
    places.sort_by(|a, b| text::compare(a.path().as_str(), b.path().as_str()));
    let mut unique: Vec<BinderRef> = Vec::with_capacity(places.len());
    for place in places {
        if !unique.contains(&place) {
            unique.push(place);
        }
    }
    unique.into()
}

/// How far an effect is read.
#[derive(Debug, Clone)]
pub enum LoadState {
    /// Only its bytes are there.
    Unread,
    Open(Arc<FxEffect>),
    /// It isn't tried again until the effect is reloaded.
    Failed(AppError),
}

/// The records of an effect in the tables of Dark Souls II, by the binder's path in lower case and the table.
pub type KeptRecords = BTreeMap<String, TableRecords>;

/// One version of an effect.
///
/// The games have copies of an effect in every binder that needs it. The editor changes the effect once and saves it into
/// all of them. Demon's Souls has different effects under some ids: each is an entry of its own there, with the binders
/// that have it, and [`versions`](Self::versions) has them all.
#[derive(Debug)]
pub struct FxEntry {
    pub(super) id: DocId,
    pub(super) effect_id: i32,
    pub(super) stem: Arc<str>,
    pub(super) versions: Arc<[DocId]>,
    pub(super) binders: Arc<[BinderRef]>,
    pub(super) on_disk: Arc<[BinderRef]>,
    pub(super) state: LoadState,
    /// None until it is saved for the first time.
    pub(super) packed: Option<Packed>,
    /// Goes up whenever the content is another than before.
    pub(super) revision: u32,
    pub(super) vanilla: VanillaStatus,
    /// The game's copy, when it isn't `packed`.
    pub(super) vanilla_packed: Option<Packed>,
    pub(super) resource_list: ResourceList,
    /// A save wrote `resource_list` over what the binders had, so they have to follow it from now on.
    pub(super) is_list_replaced: bool,
    /// The exact member removed from each binder, until undo restores it. The last list has no sibling to copy.
    pub(super) removed_lists: BTreeMap<VfsPath, Arc<BinderFile>>,
    pub(super) record: RecordState,
    /// Goes up when `record` is set, so that a save that is running doesn't take a new request for the one it did.
    pub(super) record_requests: u32,
    /// Whether the tables may have a record for it. Only one entry with an id has that.
    pub(super) has_record: bool,
    /// Another effect got its id while the tables had its record. When a save removes that, this one keeps a copy as well.
    pub(super) has_lost_record: bool,
    /// The record in the tables is that of another effect that had the id. The next save writes the kept one over it.
    pub(super) replaces_record: bool,
    /// Some binders have something else than `packed`, because a save failed for others. A save sets it without the
    /// project.
    pub(super) is_uneven: Arc<AtomicBool>,
    pub(super) alias: String,
}

/// The `.ffxreslist` of an effect (Elden Ring, Armored Core VI, Nightreign).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResourceList {
    /// From the first binder that has it. A binder that gets the effect gets it too.
    pub content: Option<Arc<[u8]>>,
    /// The next save writes `content` over what the binders have. Otherwise their lists are only added to.
    pub is_replacing: bool,
    /// For a new effect without `content`: its list is a copy of that of this effect.
    pub copy_of: Option<i32>,
}

/// What a save does with the records of an effect in the tables of Dark Souls II.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordState {
    /// The next save gives the effect a record in each table that has none for it: a copy of the one it had before, else
    /// that of the effect `copy_of`, else the commonest.
    pub is_needed: bool,
    pub copy_of: Option<i32>,
    /// What it had when a save removed the effect.
    pub(super) kept: Arc<KeptRecords>,
}

impl RecordState {
    /// For a new effect, which gets a copy of the record of another.
    pub fn needed(copy_of: Option<i32>) -> Self {
        Self { is_needed: true, copy_of, ..Self::default() }
    }

    /// Gives the effect this record in one table, by the binder it is in and its name there.
    pub fn keep(&mut self, binder: &VfsPath, table: &str, record: Vec<u8>) {
        let tables = Arc::make_mut(&mut self.kept).entry(binder.key().to_owned()).or_default();
        tables.insert(text::fold(table), record);
    }
}

impl FxEntry {
    /// The document, which is also what the entry is found by.
    pub fn id(&self) -> DocId {
        self.id
    }

    /// The number in its name.
    pub fn effect_id(&self) -> i32 {
        self.effect_id
    }

    /// The name of its file without extension: `f000620400`, `f0000030`.
    pub fn stem(&self) -> &str {
        &self.stem
    }

    /// Every version of the id, this one among them. The first is the main one.
    pub fn versions(&self) -> &[DocId] {
        &self.versions
    }

    pub fn is_main(&self) -> bool {
        self.versions.first() == Some(&self.id)
    }

    /// The names of its binders, to tell versions apart: `ds_sfxbnd_m01, ds_sfxbnd_m02`.
    pub fn version_label(&self) -> String {
        self.binders.iter().map(|place| place.binder.name.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// The binders that should have it, in the order of their paths. A save brings the files in line with them.
    pub fn binders(&self) -> &[BinderRef] {
        &self.binders
    }

    /// The binders whose files have it now.
    pub fn on_disk(&self) -> &[BinderRef] {
        &self.on_disk
    }

    pub fn is_in_binder(&self, binder: &VfsPath) -> bool {
        is_in(&self.binders, binder)
    }

    /// Whether a save would add it to a binder or remove it from one.
    pub fn is_moved(&self) -> bool {
        !Arc::ptr_eq(&self.binders, &self.on_disk)
            && (self.binders.iter().any(|place| !is_in(&self.on_disk, place.path()))
                || self.on_disk.iter().any(|place| !is_in(&self.binders, place.path())))
    }

    /// Whether all its binders have it as it was last saved or read.
    pub(super) fn is_as_saved(&self) -> bool {
        !self.is_moved() && !self.is_uneven.load(Ordering::Relaxed)
    }

    pub fn load_state(&self) -> &LoadState {
        &self.state
    }

    /// None if it isn't loaded.
    pub fn effect(&self) -> Option<&Arc<FxEffect>> {
        match &self.state {
            LoadState::Open(effect) => Some(effect),
            LoadState::Unread | LoadState::Failed(_) => None,
        }
    }

    /// Another number whenever the content is another than before.
    pub fn revision(&self) -> u32 {
        self.revision
    }

    /// Made in the editor and never saved.
    pub fn is_new(&self) -> bool {
        self.packed.is_none()
    }

    /// The last saved state against the game. Unsaved edits don't count.
    pub fn vanilla(&self) -> VanillaStatus {
        self.vanilla
    }

    pub fn resource_list(&self) -> &ResourceList {
        &self.resource_list
    }

    pub fn record(&self) -> &RecordState {
        &self.record
    }

    /// The name that the user or the program gives the effect. Empty for none.
    pub fn alias(&self) -> &str {
        &self.alias
    }

    /// What it is now, with unsaved edits. None if it is new and has nothing, which can't be.
    pub(super) fn content(&self) -> Option<Content> {
        match &self.state {
            LoadState::Open(effect) => Some(Content::Open(effect.clone())),
            LoadState::Unread | LoadState::Failed(_) => self.packed.clone().map(Content::Packed),
        }
    }

    pub(super) fn request_record(&mut self) {
        self.record.is_needed = true;
        self.record_requests = self.record_requests.wrapping_add(1);
    }

    pub(super) fn set_effect(&mut self, effect: Arc<FxEffect>) {
        self.state = LoadState::Open(effect);
        self.revision = self.revision.wrapping_add(1);
    }
}
