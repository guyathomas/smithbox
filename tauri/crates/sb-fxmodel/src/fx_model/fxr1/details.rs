//! What the texts of the comparison leave out.

use super::describe::NodeAction;
use super::index::{roots, states_of, Item};
use super::sequence::Ticks;
use super::stored::{Number, Stored};
use super::values::{nodes_of, unwrapped};
use super::Fxr1Effect;
use crate::fx_model::{dotnet, ItemId};
use sb_fx::fxr1::{Container, Fxr1, Node, NodeId, Record};
use std::fmt::Display;

impl Fxr1Effect {
    pub(super) fn describe_details(&self, id: ItemId) -> Vec<(String, String)> {
        let details = match self.index.item(id) {
            Some(Item::Node(id)) => self.file.nodes.get(id).and_then(node_header).map(|text| ("Header".into(), text)),
            Some(Item::Exit(_)) => self.target_elsewhere(id).map(|text| ("Target".into(), text)),
            Some(item) => {
                return self.node_action(item).map_or(Vec::new(), |action| self.action_details(item, &action))
            }
            None => None,
        };
        details.into_iter().collect()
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

    fn action_details(&self, item: Item, action: &NodeAction) -> Vec<(String, String)> {
        let mut details = Vec::new();
        let container = action.container.and_then(|id| self.file.containers.get(id));
        let call = match item {
            Item::Call(id) => self.file.nodes.get(id).and_then(node_header),
            _ => None,
        };
        let record = container.and_then(|container| self.file.records.get(container.record?));
        let header = [call, container.map(|c| container_header(c, record))];
        details.push(("Header".into(), header.into_iter().flatten().collect::<Vec<_>>().join(" ")));

        for (i, id) in nodes_of(&self.file, action.container).iter().enumerate() {
            let Some(id) = id.and_then(|id| unwrapped(&self.file, id)) else { continue };
            let name = action.name_of(i);
            let texts = [("Exact", exact_ints(&self.file, id)), ("Rest", rest(&self.file, id))];
            let texts = texts.into_iter().filter_map(|(what, text)| Some((format!("{i} {name}/{what}"), text?)));
            details.extend(texts);
        }
        details
    }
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
        Node::EffectCreateNode134 { unk, .. }
        | Node::ContainerNode { unk, .. }
        | Node::EffectCallNode { unk, .. }
        | Node::ActionCallNode { unk, .. } => unk.to_string(),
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

/// The ints of a value, if they are shown rounded: those of a sequence, whose curve only has floats, and those of a
/// pair, which the comparison writes with nine digits.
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
    let is_rounded = |&int: &i32| f64::from(int as f32) != f64::from(int);
    ints.iter().any(is_rounded).then(|| joined(ints))
}

/// The numbers of a node that aren't a part of the value it is shown as.
fn rest(file: &Fxr1, id: NodeId) -> Option<String> {
    let floats = |floats: &[f32]| Some(joined(floats.iter().map(|&float| dotnet::g9(float.into()))));
    match file.nodes.get(id)? {
        Node::ColorNode15 { unk, .. } | Node::Color2Node83 { unk, .. } => Some(unk.to_string()),
        Node::RangedFloat3SequenceNode { ticks, .. } => floats(&[ticks.min, ticks.max]),
        Node::RangedColor3SequenceNode { ticks, .. } => floats(&ticks.range),
        Node::FloatSequenceNodeNode91 { node, .. } | Node::FloatSequenceNodeNode95 { node, .. } => {
            Some(node.and_then(|id| file.nodes.get(id)).map_or("none".into(), brief))
        }
        _ => None,
    }
}

/// The type of a node and its numbers.
fn brief(node: &Node) -> String {
    let mut copy = node.clone();
    let numbers = match Stored::of_node(&mut copy) {
        Stored::Numbers(_, numbers) => numbers.iter().map(Number::get).collect(),
        Stored::Argument { r#type, index } => vec![index.into(), r#type.into()],
        Stored::Sequence(sequence) => {
            let keys = sequence.curve().keyframes.into_iter();
            keys.flat_map(|key| [vec![key.position], key.value].concat()).map(f64::from).collect()
        }
        _ => Vec::new(),
    };
    joined([node.type_id().to_string()].into_iter().chain(numbers.into_iter().map(dotnet::g9)))
}
