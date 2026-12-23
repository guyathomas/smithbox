//! What an effect has, and the model of it as lines of text, as the C# generator writes it.

use crate::older::text::{action, add_with_calls, called, expression};
use crate::shared_text::joined;
use sb_fxmodel::fx_model::{FxContent, FxEffect, FxNode, ItemId};
use std::collections::HashSet;

/// All nodes, each once and before those below it.
pub fn nodes(effect: &FxEffect) -> Vec<FxNode> {
    let mut seen = HashSet::new();
    let mut nodes = Vec::new();
    let mut stack = Vec::from_iter(effect.root());
    while let Some(id) = stack.pop() {
        if seen.insert(id) {
            let node = effect.node(id).unwrap();
            stack.extend(node.children.iter().rev());
            nodes.push(node);
        }
    }
    nodes
}

/// All actions, each once and before those that it calls.
pub fn actions(effect: &FxEffect) -> Vec<ItemId> {
    let mut actions = Vec::new();
    for node in nodes(effect) {
        let of_states = node.states.iter().flatten().flat_map(|state| &state.actions);
        node.actions.iter().chain(of_states).for_each(|&id| add_with_calls(effect, id, &mut actions));
    }
    actions
}

/// All exits, each once, with how many states it can lead to.
pub fn exits(effect: &FxEffect) -> Vec<(ItemId, usize)> {
    let mut exits = Vec::new();
    for states in nodes(effect).iter().filter_map(|node| node.states.as_ref()) {
        for exit in states.iter().flat_map(|state| &state.transitions) {
            if exits.iter().all(|&(id, _)| id != exit.id) {
                exits.push((exit.id, states.len()));
            }
        }
    }
    exits
}

pub fn effect(effect: &FxEffect) -> Vec<String> {
    let mut lines = vec![format!("effect {:?} {} {}", effect.format(), effect.effect_id(), effect.states().len())];
    let mut done = Vec::new();
    let mut add_all = |lines: &mut Vec<String>, actions: &[ItemId]| {
        for &id in actions {
            let count = done.len();
            add_with_calls(effect, id, &mut done);
            lines.push(format!("has {} {}", effect.action(id).unwrap().type_id, done.len() - count));
            lines.extend(done[count..].iter().flat_map(|&id| action(effect, id)));
        }
    };
    for node in nodes(effect) {
        let children: Vec<i32> = node.children.iter().map(|&id| effect.node(id).unwrap().type_id).collect();
        lines.push(format!("node {:?} {} {}", node.kind, node.type_id, joined(&children, ",")));
        add_all(&mut lines, &node.actions);
        let states = node.states.unwrap_or_default();
        for state in &states {
            lines.push(format!("state {}", state.index));
            for exit in &state.transitions {
                assert!(exit.is_editable);
                let condition = expression(&exit.condition);
                lines.push(format!("exit {} {} {condition}", exit.target_state, states.len()));
            }
            add_all(&mut lines, &state.actions);
        }
    }
    lines
}

/// Whether an action calls something that is wrapped, which C# doesn't see as a call.
pub fn has_wrapped_call(effect: &FxEffect) -> bool {
    actions(effect).into_iter().any(|id| {
        let values = effect.values(id).unwrap();
        values.iter().any(|value| !matches!(value.content, FxContent::Call(_)) && called(value).is_some())
    })
}

/// Whether a node is twice among those of an action.
pub fn has_twin(effect: &FxEffect) -> bool {
    let FxEffect::Fxr1(fxr1) = effect else { panic!() };
    let mut containers = fxr1.file().containers.iter();
    containers.any(|(_, container)| container.nodes.iter().collect::<HashSet<_>>().len() < container.nodes.len())
}
