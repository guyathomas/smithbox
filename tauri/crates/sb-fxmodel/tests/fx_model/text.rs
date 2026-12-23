//! The model as lines of text, as the C# generator writes it.

#![allow(dead_code)] // Not every test file uses all of it

use sb_fx::fxr3::{FxrCurve, FxrKeyframe, FxrModifier};
use sb_fxmodel::fx_model::{self, FxContent, FxEffect, FxExpression, FxNode, FxState, FxValue, FxValueKind, ItemId};
use std::fmt::Display;

/// Everything of an effect.
pub fn effect(effect: &FxEffect) -> Vec<String> {
    let mut lines = vec![format!("effect {:?} {}", effect.format(), effect.effect_id())];
    effect.states().iter().for_each(|s| state(&mut lines, effect, s));
    let mut stack: Vec<ItemId> = effect.root().into_iter().collect();
    while let Some(id) = stack.pop() {
        let item = effect.node(id).unwrap();
        node(&mut lines, effect, &item);
        stack.extend(item.children.iter().rev());
    }
    lines
}

fn state(lines: &mut Vec<String>, effect: &FxEffect, state: &FxState) {
    lines.push(format!("state {}", state.index));
    lines.extend(state.transitions.iter().map(|t| format!("exit {} {}", t.target_state, expression(&t.condition))));
    state.actions.iter().for_each(|&id| lines.extend(action(effect, id)));
}

fn expression(e: &FxExpression) -> String {
    let operands: String = e.operands.iter().map(|operand| format!(" {}", expression(operand))).collect();
    let value = e.value.map_or("-".into(), bits64);
    format!("{:?}[{} {value} {}{operands}]", e.kind, e.operator.unwrap_or("-"), e.index)
}

fn node(lines: &mut Vec<String>, effect: &FxEffect, node: &FxNode) {
    let target = node.target_effect.map_or("-".into(), |id| id.to_string());
    let map = node.state_config_map.as_ref().map_or("-".into(), |map| format!("[{}]", joined(map, ",")));
    lines.push(format!("node {:?} {} {target} {map} {}", node.kind, node.type_id, node.children.len()));
    node.actions.iter().for_each(|&id| lines.extend(action(effect, id)));
    for config in node.configs.iter().flatten() {
        let slots = config.slot_types.as_ref().map(|slots| {
            let slots: Vec<String> = slots.iter().map(|types| joined(types, ",")).collect();
            format!("[{}]", slots.join("/"))
        });
        lines.push(format!("config {:?} {} {}", config.kind, config.type_id, slots.as_deref().unwrap_or("-")));
        config.actions.iter().for_each(|&id| lines.extend(action(effect, id)));
    }
}

/// An action and its values.
pub fn action(effect: &FxEffect, id: ItemId) -> Vec<String> {
    let action = effect.action(id).unwrap();
    let flags = flags(&[(action.is_appearance, 'a'), (action.has_layout, 'l'), (action.is_typed, 't')]);
    let mut lines = vec![format!(
        "action {}|{}|{}|{flags}|{}|{}",
        action.type_id,
        text(&action.name),
        text(&action.slot),
        action.calls.len(),
        text(&action.description)
    )];
    lines.extend(effect.values(id).unwrap().iter().map(value));
    lines
}

fn text(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or("-")
}

fn flags(flags: &[(bool, char)]) -> String {
    flags.iter().filter(|(is_set, _)| *is_set).map(|(_, flag)| flag).collect()
}

fn value(v: &FxValue) -> String {
    let flags = flags(&[(v.is_unknown, 'u'), (v.is_stored, 's'), (v.is_converted, 'c'), (v.is_color, 'k')]);
    let member = |m: &fx_model::FxEnumMember| format!("{}={}={}", m.name, m.value, text(&m.description));
    let members: Vec<String> = v.enum_members.iter().map(member).collect();
    let strings = [&v.resource, &v.texture_type, &v.argument, &v.enum_name].map(text).join("|");
    let members = members.join(",");
    let (name, kind, components) = (&v.name, v.kind, v.components);
    format!("  {name}|{kind:?}|{components}|{flags}|{}|{strings}|{members}|{}", content(v), text(&v.description))
}

fn content(v: &FxValue) -> String {
    match &v.content {
        // C# makes a float of an int, which rounds it from 2^24 on
        FxContent::Numbers(numbers) if v.kind == FxValueKind::Int => bits(numbers[0] as f32),
        FxContent::Numbers(numbers) => numbers.iter().map(|&n| bits64(n)).collect::<Vec<_>>().join(","),
        FxContent::Curve(c) => {
            let factors = floats(Some(&c.display_factors));
            format!("{} factors={factors} modifiers={}", curve(&c.curve), joined(&c.modifier_types, ","))
        }
        FxContent::List(Some(list)) => format!("[{}]", joined(list, ",")),
        FxContent::List(None) => "none".into(),
        FxContent::Unreadable(_) => "unreadable".into(),
        other => format!("{other:?}"),
    }
}

pub fn joined<T: Display>(items: &[T], separator: &str) -> String {
    items.iter().map(T::to_string).collect::<Vec<_>>().join(separator)
}

pub fn curve(c: &FxrCurve) -> String {
    let components = c
        .component_keyframes
        .as_ref()
        .map_or("-".into(), |lists| lists.iter().map(|list| keys(list)).collect::<Vec<_>>().join(" "));
    format!(
        "{}.{}{} {} {} {components} {} {} {}",
        u8::from(c.function),
        c.value_type as u8,
        if c.r#loop { "loop" } else { "" },
        floats(c.constant.as_deref()),
        keys(&c.keyframes),
        bits(c.duration),
        floats(c.min.as_deref()),
        floats(c.max.as_deref())
    )
}

fn keys(keys: &[FxrKeyframe]) -> String {
    let key = |k: &FxrKeyframe| {
        let [value, r#in, out] =
            [Some(&k.value), k.r#in.as_ref(), k.out.as_ref()].map(|v| floats(v.map(Vec::as_slice)));
        format!("{}:{value}:{in}:{out}", bits(k.position))
    };
    format!("[{}]", keys.iter().map(key).collect::<Vec<_>>().join(" "))
}

pub fn modifier(m: &FxrModifier) -> String {
    let mut text = format!("{:x} {} {}", m.type_enum_a, m.type_enum_b, joined(&m.fields, ","));
    for p in &m.properties {
        let fields: Vec<String> = p.fields.iter().map(|word| format!("{word:x}")).collect();
        let (function, value_type) = (u8::from(p.function), p.value_type as u8);
        text += &format!(" ({function}.{value_type} {} {})", p.type_enum_b, fields.join(","));
    }
    text
}

pub fn floats(values: Option<&[f32]>) -> String {
    values.map_or("-".into(), |values| values.iter().map(|&v| bits(v)).collect::<Vec<_>>().join(","))
}

pub fn bits(value: f32) -> String {
    if value.is_nan() {
        "nan".into()
    } else {
        format!("{:x}", value.to_bits())
    }
}

fn bits64(value: f64) -> String {
    if value.is_nan() {
        "nan".into()
    } else {
        format!("{:x}", value.to_bits())
    }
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
    let (path, name) = key.rsplit_once('/').unwrap_or_default();
    matches!(name, "Header" | "Modifiers" | "Stored")
        || path.contains("/Exit ") && matches!(name, "Unknown" | "Target" | "Left" | "Right")
}

fn common(text: &str) -> String {
    if text.starts_with("ComponentHermite") {
        return "ComponentHermite".into();
    }
    if text.starts_with("(unreadable") {
        return "(unreadable)".into();
    }
    if text.parse::<f64>().is_ok_and(|number| number.abs() >= 16_777_216.0) {
        "(big)".into()
    } else {
        text.into()
    }
}
