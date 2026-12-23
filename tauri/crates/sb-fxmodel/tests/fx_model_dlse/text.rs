//! What an effect has, and the model of it as lines of text, as the C# generator writes it.

use crate::older::text::{action, add_with_calls, expression};
use crate::shared_text::joined;
use sb_fxmodel::fx_model::{FxEffect, FxState, FxVariant, ItemId};

/// The effects of a file: itself, or those that it holds.
pub fn whole(effect: &FxEffect) -> Vec<FxVariant> {
    let variants = effect.variants();
    if variants.is_empty() {
        vec![FxVariant { effect_id: effect.effect_id(), root: effect.root(), states: effect.states() }]
    } else {
        variants
    }
}

/// All actions of one effect, each before those that it calls.
pub fn actions(effect: &FxEffect, whole: &FxVariant) -> Vec<ItemId> {
    let root = whole.root.and_then(|root| effect.node(root)).unwrap();
    let of_states = whole.states.iter().flat_map(|state| &state.actions);
    with_calls(effect, root.actions.iter().chain(of_states))
}

/// All actions of all effects of a file.
pub fn all_actions(effect: &FxEffect) -> Vec<ItemId> {
    whole(effect).iter().flat_map(|one| actions(effect, one)).collect()
}

fn with_calls<'a>(effect: &FxEffect, ids: impl IntoIterator<Item = &'a ItemId>) -> Vec<ItemId> {
    let mut actions = Vec::new();
    ids.into_iter().for_each(|&id| add_with_calls(effect, id, &mut actions));
    actions
}

/// The exits of effects, with how many states each can lead to.
pub fn exits(effects: &[FxVariant]) -> Vec<(ItemId, usize)> {
    let states = effects.iter().flat_map(|one| one.states.iter().map(|state| (state, one.states.len())));
    states.flat_map(|(state, count)| state.transitions.iter().map(move |exit| (exit.id, count))).collect()
}

pub fn effect(effect: &FxEffect) -> Vec<String> {
    let mut lines = vec![format!("effect {:?} {}", effect.format(), effect.effect_id())];
    one(effect, &effect.states(), effect.root().unwrap(), &mut lines);
    for variant in effect.variants() {
        lines.push(format!("variant {}", variant.effect_id));
        one(effect, &variant.states, variant.root.unwrap(), &mut lines);
    }
    lines
}

fn one(effect: &FxEffect, states: &[FxState], root: ItemId, lines: &mut Vec<String>) {
    let texts =
        |ids: &[ItemId]| with_calls(effect, ids).into_iter().flat_map(|id| action(effect, id)).collect::<Vec<_>>();
    for state in states {
        lines.push(format!("state {}", state.index));
        for exit in &state.transitions {
            assert!(exit.is_editable);
            lines.push(format!("exit {} {} {}", exit.target_state, states.len(), expression(&exit.condition)));
        }
        lines.extend(texts(&state.actions));
    }
    let root = effect.node(root).unwrap();
    lines.push(format!("node {:?} {} {}", root.kind, root.type_id, root.children.len()));
    lines.extend(root.resource_lists.iter().map(|(kind, ids)| format!("list {kind:?} {}", joined(ids, ","))));
    lines.extend(texts(&root.actions));
}
