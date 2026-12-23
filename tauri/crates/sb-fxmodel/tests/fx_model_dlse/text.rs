//! The model as lines of text, as the C# generator writes it.

use crate::shared_text::{curve, floats, joined};
use sb_fxmodel::fx_model::{
    self, FxActionRole, FxContent, FxEffect, FxExpression, FxState, FxValue, FxVariant, ItemId,
};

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
    let mut actions = Vec::new();
    let root = whole.root.and_then(|root| effect.node(root)).unwrap();
    root.actions.iter().chain(whole.states.iter().flat_map(|s| &s.actions)).for_each(|&id| {
        with_calls(effect, id, &mut actions);
    });
    actions
}

fn with_calls(effect: &FxEffect, id: ItemId, found: &mut Vec<ItemId>) {
    found.push(id);
    effect.action(id).unwrap().calls.iter().for_each(|&call| with_calls(effect, call, found));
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
    let add_all = |lines: &mut Vec<String>, actions: &[ItemId]| {
        let mut all = Vec::new();
        actions.iter().for_each(|&id| with_calls(effect, id, &mut all));
        lines.extend(all.into_iter().flat_map(|id| action(effect, id)));
    };
    for state in states {
        lines.push(format!("state {}", state.index));
        for exit in &state.transitions {
            assert!(exit.is_editable);
            lines.push(format!("exit {} {} {}", exit.target_state, states.len(), expression(&exit.condition)));
        }
        add_all(lines, &state.actions);
    }
    let root = effect.node(root).unwrap();
    lines.push(format!("node {:?} {} {}", root.kind, root.type_id, root.children.len()));
    lines.extend(root.resource_lists.iter().map(|(kind, ids)| format!("list {kind:?} {}", joined(ids, ","))));
    add_all(lines, &root.actions);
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
    let flags = flags(&[(action.is_appearance, 'a'), (action.has_layout, 'l'), (action.is_typed, 't')]);
    let list = match action.role {
        FxActionRole::EffectParams(list) => list.to_string(),
        _ => "-".into(),
    };
    let target = action.target_effect.map_or("-".into(), |id| id.to_string());
    let calls: Vec<i32> = action.calls.iter().map(|&call| effect.action(call).unwrap().type_id).collect();
    let mut lines = vec![format!(
        "action {}|{}|{}|{flags}|{list}|{target}|{}|{}",
        action.type_id,
        text(&action.name),
        text(&action.slot),
        joined(&calls, ","),
        text(&action.description)
    )];
    let values = effect.values(id).unwrap();
    lines.extend(values.iter().map(|v| format!("  {}", value(effect, v))));
    lines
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
    let file_type = v.file_type.as_ref().unwrap();
    let strings = [&v.resource, &v.texture_type, &v.argument, &v.enum_name].map(text).join("|");
    format!(
        "{}|{:?}|{}|{flags}|{}={}|{strings}|{}|{}|{}",
        v.name,
        v.kind,
        v.components,
        file_type.id,
        text(&file_type.name),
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
        other => format!("{other:?}"),
    }
}

fn numbers(numbers: &[f64]) -> String {
    let text = |n: &f64| if n.is_nan() { "nan".into() } else { format!("{:x}", n.to_bits()) };
    numbers.iter().map(text).collect::<Vec<_>>().join(",")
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
    key.rsplit_once('/').is_some_and(|(_, name)| matches!(name, "Header" | "Variant" | "Exact"))
}

/// C# writes calls and wrapped values like an argument that isn't there.
fn common(text: &str) -> String {
    match text.split_once("] ") {
        Some((r#type, content)) if content.starts_with("call ") || content.starts_with('[') => {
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
