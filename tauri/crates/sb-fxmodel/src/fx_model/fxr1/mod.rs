//! Effects of DS1, DS1R and BB.
//!
//! The root is a node with states, or lists several of them. The actions are in the states, and those of DS1 and DS1R
//! have records with most of their values: an action data and a modifier, which are shown as actions that they call. BB
//! has a tree of nodes with containers instead.
//!
//! Nothing keeps an object of the file from being in several places, so an item can be there too, and it can even be
//! below itself if the file is damaged.

mod describe;
mod details;
mod exits;
mod index;
mod part;
mod records;
mod references;
mod sequence;
mod snapshot;
mod stored;
mod structure;
mod templates;
mod values;

pub use part::Fxr1Part;
pub use snapshot::Fxr1Snapshot;
pub use templates::Fxr1Templates;

use super::effect::{no_such_item, other_snapshot, Model};
use super::{
    FxAction, FxFormat, FxItemKind, FxNode, FxState, FxTransition, FxValue, ItemId, ItemIds, Place, Snapshot, ValuePath,
};
use index::{Index, Item};
use sb_fx::ffxdlse::{FfxGame, FfxSchema};
use sb_fx::fxr1::{Fxr1, ObjectId};
use sb_fx::fxr3::FxrCurve;
use sb_io::{Result, SoulsFile};
use std::sync::Arc;

/// An open effect of this format, with an id for each of its items.
///
/// The ids stay through changes of its values and of its structure. A change of structure is undone with a clone from
/// before it, which has the same ids, so that snapshots taken before and after still fit. The bytes of the file do it
/// too, as in C#, but [`FxEffect::restore_file`](super::FxEffect::restore_file) gives every item a new id.
#[derive(Debug, Clone)]
pub struct Fxr1Effect {
    file: Fxr1,
    schema: Arc<FfxSchema>,
    game: FfxGame,
    next_ids: ItemIds,
    index: Index,
}

impl Fxr1Effect {
    pub fn new(file: Fxr1, schema: Arc<FfxSchema>, game: FfxGame) -> Self {
        let mut next_ids = ItemIds::default();
        let index = Index::new(&file, &Index::default(), &mut next_ids);
        Self { file, schema, game, next_ids, index }
    }

    pub fn from_bytes(bytes: &[u8], schema: Arc<FfxSchema>, game: FfxGame) -> Result<Self> {
        Ok(Self::new(Fxr1::from_bytes(bytes)?, schema, game))
    }

    pub fn file(&self) -> &Fxr1 {
        &self.file
    }

    pub fn schema(&self) -> &Arc<FfxSchema> {
        &self.schema
    }

    pub fn game(&self) -> FfxGame {
        self.game
    }

    /// Where an item is: the first place, if it is in several. The index of a call is that of the value, and those of
    /// the records come after it.
    pub fn place(&self, id: ItemId) -> Option<Place> {
        self.index.place(id)
    }

    /// What an item is in [`file`](Self::file).
    pub fn object(&self, id: ItemId) -> Option<ObjectId> {
        self.index.item(id).map(Item::object)
    }

    fn update_index(&mut self) {
        self.index = Index::new(&self.file, &self.index, &mut self.next_ids);
    }
}

impl Model for Fxr1Effect {
    fn format(&self) -> FxFormat {
        FxFormat::Fxr1
    }

    fn effect_id(&self) -> i32 {
        references::id(&self.file).unwrap_or(-1)
    }

    fn set_effect_id(&mut self, id: i32) {
        references::set_id(&mut self.file, id);
    }

    fn root(&self) -> Option<ItemId> {
        self.index.id(Item::Node(self.file.root?))
    }

    fn states(&self) -> Vec<FxState> {
        self.describe_first_states()
    }

    fn kind_of(&self, id: ItemId) -> Option<FxItemKind> {
        self.place(id).map(|place| place.kind)
    }

    fn node(&self, id: ItemId) -> Option<FxNode> {
        self.describe_node(id)
    }

    fn action(&self, id: ItemId) -> Option<FxAction> {
        self.describe_action(id)
    }

    fn state(&self, id: ItemId) -> Option<FxState> {
        self.describe_state(id)
    }

    fn exit(&self, id: ItemId) -> Option<FxTransition> {
        self.describe_exit(id)
    }

    fn values(&self, action: ItemId) -> Option<Vec<FxValue>> {
        self.describe_values(action)
    }

    fn value(&self, action: ItemId, index: usize) -> Option<FxValue> {
        self.describe_value(action, index)
    }

    fn details(&self, id: ItemId) -> Vec<(String, String)> {
        self.describe_details(id)
    }

    fn set_numbers(&mut self, action: ItemId, path: ValuePath, shown: &[f64]) -> Result<()> {
        self.change_numbers(action, path, shown)
    }

    fn set_curve(&mut self, action: ItemId, path: ValuePath, shown: &FxrCurve) -> Result<()> {
        self.change_curve(action, path, shown)
    }

    fn set_list(&mut self, action: ItemId, path: ValuePath, list: &[i32]) -> Result<()> {
        self.change_list(action, path, list)
    }

    fn set_exit_target(&mut self, exit: ItemId, state: usize) -> Result<()> {
        self.change_target(exit, state)
    }

    fn set_exit_operator(&mut self, exit: ItemId, part: &[usize], operator: &str) -> Result<()> {
        self.change_operator(exit, part, operator)
    }

    fn set_exit_constant(&mut self, exit: ItemId, part: &[usize], value: i32) -> Result<()> {
        self.change_constant(exit, part, value)
    }

    fn set_exit_argument(&mut self, exit: ItemId, part: &[usize], index: i32, unknown: i32) -> Result<()> {
        self.change_argument(exit, part, index, unknown)
    }

    fn snapshot(&self, id: ItemId) -> Option<Snapshot> {
        self.take_snapshot(id).map(Snapshot::Fxr1)
    }

    fn restore(&mut self, snapshot: &Snapshot) -> Result<()> {
        match snapshot {
            Snapshot::Fxr1(snapshot) => self.restore_snapshot(snapshot),
            _ => Err(other_snapshot()),
        }
    }

    fn to_bytes(&self) -> Result<Vec<u8>> {
        self.file.to_bytes()
    }

    fn restore_file(&mut self, bytes: &[u8]) -> Result<()> {
        // Asserts are ignored, since the effect may have been opened so
        self.file = Fxr1::from_bytes_with(bytes, true)?;
        self.index = Index::new(&self.file, &Index::default(), &mut self.next_ids);
        Ok(())
    }
}
