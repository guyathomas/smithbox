//! The ids of the items, and where each item is.

use super::values::{nodes_of, unwrapped};
use crate::fx_model::{FxItemKind, ItemId, ItemIds, Place};
use sb_fx::fxr1::{
    ActionDataId, ActionId, ContainerId, Fxr1, ModifierId, Node, NodeId, ObjectId, StateId, TransitionId,
};
use std::collections::HashMap;

/// An object that is shown as an item. One can be shown as two: a call also as a node, if a damaged file has it as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Item {
    /// A node of the tree, which isn't a value or a part of a condition.
    Node(NodeId),
    State(StateId),
    Exit(TransitionId),
    Action(ActionId),
    /// A node that calls an action or effect.
    Call(NodeId),
    /// The container of a node, which is shown as an action.
    Container(ContainerId),
    Data(ActionDataId),
    Modifier(ModifierId),
}

impl Item {
    fn kind(self) -> FxItemKind {
        match self {
            Self::Node(_) => FxItemKind::Node,
            Self::State(_) => FxItemKind::State,
            Self::Exit(_) => FxItemKind::Exit,
            Self::Action(_) | Self::Call(_) | Self::Container(_) | Self::Data(_) | Self::Modifier(_) => {
                FxItemKind::Action
            }
        }
    }

    pub fn object(self) -> ObjectId {
        match self {
            Self::Node(id) | Self::Call(id) => ObjectId::Node(id),
            Self::State(id) => ObjectId::State(id),
            Self::Exit(id) => ObjectId::Transition(id),
            Self::Action(id) => ObjectId::Action(id),
            Self::Container(id) => ObjectId::Container(id),
            Self::Data(id) => ObjectId::ActionData(id),
            Self::Modifier(id) => ObjectId::Modifier(id),
        }
    }

    fn exists(self, file: &Fxr1) -> bool {
        match self {
            Self::Node(id) | Self::Call(id) => file.nodes.get(id).is_some(),
            Self::State(id) => file.states.get(id).is_some(),
            Self::Exit(id) => file.transitions.get(id).is_some(),
            Self::Action(id) => file.actions.get(id).is_some(),
            Self::Container(id) => file.containers.get(id).is_some(),
            Self::Data(id) => file.action_data.get(id).is_some(),
            Self::Modifier(id) => file.modifiers.get(id).is_some(),
        }
    }

    /// The items that it has, each with its index among those of its kind.
    fn items(self, file: &Fxr1) -> Vec<(Self, usize)> {
        match self {
            Self::Node(id) => node_items(file, id),
            Self::State(id) => file.states.get(id).map_or(Vec::new(), |state| {
                let actions = numbered(state.actions.iter().map(|&id| Self::Action(id)));
                numbered(state.transitions.iter().map(|&id| Self::Exit(id))).chain(actions).collect()
            }),
            Self::Action(id) => calls(file, file.actions.get(id).map(|action| action.container)),
            Self::Call(id) => calls(file, called_container(file, id)),
            Self::Container(id) => calls(file, Some(id)),
            Self::Exit(_) | Self::Data(_) | Self::Modifier(_) => Vec::new(),
        }
    }
}

fn numbered(items: impl Iterator<Item = Item>) -> impl Iterator<Item = (Item, usize)> {
    items.enumerate().map(|(i, item)| (item, i))
}

fn node_items(file: &Fxr1, id: NodeId) -> Vec<(Item, usize)> {
    let children = numbered(children(file, id).into_iter().map(Item::Node));
    match file.nodes.get(id) {
        Some(Node::EffectCreateNode133 { states, .. }) => {
            let states = numbered(states.iter().map(|&id| Item::State(id)));
            numbered(containers(file, id).into_iter().map(Item::Container)).chain(states).chain(children).collect()
        }
        _ => numbered(containers(file, id).into_iter().map(Item::Container)).chain(children).collect(),
    }
}

/// The containers of a node of the tree.
pub(super) fn containers(file: &Fxr1, id: NodeId) -> Vec<ContainerId> {
    match file.nodes.get(id) {
        Some(Node::EffectCreateNode133 { container1, container2, .. }) => {
            [Some(*container1), *container2].into_iter().flatten().collect()
        }
        Some(Node::ContainerNode { container, .. }) => vec![*container],
        _ => Vec::new(),
    }
}

/// The nodes below one of the tree.
pub(super) fn children(file: &Fxr1, id: NodeId) -> Vec<NodeId> {
    match file.nodes.get(id) {
        Some(Node::EffectCreateNode133 { v2_node, .. }) => v2_node.iter().copied().collect(),
        Some(Node::EffectCreateNode134 { nodes, .. }) => nodes.iter().copied().flatten().collect(),
        Some(Node::ContainerNode { container, .. }) => {
            let is_container = |id: &NodeId| matches!(file.nodes.get(*id), Some(Node::ContainerNode { .. }));
            nodes_of(file, Some(*container)).iter().copied().flatten().filter(is_container).collect()
        }
        _ => Vec::new(),
    }
}

/// The container of a call, if it is one.
pub(super) fn called_container(file: &Fxr1, id: NodeId) -> Option<ContainerId> {
    match file.nodes.get(id)? {
        Node::EffectCallNode { container, .. } | Node::ActionCallNode { container, .. } => *container,
        _ => None,
    }
}

pub(super) fn is_call(file: &Fxr1, id: NodeId) -> bool {
    matches!(file.nodes.get(id), Some(Node::EffectCallNode { .. } | Node::ActionCallNode { .. }))
}

/// What a container calls, by the index of the value, then its records, with the indices after those of the values.
pub(super) fn calls(file: &Fxr1, container: Option<ContainerId>) -> Vec<(Item, usize)> {
    let nodes = nodes_of(file, container);
    let calls = nodes.iter().enumerate().filter_map(|(i, id)| Some((unwrapped(file, (*id)?)?, i)));
    let mut calls: Vec<_> = calls.filter(|&(id, _)| is_call(file, id)).map(|(id, i)| (Item::Call(id), i)).collect();
    if let Some(container) = container.and_then(|id| file.containers.get(id)) {
        let records = [container.action_data.map(Item::Data), container.modifier.map(Item::Modifier)];
        calls.extend(records.into_iter().flatten().zip(nodes.len()..));
    }
    calls
}

/// The items of an effect. One in several places has the first.
#[derive(Debug, Clone, Default)]
pub(super) struct Index {
    items: HashMap<ItemId, (Item, Place)>,
    ids: HashMap<Item, ItemId>,
}

impl Index {
    /// Finds the items of an effect. Those that were there before keep their ids.
    pub fn new(file: &Fxr1, before: &Self, next_ids: &mut ItemIds) -> Self {
        let mut index = Self::default();
        let mut stack: Vec<(Item, Option<ItemId>, usize)> =
            file.root.map(|root| (Item::Node(root), None, 0)).into_iter().collect();
        while let Some((item, parent, place)) = stack.pop() {
            if index.ids.contains_key(&item) || !item.exists(file) {
                continue;
            }
            let id = before.id(item).unwrap_or_else(|| next_ids.fresh());
            index.ids.insert(item, id);
            index.items.insert(id, (item, Place { kind: item.kind(), parent, index: place }));
            stack.extend(item.items(file).into_iter().rev().map(|(item, place)| (item, Some(id), place)));
        }
        index
    }

    pub fn id(&self, item: Item) -> Option<ItemId> {
        self.ids.get(&item).copied()
    }

    pub fn item(&self, id: ItemId) -> Option<Item> {
        self.items.get(&id).map(|(item, _)| *item)
    }

    pub fn place(&self, id: ItemId) -> Option<Place> {
        self.items.get(&id).map(|(_, place)| *place)
    }

    /// The item that one is in, and the index there.
    pub fn parent(&self, id: ItemId) -> Option<(Item, usize)> {
        let place = self.place(id)?;
        Some((self.item(place.parent?)?, place.index))
    }

    /// The ids of items, without those that aren't there.
    pub fn ids(&self, items: impl IntoIterator<Item = Item>) -> Vec<ItemId> {
        items.into_iter().filter_map(|item| self.id(item)).collect()
    }
}

/// The nodes with states: the root of a file, or those that it lists.
pub(super) fn roots(file: &Fxr1) -> Vec<NodeId> {
    let Some(root) = file.root else { return Vec::new() };
    let nodes = match file.nodes.get(root) {
        Some(Node::EffectCreateNode134 { nodes, .. }) => nodes.iter().copied().flatten().collect(),
        _ => vec![root],
    };
    nodes.into_iter().filter(|&id| states_of(file, id).is_some()).collect()
}

pub(super) fn states_of(file: &Fxr1, root: NodeId) -> Option<&Vec<StateId>> {
    match file.nodes.get(root)? {
        Node::EffectCreateNode133 { states, .. } => Some(states),
        _ => None,
    }
}
