//! What an effect uses: other effects, textures and models.

use super::{FxAction, FxContent, FxEffect, FxNode, FxState, ItemId};
use std::collections::{BTreeSet, HashSet};

/// Every action once: those of nodes, configs and states, and those that they call.
pub fn actions(effect: &FxEffect) -> Vec<FxAction> {
    collect(effect).1
}

/// The nodes, and the actions as [`actions`] has them.
fn collect(effect: &FxEffect) -> (Vec<FxNode>, Vec<FxAction>) {
    let mut effects: Vec<_> = effect.variants().into_iter().map(|variant| (variant.states, variant.root)).collect();
    if effects.is_empty() {
        effects.push((effect.states(), effect.root()));
    }

    let mut seen = HashSet::new();
    let mut nodes = Vec::new();
    let mut stack = Vec::new();
    for (states, root) in effects {
        stack.extend(state_actions(&states));
        let mut node_stack = Vec::from_iter(root);
        while let Some(id) = node_stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            let Some(node) = effect.node(id) else { continue };
            stack.extend(&node.actions);
            stack.extend(node.configs.iter().flatten().flat_map(|config| &config.actions));
            stack.extend(state_actions(node.states.as_deref().unwrap_or_default()));
            node_stack.extend(&node.children);
            nodes.push(node);
        }
    }

    let mut actions = Vec::new();
    while let Some(id) = stack.pop() {
        if let Some(action) = effect.action(id).filter(|_| seen.insert(id)) {
            stack.extend(&action.calls);
            actions.push(action);
        }
    }
    (nodes, actions)
}

fn state_actions(states: &[FxState]) -> impl Iterator<Item = &ItemId> {
    states.iter().flat_map(|state| &state.actions)
}

/// The ids of the effects that it plays, each once.
pub fn targets(effect: &FxEffect) -> Vec<i32> {
    let (nodes, actions) = collect(effect);
    let targets = nodes.iter().map(|node| node.target_effect).chain(actions.iter().map(|action| action.target_effect));
    let mut seen = HashSet::new();
    targets.flatten().filter(|&id| id > 0 && seen.insert(id)).collect()
}

/// The names of its textures and models, such as `s01000`.
pub fn resources(effect: &FxEffect) -> BTreeSet<String> {
    let values = actions(effect).into_iter().filter_map(|action| effect.values(action.id)).flatten();
    let resources = values.filter(|value| matches!(value.resource.as_deref(), Some("texture" | "model")));
    let ids = resources.filter_map(|value| match &value.content {
        FxContent::Numbers(numbers) => numbers.first().copied(),
        FxContent::Curve(content) => Some(content.curve.constant.as_ref()?.first()?.round_ties_even().into()),
        _ => None,
    });
    ids.filter(|&id| id > 0.0 && id < 99990.0).map(|id| format!("s{:05}", id as i32)).collect()
}
