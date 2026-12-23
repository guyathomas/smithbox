//! The items as every format has them.

use super::index::{calls, children, containers, roots, states_of, Item};
use super::values::nodes_of;
use super::{exits, records, Fxr1Effect};
use crate::fx_model::{FxAction, FxActionRole, FxNode, FxNodeKind, FxState, FxTransition, ItemId};
use sb_fx::ffxdlse::{ActionDef, ParamDef, Slots};
use sb_fx::fxr1::{ContainerId, Node, NodeId, StateId, TransitionId};

/// An action whose values are the nodes of a container, with what is known of it.
pub(super) struct NodeAction<'a> {
    pub type_id: i32,
    pub role: FxActionRole,
    pub target_effect: Option<i32>,
    pub def: Option<&'a ActionDef>,
    /// Its layout, for as many values as it has.
    pub slots: Option<Slots<'a>>,
    pub container: Option<ContainerId>,
}

impl NodeAction<'_> {
    pub fn param_def(&self, index: usize) -> Option<&ParamDef> {
        self.slots.as_ref()?.get(index)
    }

    pub fn name_of(&self, index: usize) -> String {
        self.param_def(index).and_then(|def| def.name.clone()).unwrap_or_else(|| format!("param{index:02}"))
    }
}

impl Fxr1Effect {
    /// None for an item that isn't an action, or is a record.
    pub(super) fn node_action(&self, item: Item) -> Option<NodeAction<'_>> {
        let mut action = NodeAction {
            type_id: 0,
            role: FxActionRole::Action,
            target_effect: None,
            def: None,
            slots: None,
            container: None,
        };
        match item {
            Item::Action(id) => {
                let found = self.file.actions.get(id)?;
                (action.type_id, action.container) = (found.action_type, Some(found.container));
                action.def = self.schema.actions.get(&action.type_id);
            }
            Item::Call(id) => match self.file.nodes.get(id)? {
                Node::ActionCallNode { action_type, container, .. } => {
                    (action.type_id, action.container) = (*action_type, *container);
                    action.def = self.schema.actions.get(action_type);
                }
                Node::EffectCallNode { effect_id, container, .. } => {
                    (action.type_id, action.container) = (*effect_id, *container);
                    action.target_effect = Some(*effect_id);
                }
                _ => return None,
            },
            Item::Container(id) => {
                action.container = Some(id);
                let (parent, index) = self.index.parent(self.index.id(item)?)?;
                let Item::Node(parent) = parent else { return None };
                match self.file.nodes.get(parent)? {
                    Node::ContainerNode { node_type, .. } => action.type_id = *node_type,
                    _ => {
                        let number = index as u8 + 1;
                        action.type_id = -i32::from(number);
                        action.role = FxActionRole::EffectParams(number);
                        action.def = self.schema.effect_params.get(&format!("effect{number}"));
                    }
                }
            }
            _ => return None,
        }
        let count = nodes_of(&self.file, action.container).len();
        action.slots = action.def.and_then(|def| def.games.get(&self.game)).map(|layout| layout.for_count(count));
        Some(action)
    }

    /// Whether its layout has as many values, each of a type that is in its slot.
    fn is_typed(&self, action: &NodeAction) -> bool {
        let Some(slots) = &action.slots else { return false };
        let nodes = nodes_of(&self.file, action.container);
        let fits = |(i, id): (usize, &Option<NodeId>)| {
            let node = id.and_then(|id| self.file.nodes.get(id));
            node.zip(slots.get(i)).is_some_and(|(node, def)| def.types.contains(&node.type_id()))
        };
        slots.param_counts.iter().any(|&count| usize::try_from(count) == Ok(nodes.len()))
            && nodes.iter().enumerate().all(fits)
    }

    pub(super) fn describe_action(&self, id: ItemId) -> Option<FxAction> {
        let item = self.index.item(id)?;
        let record = match item {
            Item::Data(id) => self
                .file
                .action_data
                .get(id)
                .map(|data| (data.data.type_id(), records::data_name(&data.data), FxActionRole::ActionData)),
            Item::Modifier(id) => self
                .file
                .modifiers
                .get(id)
                .map(|modifier| (modifier.type_id(), records::modifier_name(modifier), FxActionRole::Modifier)),
            _ => None,
        };
        if let Some((type_id, name, role)) = record {
            let slot = records::slot(name);
            return Some(FxAction {
                id,
                type_id,
                name: Some(name).filter(|name| !name.is_empty()).map(String::from),
                slot: slot.map(String::from),
                is_appearance: slot == Some("Appearance"),
                description: None,
                has_layout: true,
                is_typed: true,
                calls: Vec::new(),
                target_effect: None,
                role,
            });
        }

        let action = self.node_action(item)?;
        // The schema's names for the lists of the effect are only its keys
        let named = action.def.filter(|_| action.role == FxActionRole::Action);
        let slot = named.map(|def| &def.category).filter(|category| !category.is_empty());
        let calls = calls(&self.file, action.container).into_iter().map(|(item, _)| item);
        Some(FxAction {
            id,
            type_id: action.type_id,
            name: named.map(|def| def.name.clone()),
            slot: slot.cloned(),
            is_appearance: slot.is_some_and(|slot| slot == "Appearance"),
            description: action.def.and_then(|def| def.desc.clone()),
            has_layout: action.slots.is_some(),
            is_typed: self.is_typed(&action),
            calls: self.index.ids(calls),
            target_effect: action.target_effect,
            role: action.role,
        })
    }

    pub(super) fn describe_node(&self, id: ItemId) -> Option<FxNode> {
        let Item::Node(node_id) = self.index.item(id)? else { return None };
        let node = self.file.nodes.get(node_id)?;
        Some(FxNode {
            id,
            kind: match node {
                Node::EffectCreateNode133 { .. } => FxNodeKind::Root,
                Node::EffectCreateNode134 { .. } => FxNodeKind::Roots,
                Node::ContainerNode { .. } => FxNodeKind::Container,
                _ => FxNodeKind::Unknown,
            },
            type_id: node.type_id(),
            children: self.index.ids(children(&self.file, node_id).into_iter().map(Item::Node)),
            actions: self.index.ids(containers(&self.file, node_id).into_iter().map(Item::Container)),
            configs: None,
            state_config_map: None,
            target_effect: None,
            states: match node {
                Node::EffectCreateNode133 { states, .. } => Some(self.describe_states(states)),
                _ => None,
            },
            resource_lists: Vec::new(),
        })
    }

    pub(super) fn describe_first_states(&self) -> Vec<FxState> {
        let first = roots(&self.file).first().and_then(|&root| states_of(&self.file, root));
        first.map_or(Vec::new(), |states| self.describe_states(states))
    }

    fn describe_states(&self, states: &[StateId]) -> Vec<FxState> {
        states.iter().filter_map(|&id| self.describe_state(self.index.id(Item::State(id))?)).collect()
    }

    pub(super) fn describe_state(&self, id: ItemId) -> Option<FxState> {
        let Item::State(state) = self.index.item(id)? else { return None };
        let state = self.file.states.get(state)?;
        let exits = self.index.ids(state.transitions.iter().map(|&id| Item::Exit(id)));
        Some(FxState {
            id,
            index: self.index.place(id)?.index,
            transitions: exits.into_iter().filter_map(|id| self.describe_exit(id)).collect(),
            actions: self.index.ids(state.actions.iter().map(|&id| Item::Action(id))),
        })
    }

    pub(super) fn describe_exit(&self, id: ItemId) -> Option<FxTransition> {
        let exit = self.file.transitions.get(self.exit_id(id)?)?;
        let target = exit.target_state.and_then(|target| self.index_in_root(id, target));
        Some(FxTransition {
            id,
            target_state: target.and_then(|index| i32::try_from(index).ok()).unwrap_or(-1),
            condition: exits::describe(&self.file, exit.evaluator_node),
            is_editable: true,
        })
    }

    pub(super) fn exit_id(&self, id: ItemId) -> Option<TransitionId> {
        match self.index.item(id)? {
            Item::Exit(id) => Some(id),
            _ => None,
        }
    }

    /// The root whose states an exit is in, and can lead to.
    pub(super) fn root_of_exit(&self, exit: ItemId) -> Option<NodeId> {
        self.root_of_state(self.index.place(exit)?.parent?)
    }

    pub(super) fn root_of_state(&self, state: ItemId) -> Option<NodeId> {
        match self.index.parent(state)?.0 {
            Item::Node(root) => Some(root),
            _ => None,
        }
    }

    /// The index of a state among those that an exit can lead to.
    fn index_in_root(&self, exit: ItemId, state: StateId) -> Option<usize> {
        let root = self.root_of_exit(exit)?;
        let (parent, index) = self.index.parent(self.index.id(Item::State(state))?)?;
        if parent == Item::Node(root) {
            return Some(index);
        }
        // A state that several roots have is found in the first one
        states_of(&self.file, root)?.iter().position(|&id| id == state)
    }
}
