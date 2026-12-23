//! Effects of DES, DS2 and DS2S.
//!
//! There are no nodes but the root. It has the effect's own two lists of values, which are shown as actions. The other
//! actions are in the states, and can call more actions and other effects. A file of DES can hold several effects.

mod convert;
mod describe;
mod edit;
mod exits;
mod ids;
mod references;
mod snapshot;
mod structure;
mod templates;
mod values;
mod walk;

pub use snapshot::DlseSnapshot;
pub use templates::DlseTemplates;

use super::effect::{no_such_item, no_such_value, other_snapshot, Model};
use super::{
    FxAction, FxFormat, FxItemKind, FxNode, FxState, FxTransition, FxValue, FxVariant, ItemId, ItemIds, Place,
    Snapshot, ValuePath,
};
use ids::{ActionIds, EffectIds, ListPath};
use sb_fx::ffxdlse::{Action, FfxDlse, FfxGame, FfxSchema, Param, ParamList, State, StreamFormat, Trigger};
use sb_fx::fxr3::FxrCurve;
use sb_io::{Result, SoulsFile};
use std::collections::HashMap;
use std::sync::Arc;

/// An open effect of this format, with an id for each of its items.
///
/// The ids stay through changes of its values and of its structure. A change of structure is undone with a clone from
/// before it, which has the same ids, so that snapshots taken before and after still fit. The bytes of the file do it
/// too, as in C#, but [`FxEffect::restore_file`](super::FxEffect::restore_file) gives every item a new id.
#[derive(Debug, Clone)]
pub struct DlseEffect {
    file: FfxDlse,
    schema: Arc<FfxSchema>,
    game: FfxGame,
    next_ids: ItemIds,
    /// Of the effects in the file, as [`walk::effects`] has them.
    ids: Vec<EffectIds>,
    places: HashMap<ItemId, Place>,
}

impl DlseEffect {
    pub fn new(file: FfxDlse, schema: Arc<FfxSchema>, game: FfxGame) -> Self {
        let (next_ids, ids, places) = (ItemIds::default(), Vec::new(), HashMap::new());
        let mut effect = Self { file, schema, game, next_ids, ids, places };
        effect.renew_ids();
        effect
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

    /// What kind of file it is. One can only take the place of another of the same kind. Those of DS2 and DS2S don't
    /// differ.
    pub fn signature(&self) -> &'static str {
        match self.file.format {
            StreamFormat::DES => "DLSE DES",
            StreamFormat::DS2 => "DLSE DS2",
        }
    }

    /// The name of an effect's file, without the extension.
    pub fn file_stem(id: i32) -> String {
        format!("f{:0>7}", id.to_string())
    }

    /// Where an item is. The parent of a root is None, and its index that of its effect in the file. The index of a
    /// call is that of the value.
    pub fn place(&self, id: ItemId) -> Option<Place> {
        self.places.get(&id).copied()
    }

    pub fn state(&self, id: ItemId) -> Option<&State> {
        self.find_state(id).map(|(state, _)| state)
    }

    pub fn exit(&self, id: ItemId) -> Option<&Trigger> {
        self.find_exit(id)
    }

    /// An action of a state. None for a call.
    pub fn action(&self, id: ItemId) -> Option<&Action> {
        let place = self.place_of(id, FxItemKind::Action)?;
        self.find_state(place.parent?)?.0.actions.get(place.index)
    }

    /// The values of an action, a call or the effect itself.
    pub fn params(&self, id: ItemId) -> Option<&ParamList> {
        self.find_action(id).map(|action| action.view.list)
    }

    /// The value that is a call, or that wraps one.
    pub fn call(&self, id: ItemId) -> Option<&Param> {
        let place = self.place_of(id, FxItemKind::Action)?;
        self.params(place.parent?)?.params.get(place.index)
    }

    fn find_list_mut(&mut self, id: ItemId) -> Option<(&mut ParamList, &mut ActionIds)> {
        let (index, path) = ListPath::find(&self.places, id)?;
        let effect = walk::effects_mut(&mut self.file.effect).into_iter().nth(index)?;
        path.follow_mut(effect, self.ids.get_mut(index)?)
    }

    fn renew_ids(&mut self) {
        let effects = walk::effects(&self.file.effect);
        self.ids = effects.into_iter().map(|whole| EffectIds::new(whole.effect, &mut self.next_ids)).collect();
        self.update_places();
    }

    fn update_places(&mut self) {
        self.places = ids::index_places(&self.ids);
    }
}

impl Model for DlseEffect {
    fn format(&self) -> FxFormat {
        FxFormat::Dlse
    }

    fn effect_id(&self) -> i32 {
        self.file.effect.id
    }

    fn set_effect_id(&mut self, id: i32) {
        references::set_id(&mut self.file.effect, id);
    }

    fn root(&self) -> Option<ItemId> {
        self.ids.first().map(|ids| ids.root)
    }

    fn states(&self) -> Vec<FxState> {
        self.describe_first_states()
    }

    fn variants(&self) -> Vec<FxVariant> {
        self.describe_variants()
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
        self.find_exit(id).map(|exit| describe::describe_exit(id, exit))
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
        exits::set_operator(&mut self.find_exit_mut(exit).ok_or_else(no_such_item)?.evaluator, part, operator)
    }

    fn set_exit_constant(&mut self, exit: ItemId, part: &[usize], value: i32) -> Result<()> {
        exits::set_constant(&mut self.find_exit_mut(exit).ok_or_else(no_such_item)?.evaluator, part, value)
    }

    fn set_exit_argument(&mut self, exit: ItemId, part: &[usize], index: i32, unknown: i32) -> Result<()> {
        exits::set_argument(&mut self.find_exit_mut(exit).ok_or_else(no_such_item)?.evaluator, part, index, unknown)
    }

    fn snapshot(&self, id: ItemId) -> Option<Snapshot> {
        self.take_snapshot(id).map(Snapshot::Dlse)
    }

    fn restore(&mut self, snapshot: &Snapshot) -> Result<()> {
        match snapshot {
            Snapshot::Dlse(snapshot) => self.restore_snapshot(snapshot),
            _ => Err(other_snapshot()),
        }
    }

    fn update_lists(&mut self) {
        self.complete_lists();
    }

    fn to_bytes(&self) -> Result<Vec<u8>> {
        self.file.to_bytes()
    }

    fn restore_file(&mut self, bytes: &[u8]) -> Result<()> {
        // Asserts are ignored, since the effect may have been opened so
        self.file = FfxDlse::from_bytes_with(bytes, true)?;
        self.renew_ids();
        Ok(())
    }
}
