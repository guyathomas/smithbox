//! Effects of DS3, SDT, ER, AC6 and NR.

mod change;
mod describe;
mod places;
mod snapshot;
mod states;
mod values;

pub use change::FxrChange;
pub use places::Place;
pub use snapshot::FxrSnapshot;

use super::effect::{no_such_item, other_snapshot, Model};
use super::{
    FxAction, FxConfig, FxFormat, FxItemKind, FxNode, FxState, FxTransition, FxValue, ItemId, ItemIds, NodeIds,
    Snapshot, ValuePath,
};
use places::{index_places, StateIds};
use sb_fx::fxr3::{
    Fxr, FxrAction, FxrConfig, FxrCurve, FxrGame, FxrNode, FxrSchema, FxrState, FxrStateCondition, FxrVersion,
};
use sb_io::{Error, Result, SoulsFile};
use std::collections::HashMap;
use std::sync::Arc;

const PROXY_NODE: i16 = 2001;
/// The action that says which effect a proxy plays.
const PROXY_ACTION: i16 = 132;
/// The action that says which config a node uses in each state.
const STATE_MAP_ACTION: i16 = 199;

/// How many nodes there can be from the root to a node, the most that a file is read or written with.
const MAX_DEPTH: usize = 512;

/// An open effect of FXR3, with an id for each of its items.
///
/// Changes of its structure give an [`FxrChange`] that undoes them, with which an item that was removed gets its old
/// id back.
#[derive(Debug, Clone)]
pub struct FxrEffect {
    fxr: Fxr,
    schema: Arc<FxrSchema>,
    game: FxrGame,
    ids: ItemIds,
    /// As `fxr.root`.
    nodes: NodeIds,
    /// As `fxr.states`.
    states: Vec<StateIds>,
    places: HashMap<ItemId, Place>,
}

impl FxrEffect {
    pub fn new(fxr: Fxr, schema: Arc<FxrSchema>, game: FxrGame) -> Self {
        let mut ids = ItemIds::default();
        let (nodes, states) = new_ids(&fxr, &mut ids);
        let places = index_places(&nodes, &states);
        Self { fxr, schema, game, ids, nodes, states, places }
    }

    pub fn from_bytes(bytes: &[u8], schema: Arc<FxrSchema>, game: FxrGame) -> Result<Self> {
        Ok(Self::new(Fxr::from_bytes(bytes)?, schema, game))
    }

    pub fn fxr(&self) -> &Fxr {
        &self.fxr
    }

    pub fn schema(&self) -> &Arc<FxrSchema> {
        &self.schema
    }

    pub fn game(&self) -> FxrGame {
        self.game
    }

    /// The ids of the actions of a node or config, in their order.
    pub fn action_ids(&self, owner: ItemId) -> Option<&[ItemId]> {
        self.find_actions(owner).map(|(_, ids)| ids.as_slice())
    }

    pub fn state_ids(&self) -> impl ExactSizeIterator<Item = ItemId> + '_ {
        self.states.iter().map(|state| state.id)
    }

    /// Where its new items get their ids from.
    pub fn item_ids(&self) -> &ItemIds {
        &self.ids
    }

    /// The ids of the root and all below it.
    pub fn node_ids(&self) -> &NodeIds {
        &self.nodes
    }

    pub fn node(&self, id: ItemId) -> Option<&FxrNode> {
        self.find_node(id).map(|(node, _)| node)
    }

    pub fn config(&self, id: ItemId) -> Option<&FxrConfig> {
        self.find_config(id).map(|(config, _)| config)
    }

    pub fn action(&self, id: ItemId) -> Option<&FxrAction> {
        let place = self.place_of(id, FxItemKind::Action)?;
        self.find_actions(place.parent?)?.0.get(place.index)
    }

    pub fn state(&self, id: ItemId) -> Option<&FxrState> {
        self.fxr.states.get(self.place_of(id, FxItemKind::State)?.index)
    }

    pub fn exit(&self, id: ItemId) -> Option<&FxrStateCondition> {
        let place = self.place_of(id, FxItemKind::Exit)?;
        self.state(place.parent?)?.conditions.get(place.index)
    }

    /// Every action with its id, those of a node before those below it.
    fn all_actions(&self) -> impl Iterator<Item = (ItemId, &FxrAction)> {
        self.all_nodes().flat_map(|(node, ids)| {
            let configs = node.configs.iter().zip(&ids.configs).flat_map(|(c, ids)| ids.actions.iter().zip(&c.actions));
            ids.actions.iter().zip(&node.actions).chain(configs).map(|(&id, action)| (id, action))
        })
    }

    fn all_nodes(&self) -> impl Iterator<Item = (&FxrNode, &NodeIds)> {
        let mut stack = vec![(&self.fxr.root, &self.nodes)];
        std::iter::from_fn(move || {
            let (node, ids) = stack.pop()?;
            stack.extend(node.children.iter().zip(&ids.children).rev());
            Some((node, ids))
        })
    }
}

fn new_ids(fxr: &Fxr, ids: &mut ItemIds) -> (NodeIds, Vec<StateIds>) {
    let nodes = NodeIds::new(&fxr.root, ids);
    let states = fxr.states.iter().map(|state| StateIds::new(state, ids)).collect();
    (nodes, states)
}

/// The config that a node uses in each state. None if it doesn't have the action for it.
fn state_map(node: &FxrNode) -> Option<&[i32]> {
    let action = node.actions.iter().find(|action| action.r#type == STATE_MAP_ACTION)?;
    Some(action.section10s.first().map_or(&[], Vec::as_slice))
}

fn fixed_exit() -> Error {
    Error::unsupported("The exits of this format are changed as a whole")
}

impl Model for FxrEffect {
    fn format(&self) -> FxFormat {
        FxFormat::Fxr3
    }

    fn effect_id(&self) -> i32 {
        self.fxr.id
    }

    fn set_effect_id(&mut self, id: i32) {
        self.fxr.id = id;
    }

    fn root(&self) -> Option<ItemId> {
        Some(self.nodes.id)
    }

    fn states(&self) -> Vec<FxState> {
        self.states.iter().filter_map(|state| self.describe_state(state.id)).collect()
    }

    fn kind_of(&self, id: ItemId) -> Option<FxItemKind> {
        self.place(id).map(|place| place.kind)
    }

    fn node(&self, id: ItemId) -> Option<FxNode> {
        self.describe_node(id)
    }

    fn config(&self, id: ItemId) -> Option<FxConfig> {
        let (config, ids) = self.find_config(id)?;
        Some(self.describe_config(config, ids))
    }

    fn action(&self, id: ItemId) -> Option<FxAction> {
        self.describe_action(id)
    }

    fn state(&self, id: ItemId) -> Option<FxState> {
        self.describe_state(id)
    }

    fn exit(&self, id: ItemId) -> Option<FxTransition> {
        self.exit(id).map(|condition| describe::describe_exit(id, condition))
    }

    fn values(&self, action: ItemId) -> Option<Vec<FxValue>> {
        Some(self.describe_values(self.action(action)?))
    }

    fn value(&self, action: ItemId, index: usize) -> Option<FxValue> {
        self.describe_value(self.action(action)?, index)
    }

    fn details(&self, id: ItemId) -> Vec<(String, String)> {
        self.describe_details(id)
    }

    fn set_numbers(&mut self, action: ItemId, path: ValuePath, shown: &[f64]) -> Result<()> {
        self.edit_value(action, path, |view, place| values::set_numbers(view, place, shown))
    }

    fn set_curve(&mut self, action: ItemId, path: ValuePath, shown: &FxrCurve) -> Result<()> {
        self.edit_value(action, path, |view, place| values::set_curve(view, place, shown))
    }

    fn set_list(&mut self, action: ItemId, path: ValuePath, list: &[i32]) -> Result<()> {
        self.edit_value(action, path, |view, place| values::set_list(view, place, list))
    }

    fn set_exit_target(&mut self, _exit: ItemId, _state: usize) -> Result<()> {
        Err(fixed_exit())
    }

    fn set_exit_operator(&mut self, _exit: ItemId, _part: &[usize], _operator: &str) -> Result<()> {
        Err(fixed_exit())
    }

    fn set_exit_constant(&mut self, _exit: ItemId, _part: &[usize], _value: i32) -> Result<()> {
        Err(fixed_exit())
    }

    fn set_exit_argument(&mut self, _exit: ItemId, _part: &[usize], _index: i32, _unknown: i32) -> Result<()> {
        Err(fixed_exit())
    }

    fn snapshot(&self, id: ItemId) -> Option<Snapshot> {
        self.take_snapshot(id).map(Snapshot::Fxr)
    }

    fn restore(&mut self, snapshot: &Snapshot) -> Result<()> {
        match snapshot {
            Snapshot::Fxr(snapshot) => self.restore_snapshot(snapshot),
            _ => Err(other_snapshot()),
        }
    }

    /// The header's lists of effects and external values, which only DS3 doesn't have.
    fn update_lists(&mut self) {
        if self.fxr.version == FxrVersion::Sekiro {
            self.fxr.rebuild_references();
        }
    }

    fn to_bytes(&self) -> Result<Vec<u8>> {
        self.fxr.to_bytes()
    }

    fn restore_file(&mut self, bytes: &[u8]) -> Result<()> {
        self.fxr = Fxr::from_bytes(bytes)?;
        (self.nodes, self.states) = new_ids(&self.fxr, &mut self.ids);
        self.places = index_places(&self.nodes, &self.states);
        Ok(())
    }
}
