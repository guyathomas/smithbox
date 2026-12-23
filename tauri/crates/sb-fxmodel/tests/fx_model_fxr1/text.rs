//! The model as lines of text, as the C# generator writes it.

use crate::shared_text::{curve, floats, joined};
use sb_fxmodel::fx_model::{self, FxAction, FxActionRole, FxContent, FxEffect, FxExpression, FxNode, FxValue, ItemId};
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
        node.actions.iter().chain(of_states).for_each(|&id| add_actions(effect, id, &mut actions));
    }
    actions
}

fn add_actions(effect: &FxEffect, id: ItemId, actions: &mut Vec<ItemId>) {
    if !actions.contains(&id) {
        actions.push(id);
        effect.action(id).unwrap().calls.iter().for_each(|&call| add_actions(effect, call, actions));
    }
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
            add_actions(effect, id, &mut done);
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

fn expression(e: &FxExpression) -> String {
    let operands: String = e.operands.iter().map(|operand| format!(" {}", expression(operand))).collect();
    let value = e.value.map_or("-".into(), |value| value.to_string());
    let (operator, operators) = (e.operator.unwrap_or("-"), e.operators.join(","));
    format!("{:?}[{operator} {value} {} {operators}{operands}]", e.kind, e.index)
}

/// An action and its values.
pub fn action(effect: &FxEffect, id: ItemId) -> Vec<String> {
    let action = effect.action(id).unwrap();
    let values = effect.values(id).unwrap();
    let flags = flags(&[(action.is_appearance, 'a'), (action.has_layout, 'l'), (action.is_typed, 't')]);
    let role = match action.role {
        FxActionRole::Action => "-".into(),
        FxActionRole::EffectParams(list) => list.to_string(),
        record => format!("{record:?}"),
    };
    let target = action.target_effect.map_or("-".into(), |id| id.to_string());
    // C# doesn't have those that are wrapped
    let calls = values.iter().filter_map(|value| match value.content {
        FxContent::Call(id) => Some(id),
        _ => None,
    });
    let calls: Vec<i32> = calls.chain(records(effect, &action)).map(|id| effect.action(id).unwrap().type_id).collect();
    let mut lines = vec![format!(
        "action {}|{}|{}|{flags}|{role}|{target}|{}|{}",
        action.type_id,
        text(&action.name),
        text(&action.slot),
        joined(&calls, ","),
        text(&action.description)
    )];
    lines.extend(values.iter().map(|v| format!("  {}", value(effect, v))));
    lines
}

fn records<'a>(effect: &'a FxEffect, action: &'a FxAction) -> impl Iterator<Item = ItemId> + 'a {
    let is_record =
        |id: &ItemId| matches!(effect.action(*id).unwrap().role, FxActionRole::ActionData | FxActionRole::Modifier);
    action.calls.iter().copied().filter(is_record)
}

fn text(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or("-")
}

fn flags(flags: &[(bool, char)]) -> String {
    flags.iter().filter(|(is_set, _)| *is_set).map(|(_, flag)| flag).collect()
}

fn value(effect: &FxEffect, v: &FxValue) -> String {
    let flags = flags(&[
        (v.is_unknown, 'u'),
        (v.is_stored, 's'),
        (v.is_converted, 'c'),
        (v.is_color, 'k'),
        // C# says that a value has a fixed shape even if it isn't a curve
        (!matches!(&v.content, FxContent::Curve(curve) if !curve.is_shape_fixed), 'f'),
    ]);
    let member = |m: &fx_model::FxEnumMember| format!("{}={}={}", m.name, m.value, text(&m.description));
    let members: Vec<String> = v.enum_members.iter().map(member).collect();
    let file_type = v.file_type.as_ref().map_or("-".into(), |t| format!("{}={}", t.id, text(&t.name)));
    let strings = [&v.resource, &v.texture_type, &v.argument, &v.enum_name].map(text).join("|");
    format!(
        "{}|{:?}|{}|{flags}|{file_type}|{strings}|{}|{}|{}",
        v.name,
        v.kind,
        v.components,
        members.join(","),
        text(&v.description),
        content(effect, v)
    )
}

fn content(effect: &FxEffect, v: &FxValue) -> String {
    match &v.content {
        FxContent::Numbers(values) => numbers(values),
        FxContent::Curve(c) => {
            let factors = floats(Some(&c.display_factors));
            format!("{} factors={factors} modifiers={}", curve(&c.curve), joined(&c.modifier_types, ","))
        }
        FxContent::List(Some(list)) => format!("[{}]", joined(list, ",")),
        FxContent::Argument { index, extra } => format!("argument {index} {}", joined(extra, ",")),
        FxContent::Call(id) => format!("call {}", effect.action(*id).unwrap().type_id),
        FxContent::Wrapped { inner, factor } => format!("{} * {}", numbers(factor), value(effect, inner)),
        FxContent::Nothing => "-".into(),
        other => format!("{other:?}"),
    }
}

fn numbers(numbers: &[f64]) -> String {
    let text = |n: &f64| if n.is_nan() { "nan".into() } else { format!("{:x}", n.to_bits()) };
    numbers.iter().map(text).collect::<Vec<_>>().join(",")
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

/// The texts of the comparison, without what is different from C# on purpose.
pub fn flat(effect: &FxEffect) -> Vec<String> {
    let lines = fx_model::flatten(effect);
    let lines = lines.iter().filter(|(key, _)| !is_added(key));
    lines.map(|(key, text)| format!("{key} = {}", common(text))).collect()
}

pub fn diff(a: &FxEffect, b: &FxEffect) -> Vec<String> {
    let mut lines = Vec::new();
    for difference in fx_model::diff(a, b).into_iter().filter(|d| !is_added(&d.key)) {
        let [a, b] = [&difference.a, &difference.b].map(|text| text.as_ref().map(|text| common(text)));
        if a != b {
            lines.push(format!("{} = {} -> {}", difference.key, text(&a), text(&b)));
        }
    }
    lines
}

/// Whether C# doesn't have a line at all.
fn is_added(key: &str) -> bool {
    key.rsplit_once('/').is_some_and(|(_, name)| matches!(name, "Header" | "Target" | "Exact" | "Rest"))
}

/// C# writes nodes without a number of their own like an argument that isn't there.
fn common(text: &str) -> String {
    match text.split_once("] ") {
        Some((r#type, content))
            if content.starts_with("call ")
                || content.starts_with('[')
                || content == "(stored)" && !r#type.starts_with("[FXField") =>
        {
            format!("{type}] argument -1 ()")
        }
        _ => text.into(),
    }
}

/// The action or effect that a value calls, also if it is wrapped.
pub fn called(value: &FxValue) -> Option<ItemId> {
    match &value.content {
        FxContent::Call(id) => Some(*id),
        FxContent::Wrapped { inner, .. } => called(inner),
        _ => None,
    }
}
