//! The params of the project and of the game: loading, saving, comparing. Package `param-bank` (tauri/docs/wave-1.md).
//!
//! [`ParamBanks`] is a part of the project. Reading it needs only a shared lock. Whoever changes a param does so in an
//! action, with [`ParamBanks::edit`], and names the param's `id` in the `Changes` of the action.
//!
//! Each row has an id of the project (tauri/docs/architecture/backend.md §4.6), called `row` here. It stays the same when
//! others are added or the row's ID in the game changes, and comes back when a deletion is undone. The rows of the game
//! and of other projects have some too.

mod diff;
mod doc;
mod files;
mod loading;
mod names;
mod reading;
mod saving;
mod upgrade;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_containers::DcxType;
use sb_contract::{AppError, DocId, Part, Registry, Result};
use sb_edit::IdBlocks;
use sb_io::encoding::to_lower_invariant;
use sb_params::{Column, Param, Value};
use sb_project::vfs::{Text, VfsPath};
use sb_settings::localization::Argument;
use sb_settings::Localization;

pub use diff::Against;
pub use doc::{DocEdit, ParamDoc, StayParam};
pub(crate) use files::regulation_revision;
pub use files::{expand_rows, MapParam};
pub(crate) use loading::read_other;
pub use loading::{load, load_other, unload, ParamEditor};
pub use saving::{map_param_files, pending_files, ParamFiles};
pub(crate) use upgrade::param_name;
pub use upgrade::replace_regulation;

use diff::DiffCache;
use doc::Origin;
use files::ParamFile;

/// There are no commands: those of the lists, the fields and the editing are in their packages.
pub fn register(r: &mut Registry) {
    r.editor(Arc::new(ParamEditor));
}

/// The params of an open project, of its game, and of projects it is compared with.
#[derive(Debug, Default)]
pub struct ParamBanks {
    pub primary: Bank,
    pub vanilla: Bank,
    /// By the names they were loaded with.
    pub others: Vec<Bank>,
    /// The next save starts from the game's regulation instead of the project's, because the params were brought to its
    /// version. Then params that this version no longer has are left out. The save that is written ends it.
    pub start_from_vanilla: bool,
    /// The param of each row, by blocks of ids.
    blocks: IdBlocks<DocId>,
    places: HashMap<DocId, (Which, usize)>,
    diffs: DiffCache,
}

impl Part for ParamBanks {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    Primary,
    Vanilla,
    Other(usize),
}

/// The params of one project or game.
#[derive(Debug, Default)]
pub struct Bank {
    name: String,
    /// By name in lower case, in the order of the files.
    docs: IndexMap<String, ParamDoc>,
    stay_params: Vec<StayParam>,
    version: u64,
    files: Vec<ParamFile>,
    /// Records the last read or written revision of each param independently of any edits in memory.
    members: saving::BinderRevisions,
    /// The complete decoded game regulation that the vanilla params came from.
    pub(crate) regulation_revision: Option<[u8; 32]>,
    /// A row without a name has none, and isn't one that was saved without it.
    has_restored_names: bool,
    /// Dark Souls II: the enemies as the map generators mean them, also when `docs` has others.
    enemies: Option<Arc<Param>>,
}

impl Bank {
    /// Params that are in no file, for what only reads them. They have no ids and can't be edited or saved.
    pub fn of_params(params: impl IntoIterator<Item = (String, Param)>) -> Self {
        let origin = || Origin { file: 0, file_type: None, compression: DcxType::None };
        let doc = |(name, param): (String, Param)| (to_lower_invariant(&name), ParamDoc::new(name, param, origin()));
        Self { docs: params.into_iter().map(doc).collect(), ..Self::default() }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The first save in DS3 loose mode can add a binder that wasn't there when the bank opened.
    pub(crate) fn source_paths(&self) -> HashSet<VfsPath> {
        let mut paths = self.members.paths();
        paths.extend(self.files.iter().filter(|file| file.missing.is_none()).map(|file| file.path.clone()));
        paths
    }

    /// Case doesn't count.
    pub fn get(&self, name: &str) -> Option<&ParamDoc> {
        match self.docs.get(name) {
            Some(doc) => Some(doc),
            None => self.docs.get(&to_lower_invariant(name)),
        }
    }

    /// In the order of the files.
    pub fn docs(&self) -> impl ExactSizeIterator<Item = &ParamDoc> {
        self.docs.values()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty() && self.stay_params.is_empty()
    }

    /// The documents.
    fn ids(&self) -> Vec<DocId> {
        self.docs().map(|doc| doc.id).chain(self.stay_params.iter().map(|stay| stay.id)).collect()
    }

    /// Of the regulation, such as 11601000. 0 when it has none.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Dark Souls III: the params that are one object instead of rows.
    pub fn stay_params(&self) -> &[StayParam] {
        &self.stay_params
    }

    /// Dark Souls II: one of the six params that place things in a map, such as `m10_02_00_00`.
    pub fn map_param(&self, param: MapParam, map: &str) -> Option<&ParamDoc> {
        self.get(&param.name(map))
    }

    /// Dark Souls II: the number in the name of an enemy's model, `0120` for `c0120`.
    pub fn enemy_model(&self, enemy: i32) -> Option<String> {
        let enemies = self.enemies.as_deref()?;
        let value = enemies.value(enemies.index_of_id(enemy)?, enemies.column("modelId")?).ok()?;
        value.to_i32().ok().map(|model| format!("{model:04}"))
    }
}

/// `11601000` as `1.16.0.1000` (`ParamUtils.ParseRegulationVersion`). `None` when it isn't such a number.
pub fn version_text(version: u64) -> Option<String> {
    let text = version.to_string();
    (text.len() == 8).then(|| format!("{}.{}.{}.{}", &text[..1], &text[1..3], &text[3..4], &text[4..]))
}

impl ParamBanks {
    fn bank(&self, which: Which) -> Option<&Bank> {
        match which {
            Which::Primary => Some(&self.primary),
            Which::Vanilla => Some(&self.vanilla),
            Which::Other(index) => self.others.get(index),
        }
    }

    /// A param of any bank.
    pub fn doc(&self, doc: DocId) -> Option<&ParamDoc> {
        let (which, index) = self.places.get(&doc)?;
        self.bank(*which)?.docs.get_index(*index).map(|(_, doc)| doc)
    }

    /// The param that a row is in, of any bank, and its index there. `None` when it was removed.
    pub fn find(&self, row: u32) -> Option<(&ParamDoc, usize)> {
        let doc = self.doc(*self.blocks.get(row)?)?;
        Some((doc, doc.index(row)?))
    }

    /// The param that a row is or was in.
    pub fn doc_of(&self, row: u32) -> Option<DocId> {
        self.blocks.get(row).copied()
    }

    /// To change a param of the project. Only actions call it.
    pub fn edit(&mut self, doc: DocId) -> Result<DocEdit<'_>> {
        match self.places.get(&doc) {
            Some((Which::Primary, index)) => match self.primary.docs.get_index_mut(*index) {
                Some((_, doc)) => Ok(DocEdit { doc, blocks: &mut self.blocks }),
                None => Err(gone()),
            },
            Some(_) => Err(AppError::internal("A param of the game or another project can't be changed")),
            None => Err(gone()),
        }
    }

    /// Dark Souls III: sets a field of one of the project's stay params and gives the old value. Only actions call it.
    pub fn edit_stay(&mut self, doc: DocId, column: &Column, value: &Value) -> Result<Value> {
        let stay = self.primary.stay_params.iter_mut().find(|stay| stay.id == doc);
        stay.ok_or_else(gone)?.set(column, value)
    }

    /// The stay param with this id, of any bank: that of the document, or that of the object in it.
    pub fn stay_param(&self, id: u32) -> Option<&StayParam> {
        let banks = [&self.primary, &self.vanilla].into_iter().chain(&self.others);
        banks.flat_map(|bank| &bank.stay_params).find(|stay| stay.id.0 == id || stay.uid == id)
    }

    /// Makes everything of a bank findable by its ids.
    fn add_places(&mut self, which: Which) {
        let bank = match which {
            Which::Primary => &self.primary,
            Which::Vanilla => &self.vanilla,
            Which::Other(index) => &self.others[index],
        };
        for (index, doc) in bank.docs.values().enumerate() {
            self.places.insert(doc.id, (which, index));
            if let Some(first) = doc.rows().first() {
                self.blocks.insert(*first..first + doc.rows().len() as u32, doc.id);
            }
        }
    }

    /// Closes the params of another project.
    pub fn remove_other(&mut self, name: &str) {
        let Some(index) = self.others.iter().position(|bank| bank.name == name) else { return };
        self.others.remove(index);
        self.places.retain(|_, (which, _)| match which {
            Which::Other(other) if *other == index => false,
            Which::Other(other) => {
                *other -= usize::from(*other > index);
                true
            }
            _ => true,
        });
        let places = &self.places;
        self.blocks.retain(|doc| places.contains_key(doc));
    }
}

fn gone() -> AppError {
    AppError::not_found("The param isn't open any more")
}

/// The texts in the user's language, for what runs outside of a lock.
pub(crate) fn text_of(localization: Arc<Localization>) -> Text {
    Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        localization.format(key, &arguments)
    })
}
