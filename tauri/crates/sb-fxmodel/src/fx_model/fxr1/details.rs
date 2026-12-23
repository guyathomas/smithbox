//! What the texts of the comparison leave out.

use super::describe::{node_kind, NodeAction};
use super::index::{is_call, roots, states_of, Item};
use super::part::Fxr1Part;
use super::sequence::Ticks;
use super::stored::Stored;
use super::values::nodes_of;
use super::{exits, records, Fxr1Effect};
use crate::fx_model::{dotnet, older, FxContent, FxNodeKind, ItemId};
use sb_fx::fxr1::{ActionDataId, Container, Fxr1, Node, NodeId, ObjectId, Record};
use std::fmt::Display;

impl Fxr1Effect {
    pub(super) fn describe_details(&self, id: ItemId) -> Vec<(String, String)> {
        let details = match self.index.item(id) {
            Some(Item::Node(node)) => self.node_details(node),
            Some(Item::Data(data)) => vec![("Rest", self.hidden_values(data))],
            Some(Item::Exit(_)) => vec![("Target", self.target_elsewhere(id)), ("Rest", self.rest_of_condition(id))],
            Some(item) => {
                return self.node_action(item).map_or(Vec::new(), |action| self.action_details(item, &action))
            }
            None => Vec::new(),
        };
        details.into_iter().filter_map(|(name, text)| Some((name.into(), text?))).collect()
    }

    fn node_details(&self, id: NodeId) -> Vec<(&'static str, Option<String>)> {
        let Fxr1 { version, unk1, unk2, root, .. } = self.file;
        // The second is where something is in a v2 file
        let file = if version == 2 { unk1.to_string() } else { joined([unk1, unk2]) };
        let node = self.file.nodes.get(id);
        let is_unknown = node.is_some_and(|node| node_kind(node) == FxNodeKind::Unknown);
        vec![
            ("File", (root == Some(id)).then_some(file)),
            ("Header", node.and_then(node_header)),
            ("Rest", is_unknown.then(|| contents(&self.file, id))),
        ]
    }

    /// The state that an exit leads to, if it is of another root than its own.
    fn target_elsewhere(&self, exit: ItemId) -> Option<String> {
        let target = self.file.transitions.get(self.exit_id(exit)?)?.target_state?;
        let root = self.root_of_exit(exit)?;
        if states_of(&self.file, root)?.contains(&target) {
            return None;
        }
        let roots = roots(&self.file).into_iter().enumerate();
        let mut places = roots
            .filter_map(|(i, root)| Some((i, states_of(&self.file, root)?.iter().position(|&state| state == target)?)));
        Some(places.next().map_or("not in a root".into(), |(root, state)| format!("root {root} state {state}")))
    }

    /// The nodes in a condition that aren't a part of one.
    fn rest_of_condition(&self, exit: ItemId) -> Option<String> {
        let exit = self.file.transitions.get(self.exit_id(exit)?)?;
        let others = exits::nodes(&self.file, exit.evaluator_node).others;
        (!others.is_empty()).then(|| joined(others.into_iter().map(|id| contents(&self.file, id))))
    }

    /// The numbers of action data that are only shown for DS1R, but that a file of DS1 has too.
    fn hidden_values(&self, id: ActionDataId) -> Option<String> {
        let mut data = self.file.action_data.get(id).filter(|_| !self.file.wide)?.clone();
        let values = records::ds1r_values(&mut data).into_iter().filter_map(|value| match value.stored.content() {
            FxContent::Numbers(numbers) if numbers.iter().any(|&number| number != 0.0) => {
                Some(format!("{} {}", value.name, joined(numbers)))
            }
            _ => None,
        });
        Some(joined(values)).filter(|text| !text.is_empty())
    }

    fn action_details(&self, item: Item, action: &NodeAction) -> Vec<(String, String)> {
        let mut details = Vec::new();
        let container = action.container.and_then(|id| self.file.containers.get(id));
        let call = match item {
            Item::Call(id) => self.file.nodes.get(id).and_then(node_header),
            _ => None,
        };
        let record = container.and_then(|container| self.file.records.get(container.record?));
        let header = [call, container.map(|c| container_header(c, record))];
        details.push(("Header".into(), joined(header.into_iter().flatten())));

        for (i, id) in nodes_of(&self.file, action.container).iter().enumerate() {
            let Some(id) = id.and_then(|id| innermost(&self.file, id)) else { continue };
            let name = action.name_of(i);
            let texts = [("Exact", exact_ints(&self.file, id)), ("Rest", self.rest_of_value(id))];
            let texts = texts.into_iter().filter_map(|(what, text)| Some((format!("{i} {name}/{what}"), text?)));
            details.extend(texts);
        }
        details
    }

    /// What a node has that isn't a part of the value it is shown as.
    fn rest_of_value(&self, id: NodeId) -> Option<String> {
        let file = &self.file;
        let floats = |floats: &[f32]| Some(joined(floats.iter().map(|&float| dotnet::g9(float.into()))));
        match file.nodes.get(id)? {
            Node::ColorNode15 { unk, .. } | Node::Color2Node83 { unk, .. } => Some(unk.to_string()),
            Node::RangedFloat3SequenceNode { ticks, .. } => floats(&[ticks.min, ticks.max]),
            Node::RangedColor3SequenceNode { ticks, .. } => floats(&ticks.range),
            Node::FloatSequenceNodeNode91 { node, .. } | Node::FloatSequenceNodeNode95 { node, .. } => {
                Some(node.map_or("none".into(), |id| contents(file, id)))
            }
            node => {
                let has_value = !matches!(Stored::of_node(&mut node.clone()), Stored::Other | Stored::Wrapper { .. });
                // The others that are items have their own texts
                let is_item = is_call(file, id) || self.index.id(Item::Node(id)).is_some();
                (!has_value && !is_item).then(|| contents(file, id))
            }
        }
    }
}

/// The node that a wrapper is around, or that another one in it is. An empty wrapper is itself, as any other node is.
fn innermost(file: &Fxr1, mut id: NodeId) -> Option<NodeId> {
    for _ in 0..=super::values::MAX_WRAPPERS {
        match file.nodes.get(id)? {
            Node::FloatWrapNode82 { node: Some(node), .. } | Node::ColorWrapNode84 { node: Some(node), .. } => {
                id = *node
            }
            _ => return Some(id),
        }
    }
    None
}

/// A node and all that it refers to.
fn contents(file: &Fxr1, id: NodeId) -> String {
    Fxr1Part::with_targets(file, ObjectId::Node(id)).map_or("(not there)".into(), Fxr1Part::into_text)
}

fn joined<T: Display>(items: impl IntoIterator<Item = T>) -> String {
    items.into_iter().map(|item| item.to_string()).collect::<Vec<_>>().join(" ")
}

/// The unknown numbers of a node that has an effect, an action or a container.
fn node_header(node: &Node) -> Option<String> {
    Some(match node {
        Node::EffectCreateNode133 { v2_unk10, v2_unk18, v2_unk20, unk, .. } => {
            joined([unk, v2_unk10, v2_unk18, v2_unk20])
        }
        // Its list can have empty places, which aren't shown as nodes
        Node::EffectCreateNode134 { unk, nodes, .. } => {
            let empty = nodes.iter().enumerate().filter(|(_, node)| node.is_none());
            joined([unk.to_string()].into_iter().chain(empty.map(|(i, _)| format!("empty {i}"))))
        }
        Node::ContainerNode { unk, .. } | Node::EffectCallNode { unk, .. } | Node::ActionCallNode { unk, .. } => {
            unk.to_string()
        }
        _ => return None,
    })
}

fn container_header(container: &Container, record: Option<&Record>) -> String {
    let Container { unk_flag1, unk_flag2, unk_flag3, v2_count2, v2_unk10, v2_unk14, .. } = container;
    let record = record.map_or(String::new(), |record| {
        let bytes = record.data.iter().map(|byte| format!("{byte:02x}"));
        format!(" {}", bytes.collect::<String>())
    });
    joined([unk_flag1, unk_flag2, unk_flag3]) + " " + &joined([v2_count2, v2_unk10, v2_unk14]) + &record
}

/// The ints of a value, if they are shown rounded.
fn exact_ints(file: &Fxr1, id: NodeId) -> Option<String> {
    let ints: Vec<i32> = match file.nodes.get(id)?.clone() {
        Node::Int2Node { x, y } => vec![x, y],
        mut node => match Stored::of_node(&mut node) {
            Stored::Sequence(sequence) => match sequence.ticks {
                Ticks::Int(ticks) => ticks.iter().map(|tick| tick.value).collect(),
                _ => return None,
            },
            _ => return None,
        },
    };
    older::exact_ints(&ints)
}
