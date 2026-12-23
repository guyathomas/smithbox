//! What an effect uses: other effects, textures and models.

use super::{FxAction, FxContent, FxEffect, FxState, ItemId};
use std::collections::{BTreeSet, HashSet};

/// Every action once: those of nodes, configs and states, and those that they call.
pub fn actions(effect: &FxEffect) -> Vec<FxAction> {
    let mut effects: Vec<_> = effect.variants().into_iter().map(|variant| (variant.states, variant.root)).collect();
    if effects.is_empty() {
        effects.push((effect.states(), effect.root()));
    }

    let mut seen = HashSet::new();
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
        }
    }

    let mut actions = Vec::new();
    while let Some(id) = stack.pop() {
        if let Some(action) = effect.action(id).filter(|_| seen.insert(id)) {
            stack.extend(&action.calls);
            actions.push(action);
        }
    }
    actions
}

fn state_actions(states: &[FxState]) -> impl Iterator<Item = &ItemId> {
    states.iter().flat_map(|state| &state.actions)
}

/// The ids of the effects that it plays, each once.
pub fn targets(effect: &FxEffect) -> Vec<i32> {
    let targets: Vec<i32> = match effect {
        FxEffect::Fxr(effect) => effect.proxied_effects().collect(),
        _ => actions(effect).iter().filter_map(|action| action.target_effect).collect(),
    };
    let mut seen = HashSet::new();
    targets.into_iter().filter(|&id| id > 0 && seen.insert(id)).collect()
}

/// The names of its textures and models, such as `s01000`.
pub fn resources(effect: &FxEffect) -> BTreeSet<String> {
    let is_named = |kind: &str| matches!(kind, "texture" | "model");
    let name = |id: i32| format!("s{id:05}");
    if let FxEffect::Fxr(effect) = effect {
        // As in C#, an effect has none if one of its actions can't be read
        let resources = effect.fxr().resources(effect.schema(), effect.game()).unwrap_or_default();
        let named = resources.iter().filter(|resource| is_named(resource.kind) && resource.id > 0);
        return named.map(|resource| name(resource.id)).collect();
    }
    let values = actions(effect).into_iter().filter_map(|action| effect.values(action.id)).flatten();
    let named = values.filter(|value| value.resource.as_deref().is_some_and(is_named));
    let ids = named.filter_map(|value| match value.content {
        FxContent::Numbers(numbers) => numbers.first().copied(),
        _ => None,
    });
    // Those from 99990 on aren't files
    ids.filter(|&id| id > 0.0 && id < 99990.0).map(|id| name(id as i32)).collect()
}
