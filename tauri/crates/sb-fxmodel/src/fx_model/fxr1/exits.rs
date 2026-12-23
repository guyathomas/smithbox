//! The conditions of the exits, whose shape can't be changed, only what is in their parts.

use super::index::states_of;
use super::{no_such_item, Fxr1Effect};
use crate::fx_model::{FxExpression, FxExpressionKind as Kind, ItemId};
use sb_fx::fxr1::{Fxr1, Node, NodeId};
use sb_io::{Error, Result};
use std::collections::HashSet;

const COMPARISONS: [&str; 6] = ["==", "!=", "<", "<=", ">", ">="];
const LOGIC: [&str; 2] = ["&&", "||"];

/// How deep a condition is shown, and how many parts it can have. Only a damaged file has more, since a node of it can
/// be in several places.
const MAX_DEPTH: usize = 128;
const MAX_PARTS: usize = 1024;

pub(super) fn describe(file: &Fxr1, condition: Option<NodeId>) -> FxExpression {
    Describer { file, above: Vec::new(), count: 0 }.describe(condition)
}

struct Describer<'a> {
    file: &'a Fxr1,
    above: Vec<NodeId>,
    count: usize,
}

impl Describer<'_> {
    fn describe(&mut self, id: Option<NodeId>) -> FxExpression {
        let unknown = |index| FxExpression { index, ..expression(Kind::Unknown) };
        let Some((id, node)) = id.and_then(|id| Some((id, self.file.nodes.get(id)?))) else { return unknown(-1) };
        self.count += 1;
        if self.above.contains(&id) || self.above.len() >= MAX_DEPTH || self.count > MAX_PARTS {
            return unknown(node.type_id());
        }
        self.above.push(id);
        let operands = operands(node).into_iter().map(|operand| self.describe(operand)).collect::<Vec<_>>();
        self.above.pop();

        if let Some(operator) = operator(node) {
            let kind = match operator {
                "&&" => Kind::And,
                "||" => Kind::Or,
                _ => Kind::Compare,
            };
            return FxExpression {
                operators: alternatives(operator),
                is_editable: true,
                ..fixed(kind, operator, operands)
            };
        }
        match node {
            Node::IntNode111 { value } => {
                FxExpression { value: Some((*value).into()), is_editable: true, ..expression(Kind::Constant) }
            }
            Node::UnkIndexedValueNode114 { r#type, index } => {
                argument(Kind::ArgumentA, (*index).into(), (*r#type).into())
            }
            Node::UnkIndexedValueNode115 { r#type, index } => {
                argument(Kind::ArgumentB, (*index).into(), (*r#type).into())
            }
            Node::NodeNode128 { .. } => FxExpression { operands, ..expression(Kind::Not) },
            Node::EmptyNode112 {} => expression(Kind::CurrentTick),
            Node::EmptyNode113 {} => expression(Kind::TotalTick),
            Node::EmptyNode129 {} => expression(Kind::ChildExists),
            Node::EmptyNode130 {} => expression(Kind::ParentExists),
            Node::EmptyNode131 {} => expression(Kind::DistanceFromCamera),
            Node::EmptyNode132 {} => expression(Kind::EmittersStopped),
            _ => packed(node).unwrap_or_else(|| unknown(node.type_id())),
        }
    }
}

fn expression(kind: Kind) -> FxExpression {
    let (operator, value, index, operands, operators) = (None, None, 0, Vec::new(), &[][..]);
    FxExpression { kind, operator, value, index, operands, operators, is_editable: false }
}

/// An expression whose operator can't be changed.
fn fixed(kind: Kind, operator: &'static str, operands: Vec<FxExpression>) -> FxExpression {
    FxExpression { operator: Some(operator), operands, ..expression(kind) }
}

fn argument(kind: Kind, index: i32, unknown: i32) -> FxExpression {
    FxExpression { index, value: Some(unknown.into()), is_editable: true, ..expression(kind) }
}

/// The types of condition that stand for a whole one, of which only the arguments can be changed.
fn packed(node: &Node) -> Option<FxExpression> {
    let zero = || FxExpression { value: Some(0.0), ..expression(Kind::Constant) };
    let compare = |operator, a, b| fixed(Kind::Compare, operator, vec![a, b]);
    let distance = |operator, index: &i32| {
        compare(operator, expression(Kind::DistanceFromCamera), argument(Kind::ArgumentA, *index, 1))
    };
    Some(match node {
        Node::EmptyNode136 {} => compare("==", expression(Kind::ChildExists), zero()),
        Node::FxNode137 { unk1: unknown, unk2: time, unk3: orphan } => {
            let time = || argument(Kind::ArgumentB, *time, *unknown);
            let is_over = vec![compare(">=", expression(Kind::TotalTick), time()), compare(">=", time(), zero())];
            let has_no_parent =
                FxExpression { operands: vec![expression(Kind::ParentExists)], ..expression(Kind::Not) };
            let is_orphan = vec![argument(Kind::ArgumentA, *orphan, *unknown), has_no_parent];
            fixed(Kind::Or, "||", vec![fixed(Kind::And, "&&", is_over), fixed(Kind::And, "&&", is_orphan)])
        }
        Node::FxNode138 { unk1 } => distance("<", unk1),
        Node::FxNode139 { unk1 } => distance(">", unk1),
        Node::FxNode140 { unk1, unk2 } => fixed(Kind::Or, "||", vec![distance("<", unk1), distance(">", unk2)]),
        _ => return None,
    })
}

/// The nodes that are the operands of one.
fn operands(node: &Node) -> Vec<Option<NodeId>> {
    if let Some((_, a, b)) = binary(node) {
        return vec![a, b];
    }
    match node {
        Node::NodeNode128 { node } => vec![*node],
        _ => Vec::new(),
    }
}

fn operator(node: &Node) -> Option<&'static str> {
    binary(node).map(|(operator, ..)| operator)
}

fn binary(node: &Node) -> Option<(&'static str, Option<NodeId>, Option<NodeId>)> {
    Some(match node {
        Node::Node2Node120 { node1, node2 } => (">=", *node1, *node2),
        Node::Node2Node121 { node1, node2 } => (">", *node1, *node2),
        Node::Node2Node122 { node1, node2 } => ("<=", *node1, *node2),
        Node::Node2Node123 { node1, node2 } => ("<", *node1, *node2),
        Node::Node2Node124 { node1, node2 } => ("==", *node1, *node2),
        Node::Node2Node125 { node1, node2 } => ("!=", *node1, *node2),
        Node::Node2Node126 { node1, node2 } => ("&&", *node1, *node2),
        Node::Node2Node127 { node1, node2 } => ("||", *node1, *node2),
        _ => return None,
    })
}

fn new_binary(operator: &str, node1: Option<NodeId>, node2: Option<NodeId>) -> Option<Node> {
    Some(match operator {
        ">=" => Node::Node2Node120 { node1, node2 },
        ">" => Node::Node2Node121 { node1, node2 },
        "<=" => Node::Node2Node122 { node1, node2 },
        "<" => Node::Node2Node123 { node1, node2 },
        "==" => Node::Node2Node124 { node1, node2 },
        "!=" => Node::Node2Node125 { node1, node2 },
        "&&" => Node::Node2Node126 { node1, node2 },
        "||" => Node::Node2Node127 { node1, node2 },
        _ => return None,
    })
}

/// The operators that one can be changed to.
fn alternatives(operator: &str) -> &'static [&'static str] {
    if LOGIC.contains(&operator) {
        &LOGIC
    } else {
        &COMPARISONS
    }
}

/// The nodes of a condition, each once, without what isn't one.
pub(super) fn nodes(file: &Fxr1, condition: Option<NodeId>) -> Vec<NodeId> {
    let mut seen = HashSet::new();
    let mut nodes = Vec::new();
    let mut stack: Vec<NodeId> = condition.into_iter().collect();
    while let Some(id) = stack.pop() {
        let node = file.nodes.get(id).filter(|node| matches!(node.type_id(), 111..=132 | 136..=140));
        if let Some(node) = node.filter(|_| seen.insert(id)) {
            nodes.push(id);
            stack.extend(operands(node).into_iter().flatten());
        }
    }
    nodes
}

fn other_part() -> Error {
    Error::invalid_operation("The condition doesn't have this part, or it is of another kind")
}

impl Fxr1Effect {
    pub(super) fn change_target(&mut self, exit: ItemId, state: usize) -> Result<()> {
        let id = self.exit_id(exit).ok_or_else(no_such_item)?;
        let states = self.root_of_exit(exit).and_then(|root| states_of(&self.file, root)).ok_or_else(no_such_item)?;
        let target = states.get(state).copied();
        let target = target.ok_or_else(|| Error::invalid_operation(format!("There is no state {state}")))?;
        self.file.transitions.get_mut(id).ok_or_else(no_such_item)?.target_state = Some(target);
        Ok(())
    }

    /// The node that a part of a condition is, or that it belongs to if it is a part of a packed one, and the indices
    /// that are left then.
    fn find_part<'a>(&self, exit: ItemId, part: &'a [usize]) -> Result<(NodeId, &'a [usize])> {
        let id = self.exit_id(exit).ok_or_else(no_such_item)?;
        let mut node = self.file.transitions.get(id).and_then(|exit| exit.evaluator_node).ok_or_else(other_part)?;
        for (i, &index) in part.iter().enumerate() {
            match self.file.nodes.get(node).map(operands).unwrap_or_default().get(index) {
                Some(operand) => node = operand.ok_or_else(other_part)?,
                None => return Ok((node, &part[i..])),
            }
        }
        Ok((node, &[]))
    }

    /// As [`Self::find_part`], but fails if the part isn't shown or is of another kind.
    fn find_editable<'a>(&self, exit: ItemId, part: &'a [usize], kinds: &[Kind]) -> Result<(NodeId, &'a [usize])> {
        let shown = self.describe_exit(exit).ok_or_else(no_such_item)?.condition;
        let shown = part.iter().try_fold(&shown, |expression, &index| expression.operands.get(index));
        if !shown.is_some_and(|shown| kinds.contains(&shown.kind)) {
            return Err(other_part());
        }
        self.find_part(exit, part)
    }

    /// Puts a new node in the place of the part. Where else the old one is used, it stays.
    pub(super) fn change_operator(&mut self, exit: ItemId, part: &[usize], wanted: &str) -> Result<()> {
        let (node, _) = self.find_editable(exit, part, &[Kind::Compare, Kind::And, Kind::Or])?;
        let (old, a, b) = self.file.nodes.get(node).and_then(binary).ok_or_else(other_part)?;
        if old == wanted {
            return Ok(());
        }
        let new = Some(wanted).filter(|wanted| alternatives(old).contains(wanted));
        let new = new.and_then(|wanted| new_binary(wanted, a, b));
        let new = new.ok_or_else(|| Error::invalid_operation(format!("The operator can't be changed to {wanted}")))?;
        let new = Some(self.file.nodes.push(new));

        let Some((&index, above)) = part.split_last() else {
            let exit = self.exit_id(exit).ok_or_else(no_such_item)?;
            self.file.transitions.get_mut(exit).ok_or_else(no_such_item)?.evaluator_node = new;
            return Ok(());
        };
        let (above, _) = self.find_part(exit, above)?;
        let node = self.file.nodes.get_mut(above).ok_or_else(other_part)?;
        *operand_mut(node, index).ok_or_else(other_part)? = new;
        Ok(())
    }

    pub(super) fn change_constant(&mut self, exit: ItemId, part: &[usize], new: i32) -> Result<()> {
        let (node, _) = self.find_editable(exit, part, &[Kind::Constant])?;
        let Some(Node::IntNode111 { value }) = self.file.nodes.get_mut(node) else { return Err(other_part()) };
        *value = new;
        Ok(())
    }

    /// As in C#, numbers that don't fit keep their low bits, and the unknown number of a distance can't be changed.
    pub(super) fn change_argument(&mut self, exit: ItemId, part: &[usize], new: i32, unknown: i32) -> Result<()> {
        let (node, inside) = self.find_editable(exit, part, &[Kind::ArgumentA, Kind::ArgumentB])?;
        match self.file.nodes.get_mut(node).ok_or_else(other_part)? {
            Node::UnkIndexedValueNode114 { r#type, index } | Node::UnkIndexedValueNode115 { r#type, index } => {
                (*r#type, *index) = (unknown as i16, new as i16);
            }
            Node::FxNode137 { unk1, unk2: time, unk3: orphan } => {
                *unk1 = unknown;
                *if inside.first() == Some(&0) { time } else { orphan } = new;
            }
            Node::FxNode140 { unk1: _, unk2 } if inside.first() == Some(&1) => *unk2 = new,
            Node::FxNode138 { unk1 } | Node::FxNode139 { unk1 } | Node::FxNode140 { unk1, .. } => *unk1 = new,
            _ => return Err(other_part()),
        }
        Ok(())
    }
}

fn operand_mut(node: &mut Node, index: usize) -> Option<&mut Option<NodeId>> {
    match node {
        Node::Node2Node120 { node1, node2 }
        | Node::Node2Node121 { node1, node2 }
        | Node::Node2Node122 { node1, node2 }
        | Node::Node2Node123 { node1, node2 }
        | Node::Node2Node124 { node1, node2 }
        | Node::Node2Node125 { node1, node2 }
        | Node::Node2Node126 { node1, node2 }
        | Node::Node2Node127 { node1, node2 } => [node1, node2].into_iter().nth(index),
        Node::NodeNode128 { node } if index == 0 => Some(node),
        _ => None,
    }
}
