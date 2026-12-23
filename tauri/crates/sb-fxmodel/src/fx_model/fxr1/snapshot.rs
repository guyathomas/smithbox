use super::index::Item;
use super::values::nodes_of;
use super::{exits, no_such_item, Fxr1Effect};
use crate::fx_model::ItemId;
use sb_fx::fxr1::{ActionData, ContainerId, Fxr1, Modifier, Node, NodeId, Transition};
use sb_io::{Error, Result};
use std::collections::HashSet;

/// An action or exit as it was.
#[derive(Debug, Clone)]
pub struct Fxr1Snapshot {
    id: ItemId,
    contents: Contents,
}

#[derive(Debug, Clone)]
enum Contents {
    /// The values of an action, with the list they are in, which must still be the same.
    Nodes {
        list: Vec<Option<(NodeId, i32)>>,
        nodes: Vec<(NodeId, Node)>,
    },
    Data(ActionData),
    Modifier(Modifier),
    /// An exit and the nodes of its condition. Those that took the place of others since are left out of the file then.
    Exit {
        exit: Transition,
        nodes: Vec<(NodeId, Node)>,
    },
}

/// The nodes that are the values of an action, and those that are wrapped in them. Of a call that is only the node, not
/// the values that it calls with.
fn values(file: &Fxr1, container: Option<ContainerId>) -> Vec<NodeId> {
    let mut seen = HashSet::new();
    let mut nodes = Vec::new();
    for &id in nodes_of(file, container) {
        let mut next = id;
        while let Some(id) = next.filter(|&id| seen.insert(id)) {
            nodes.push(id);
            next = match file.nodes.get(id) {
                Some(Node::FloatWrapNode82 { node, .. } | Node::ColorWrapNode84 { node, .. }) => *node,
                _ => None,
            };
        }
    }
    nodes
}

/// The nodes of a container with their types.
fn typed_list(file: &Fxr1, container: Option<ContainerId>) -> Vec<Option<(NodeId, i32)>> {
    let typed = |&id: &Option<NodeId>| Some((id?, file.nodes.get(id?)?.type_id()));
    nodes_of(file, container).iter().map(typed).collect()
}

fn copies(file: &Fxr1, ids: Vec<NodeId>) -> Vec<(NodeId, Node)> {
    ids.into_iter().filter_map(|id| Some((id, file.nodes.get(id)?.clone()))).collect()
}

impl Fxr1Effect {
    pub(super) fn take_snapshot(&self, id: ItemId) -> Option<Fxr1Snapshot> {
        let file = &self.file;
        let contents = match self.index.item(id)? {
            Item::Data(id) => Contents::Data(file.action_data.get(id)?.clone()),
            Item::Modifier(id) => Contents::Modifier(file.modifiers.get(id)?.clone()),
            Item::Exit(id) => {
                let exit = file.transitions.get(id)?.clone();
                let nodes = copies(file, exits::nodes(file, exit.evaluator_node).parts);
                Contents::Exit { exit, nodes }
            }
            Item::Node(_) | Item::State(_) => return None,
            item => {
                let container = self.node_action(item)?.container;
                Contents::Nodes { list: typed_list(file, container), nodes: copies(file, values(file, container)) }
            }
        };
        Some(Fxr1Snapshot { id, contents })
    }

    pub(super) fn restore_snapshot(&mut self, snapshot: &Fxr1Snapshot) -> Result<()> {
        let item = self.index.item(snapshot.id).ok_or_else(no_such_item)?;
        let nodes = match (&snapshot.contents, item) {
            (Contents::Data(data), Item::Data(id)) => {
                self.file.action_data.get_mut(id).ok_or_else(no_such_item)?.clone_from(data);
                return Ok(());
            }
            (Contents::Modifier(modifier), Item::Modifier(id)) => {
                self.file.modifiers.get_mut(id).ok_or_else(no_such_item)?.clone_from(modifier);
                return Ok(());
            }
            (Contents::Exit { exit, nodes }, Item::Exit(id)) => {
                let is_known = |state| self.index.id(Item::State(state)).is_some();
                let current = self.file.transitions.get_mut(id).ok_or_else(no_such_item)?;
                if exit.target_state != current.target_state && !exit.target_state.is_none_or(is_known) {
                    return Err(Error::invalid_operation("The state that the exit led to isn't there any more"));
                }
                current.clone_from(exit);
                // An effect that was put back doesn't have those that a later change of an operator has made
                let count = nodes.iter().map(|(id, _)| id.index() + 1).max().unwrap_or(0);
                while self.file.nodes.len() < count {
                    self.file.nodes.push(Node::EmptyNode112 {});
                }
                nodes
            }
            (Contents::Nodes { list, nodes }, item) => {
                let container = self.node_action(item).ok_or_else(no_such_item)?.container;
                if typed_list(&self.file, container) != *list {
                    return Err(Error::invalid_operation(
                        "The action has other values than when the snapshot was taken",
                    ));
                }
                nodes
            }
            _ => return Err(no_such_item()),
        };
        for (id, node) in nodes {
            // A changed operator is a new node, which an effect that was replaced with an earlier one doesn't have
            while self.file.nodes.get(*id).is_none() {
                self.file.nodes.push(node.clone());
            }
            self.file.nodes[*id].clone_from(node);
        }
        Ok(())
    }
}
