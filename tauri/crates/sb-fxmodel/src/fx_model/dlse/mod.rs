//! Effects of DES, DS2 and DS2S.
//!
//! Not done yet: an effect can be opened and saved, but it has no items.

use super::effect::{no_such_item, other_snapshot, Model};
use super::{
    FxAction, FxFormat, FxItemKind, FxNode, FxState, FxTransition, FxValue, ItemId, ItemIds, Snapshot, ValuePath,
};
use sb_fx::ffxdlse::{FfxDlse, FfxGame, FfxSchema};
use sb_fx::fxr3::FxrCurve;
use sb_io::{Result, SoulsFile};
use std::sync::Arc;

/// An open effect of this format.
#[derive(Debug, Clone)]
pub struct DlseEffect {
    file: FfxDlse,
    schema: Arc<FfxSchema>,
    game: FfxGame,
    #[allow(dead_code)] // Nothing has an id yet
    ids: ItemIds,
}

/// An action or exit as it was.
#[derive(Debug, Clone)]
pub struct DlseSnapshot {}

impl DlseEffect {
    pub fn new(file: FfxDlse, schema: Arc<FfxSchema>, game: FfxGame) -> Self {
        Self { file, schema, game, ids: ItemIds::default() }
    }

    pub fn from_bytes(bytes: &[u8], schema: Arc<FfxSchema>, game: FfxGame) -> Result<Self> {
        Ok(Self::new(FfxDlse::from_bytes(bytes)?, schema, game))
    }

    pub fn file(&self) -> &FfxDlse {
        &self.file
    }

    pub fn schema(&self) -> &Arc<FfxSchema> {
        &self.schema
    }

    pub fn game(&self) -> FfxGame {
        self.game
    }
}

impl Model for DlseEffect {
    fn format(&self) -> FxFormat {
        FxFormat::Dlse
    }

    fn effect_id(&self) -> i32 {
        self.file.effect.id
    }

    fn set_effect_id(&mut self, _id: i32) {}

    fn root(&self) -> Option<ItemId> {
        None
    }

    fn states(&self) -> Vec<FxState> {
        Vec::new()
    }

    fn kind_of(&self, _id: ItemId) -> Option<FxItemKind> {
        None
    }

    fn node(&self, _id: ItemId) -> Option<FxNode> {
        None
    }

    fn action(&self, _id: ItemId) -> Option<FxAction> {
        None
    }

    fn state(&self, _id: ItemId) -> Option<FxState> {
        None
    }

    fn exit(&self, _id: ItemId) -> Option<FxTransition> {
        None
    }

    fn values(&self, _action: ItemId) -> Option<Vec<FxValue>> {
        None
    }

    fn set_numbers(&mut self, _action: ItemId, _path: ValuePath, _shown: &[f64]) -> Result<()> {
        Err(no_such_item())
    }

    fn set_curve(&mut self, _action: ItemId, _path: ValuePath, _shown: &FxrCurve) -> Result<()> {
        Err(no_such_item())
    }

    fn set_list(&mut self, _action: ItemId, _path: ValuePath, _list: &[i32]) -> Result<()> {
        Err(no_such_item())
    }

    fn set_exit_target(&mut self, _exit: ItemId, _state: usize) -> Result<()> {
        Err(no_such_item())
    }

    fn set_exit_operator(&mut self, _exit: ItemId, _part: &[usize], _operator: &str) -> Result<()> {
        Err(no_such_item())
    }

    fn set_exit_constant(&mut self, _exit: ItemId, _part: &[usize], _value: i32) -> Result<()> {
        Err(no_such_item())
    }

    fn set_exit_argument(&mut self, _exit: ItemId, _part: &[usize], _index: i32, _unknown: i32) -> Result<()> {
        Err(no_such_item())
    }

    fn snapshot(&self, _id: ItemId) -> Option<Snapshot> {
        None
    }

    fn restore(&mut self, snapshot: &Snapshot) -> Result<()> {
        match snapshot {
            Snapshot::Dlse(_) => Err(no_such_item()),
            _ => Err(other_snapshot()),
        }
    }

    fn to_bytes(&self) -> Result<Vec<u8>> {
        self.file.to_bytes()
    }

    fn restore_file(&mut self, bytes: &[u8]) -> Result<()> {
        self.file = FfxDlse::from_bytes(bytes)?;
        Ok(())
    }
}
