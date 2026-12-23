use super::{FxrEffect, NodeIds};
use crate::fx_model::{ConfigIds, FxItemKind, ItemId, ItemIds};
use sb_fx::fxr3::{FxrAction, FxrConfig, FxrNode, FxrState};
use std::collections::HashMap;

/// Where an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub kind: FxItemKind,
    /// The item it is in. None for a root, and for the states of FXR3.
    pub parent: Option<ItemId>,
    /// In the parent's list of its kind, or for a DLSE call, of values.
    pub index: usize,
}

/// The ids of a state and its exits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StateIds {
    pub id: ItemId,
    pub exits: Vec<ItemId>,
}

impl StateIds {
    pub fn new(state: &FxrState, ids: &mut ItemIds) -> Self {
        Self { id: ids.fresh(), exits: state.conditions.iter().map(|_| ids.fresh()).collect() }
    }
}

pub(super) fn index_places(root: &NodeIds, states: &[StateIds]) -> HashMap<ItemId, Place> {
    let mut places = HashMap::new();
    let mut add = |kind, parent, index, id| places.insert(id, Place { kind, parent, index });
    add(FxItemKind::Node, None, 0, root.id);
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        for (i, &id) in node.actions.iter().enumerate() {
            add(FxItemKind::Action, Some(node.id), i, id);
        }
        for (i, config) in node.configs.iter().enumerate() {
            add(FxItemKind::Config, Some(node.id), i, config.id);
            for (i, &id) in config.actions.iter().enumerate() {
                add(FxItemKind::Action, Some(config.id), i, id);
            }
        }
        for (i, child) in node.children.iter().enumerate() {
            add(FxItemKind::Node, Some(node.id), i, child.id);
            stack.push(child);
        }
    }
    for (i, state) in states.iter().enumerate() {
        add(FxItemKind::State, None, i, state.id);
        for (i, &id) in state.exits.iter().enumerate() {
            add(FxItemKind::Exit, Some(state.id), i, id);
        }
    }
    places
}

impl FxrEffect {
    pub fn place(&self, id: ItemId) -> Option<Place> {
        self.places.get(&id).copied()
    }

    pub(super) fn place_of(&self, id: ItemId, kind: FxItemKind) -> Option<Place> {
        self.place(id).filter(|place| place.kind == kind)
    }

    /// The indices of the children that lead from the root to a node.
    pub(super) fn node_path(&self, id: ItemId) -> Option<Vec<usize>> {
        let mut path = Vec::new();
        let mut place = self.place_of(id, FxItemKind::Node)?;
        while let Some(parent) = place.parent {
            path.push(place.index);
            place = self.place(parent)?;
        }
        path.reverse();
        Some(path)
    }

    pub(super) fn find_node(&self, id: ItemId) -> Option<(&FxrNode, &NodeIds)> {
        self.node_path(id)?.into_iter().try_fold((&self.fxr.root, &self.nodes), |(node, ids), i| {
            Some((node.children.get(i)?, ids.children.get(i)?))
        })
    }

    pub(super) fn find_node_mut(&mut self, id: ItemId) -> Option<(&mut FxrNode, &mut NodeIds)> {
        let path = self.node_path(id)?;
        path.into_iter().try_fold((&mut self.fxr.root, &mut self.nodes), |(node, ids), i| {
            Some((node.children.get_mut(i)?, ids.children.get_mut(i)?))
        })
    }

    pub(super) fn find_config(&self, id: ItemId) -> Option<(&FxrConfig, &ConfigIds)> {
        let place = self.place_of(id, FxItemKind::Config)?;
        let (node, ids) = self.find_node(place.parent?)?;
        Some((node.configs.get(place.index)?, ids.configs.get(place.index)?))
    }

    /// The actions of a node or config.
    pub(super) fn find_actions(&self, owner: ItemId) -> Option<(&Vec<FxrAction>, &Vec<ItemId>)> {
        if let Some((config, ids)) = self.find_config(owner) {
            return Some((&config.actions, &ids.actions));
        }
        self.find_node(owner).map(|(node, ids)| (&node.actions, &ids.actions))
    }

    pub(super) fn find_actions_mut(&mut self, owner: ItemId) -> Option<(&mut Vec<FxrAction>, &mut Vec<ItemId>)> {
        let Some(place) = self.place_of(owner, FxItemKind::Config) else {
            return self.find_node_mut(owner).map(|(node, ids)| (&mut node.actions, &mut ids.actions));
        };
        let (node, ids) = self.find_node_mut(place.parent?)?;
        Some((&mut node.configs.get_mut(place.index)?.actions, &mut ids.configs.get_mut(place.index)?.actions))
    }

    pub(super) fn action_mut(&mut self, id: ItemId) -> Option<&mut FxrAction> {
        let place = self.place_of(id, FxItemKind::Action)?;
        self.find_actions_mut(place.parent?)?.0.get_mut(place.index)
    }
}
