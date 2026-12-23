//! Compares two effects value by value.
//!
//! Each effect becomes a list of texts with keys that say where they are, and those with the same key are compared.
//! Actions are named by their type and how many of it came before, so that an added one doesn't move all after it. What
//! C# leaves out of the texts, and so doesn't see, is added here: see `docs/formats/fx-model.md`.

use super::{
    dotnet, FxContent, FxEffect, FxExpression, FxExpressionKind, FxFileType, FxState, FxValue, FxValueKind, ItemId,
};
use indexmap::IndexMap;
use sb_fx::fxr3::{FxrCurve, FxrKeyframe, FxrPropertyFunction};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fmt::Display;

/// Where two effects aren't the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FxDifference {
    /// The path to the value, for people to read.
    pub key: String,
    /// None if the first effect doesn't have it.
    pub a: Option<String>,
    /// None if the second one doesn't.
    pub b: Option<String>,
}

/// What differs between two effects, which can be of different formats: first what the first one has, then what only the
/// second one does. An effect with another id is no different for that.
pub fn diff(a: &FxEffect, b: &FxEffect) -> Vec<FxDifference> {
    let (a, b) = (flatten(a), flatten(b));
    let changed = a.iter().filter(|&(key, text)| b.get(key) != Some(text));
    let changed = changed.map(|(key, text)| (key, Some(text), b.get(key)));
    let added = b.iter().filter(|&(key, _)| !a.contains_key(key)).map(|(key, text)| (key, None, Some(text)));
    let difference = |(key, a, b): (&String, Option<&String>, Option<&String>)| FxDifference {
        key: key.clone(),
        a: a.cloned(),
        b: b.cloned(),
    };
    changed.chain(added).map(difference).collect()
}

/// All of an effect but its id as texts, by where they are.
pub fn flatten(effect: &FxEffect) -> IndexMap<String, String> {
    let mut lines = IndexMap::new();
    let variants = effect.variants();
    if variants.is_empty() {
        Flattener::new(effect, &mut lines).effect("", &effect.states(), effect.root());
        return lines;
    }
    lines.insert("Variants".into(), variants.len().to_string());
    for (i, variant) in variants.iter().enumerate() {
        Flattener::new(effect, &mut lines).effect(&format!("Variant {i}/"), &variant.states, variant.root);
    }
    lines
}

struct Flattener<'a> {
    effect: &'a FxEffect,
    lines: &'a mut IndexMap<String, String>,
    /// The nodes and actions that are done. The older formats can have one in several places.
    seen: HashSet<ItemId>,
}

impl<'a> Flattener<'a> {
    fn new(effect: &'a FxEffect, lines: &'a mut IndexMap<String, String>) -> Self {
        Self { effect, lines, seen: HashSet::new() }
    }

    fn line(&mut self, key: String, text: impl Display) {
        self.lines.insert(key, text.to_string());
    }

    fn effect(&mut self, prefix: &str, states: &[FxState], root: Option<ItemId>) {
        self.states(prefix, states);
        if let Some(root) = root {
            self.nodes(format!("{prefix}Root"), root);
        }
    }

    fn states(&mut self, prefix: &str, states: &[FxState]) {
        self.line(format!("{prefix}States"), states.len());
        for (i, state) in states.iter().enumerate() {
            let path = format!("{prefix}State {i}");
            self.line(format!("{path}/Exits"), state.transitions.len());
            for (i, exit) in state.transitions.iter().enumerate() {
                let target = if exit.target_state < 0 { "end".into() } else { exit.target_state.to_string() };
                self.line(format!("{path}/Exit {i}"), format!("{} -> {target}", expression_text(&exit.condition)));
                self.details(&format!("{path}/Exit {i}"), exit.id);
            }
            self.actions(&path, &state.actions);
        }
    }

    fn details(&mut self, path: &str, id: ItemId) {
        for (name, text) in self.effect.details(id) {
            self.line(format!("{path}/{name}"), text);
        }
    }

    /// A node, then those below it, each before its children.
    fn nodes(&mut self, path: String, root: ItemId) {
        let mut stack = vec![(path, root)];
        while let Some((path, id)) = stack.pop() {
            if !self.seen.insert(id) {
                continue;
            }
            let Some(node) = self.effect.node(id) else { continue };
            self.line(format!("{path}/Type"), format!("{:?} {}", node.kind, node.type_id));
            if let Some(target) = node.target_effect {
                self.line(format!("{path}/Calls effect"), target);
            }
            self.actions(&path, &node.actions);
            for (i, config) in node.configs.iter().flatten().enumerate() {
                self.actions(&format!("{path}/Config {i} ({})", config.type_id), &config.actions);
            }
            if let Some(states) = &node.states {
                self.states(&format!("{path}/"), states);
            }
            for (kind, ids) in &node.resource_lists {
                self.line(format!("{path}/Resources {kind:?}"), joined(ids, " "));
            }
            self.details(&path, id);
            self.line(format!("{path}/Children"), node.children.len());
            stack.extend(node.children.iter().enumerate().map(|(i, &child)| (format!("{path}/{i}"), child)).rev());
        }
    }

    fn actions(&mut self, path: &str, actions: &[ItemId]) {
        let types: Vec<i32> = actions.iter().filter_map(|&id| Some(self.effect.action(id)?.type_id)).collect();
        self.line(format!("{path}/Actions"), joined(&types, " "));

        let mut stack = self.labels(path, "Action", actions);
        while let Some((path, id)) = stack.pop() {
            if !self.seen.insert(id) {
                self.line(path, "(shared)");
                continue;
            }
            let Some(action) = self.effect.action(id) else { continue };
            if let Some(target) = action.target_effect {
                self.line(format!("{path}/Calls effect"), target);
            }
            for (i, value) in self.effect.values(id).iter().flatten().enumerate() {
                let text = self.value_text(value);
                self.line(format!("{path}/{i} {}", value.name), text);
            }
            self.details(&path, id);
            // Before the actions that are left, since they belong to this one
            stack.extend(self.labels(&path, "Call", &action.calls));
        }
    }

    /// The path of each action, the last one first.
    fn labels(&self, path: &str, what: &str, actions: &[ItemId]) -> Vec<(String, ItemId)> {
        let mut counts: HashMap<i32, usize> = HashMap::new();
        let mut labels = Vec::new();
        for &id in actions {
            let Some(action) = self.effect.action(id) else { continue };
            let count = counts.entry(action.type_id).or_default();
            *count += 1;
            let name = action.name.map_or(String::new(), |name| format!(" {name}"));
            let number = if *count == 1 { String::new() } else { format!("#{count}") };
            labels.push((format!("{path}/{what} {}{name}{number}", action.type_id), id));
        }
        labels.reverse();
        labels
    }

    fn value_text(&self, value: &FxValue) -> String {
        let content = match &value.content {
            FxContent::Unreadable(why) => return format!("(unreadable: {why})"),
            FxContent::Numbers(numbers) => numbers_text(numbers, value.kind),
            FxContent::Curve(content) => curve_text(&content.curve),
            FxContent::List(Some(list)) => joined(list, " "),
            FxContent::Argument { index, extra } => format!("argument {index} ({})", joined(extra, " ")),
            FxContent::Call(id) => {
                format!("call {}", self.effect.action(*id).map_or(String::new(), |action| action.type_id.to_string()))
            }
            FxContent::Wrapped { inner, factor } => {
                format!("{} * {}", self.value_text(inner), numbers_text(factor, FxValueKind::Float))
            }
            FxContent::List(None) => "(none)".into(),
            FxContent::Nothing if matches!(value.kind, FxValueKind::Curve | FxValueKind::IntList) => "(none)".into(),
            FxContent::Nothing => if value.is_stored { "(stored)" } else { "(not stored)" }.into(),
        };
        value.file_type.as_ref().map_or(String::new(), |r#type| format!("[{}] ", type_text(r#type))) + &content
    }
}

fn type_text(r#type: &FxFileType) -> String {
    r#type.name.clone().unwrap_or_else(|| r#type.id.to_string())
}

fn joined<T: Display>(items: &[T], separator: &str) -> String {
    items.iter().map(T::to_string).collect::<Vec<_>>().join(separator)
}

fn numbers_text(numbers: &[f64], kind: FxValueKind) -> String {
    let is_whole = matches!(kind, FxValueKind::Int | FxValueKind::Raw);
    let texts = numbers.iter().map(|&number| if is_whole { dotnet::exact(number) } else { dotnet::g9(number) });
    texts.collect::<Vec<_>>().join(" ")
}

fn curve_text(curve: &FxrCurve) -> String {
    let function = match curve.function {
        FxrPropertyFunction::Unknown(number) => number.to_string(),
        known => format!("{known:?}"),
    };
    let head = function + if curve.r#loop { " loop" } else { "" };
    if let Some(components) = &curve.component_keyframes {
        let components: Vec<String> = components.iter().map(|keys| keys_text(keys)).collect();
        return format!("{head} {}to {}", keys_text(&curve.keyframes), dotnet::g9(curve.duration.into()))
            + &components.iter().map(|keys| format!(" {keys}")).collect::<String>();
    }
    match &curve.constant {
        Some(constant) if curve.keyframes.is_empty() => format!("{head} {}", floats_text(constant)),
        _ => format!("{head} {}", keys_text(&curve.keyframes)),
    }
}

fn keys_text(keys: &[FxrKeyframe]) -> String {
    let key_text = |key: &FxrKeyframe| {
        let mut text = format!("{}:{}", dotnet::g9(key.position.into()), floats_text(&key.value));
        for (name, tangent) in [("in", &key.r#in), ("out", &key.out)] {
            if let Some(tangent) = tangent {
                text += &format!(" {name} {}", floats_text(tangent));
            }
        }
        text
    };
    format!("[{}] {}", keys.len(), keys.iter().map(key_text).collect::<Vec<_>>().join(" "))
}

fn floats_text(values: &[f32]) -> String {
    values.iter().map(|&value| dotnet::g9(value.into())).collect::<Vec<_>>().join(",")
}

fn expression_text(expression: &FxExpression) -> String {
    let operand = |i: usize| expression.operands.get(i).map_or("always".into(), expression_text);
    let FxExpression { kind, index, .. } = expression;
    match (kind, expression.value) {
        (FxExpressionKind::Compare, _) => {
            format!("({} {} {})", operand(0), expression.operator.unwrap_or_default(), operand(1))
        }
        (FxExpressionKind::Constant, value) => value.map_or("?".into(), dotnet::round_trip),
        _ if !expression.operands.is_empty() => {
            let operands: Vec<String> = expression.operands.iter().map(expression_text).collect();
            format!("{kind:?}({})", operands.join(", "))
        }
        (_, Some(value)) => format!("{kind:?}[{index}] {}", dotnet::round_trip(value)),
        (_, None) => format!("{kind:?}[{index}]"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx_model::FxrEffect;
    use sb_fx::fxr3::{Fxr, FxrGame, FxrSchema};
    use std::sync::Arc;
    use FxExpressionKind as Kind;

    fn expression(kind: Kind, index: i32, value: Option<f64>) -> FxExpression {
        let (operator, operands, operators) = (None, Vec::new(), &[][..]);
        FxExpression { kind, operator, value, index, operands, operators, is_editable: false }
    }

    fn value(kind: FxValueKind, content: FxContent) -> FxValue {
        FxValue {
            name: String::new(),
            kind,
            components: 1,
            is_unknown: false,
            is_stored: false,
            description: None,
            enum_name: None,
            enum_members: Vec::new(),
            resource: None,
            texture_type: None,
            argument: None,
            is_converted: false,
            is_color: false,
            file_type: Some(FxFileType { id: 1, name: None }),
            content,
        }
    }

    /// What only the older formats have.
    #[test]
    fn texts_are_those_of_csharp() {
        let time = expression(Kind::StateTime, -1, None);
        let of = |kind, index, operator, operands| FxExpression { operator, operands, ..expression(kind, index, None) };
        let expressions = [
            time.clone(),
            expression(Kind::Constant, 0, None),
            expression(Kind::Constant, 0, Some(0.1f32.into())),
            expression(Kind::Constant, 0, Some(1e20)),
            expression(Kind::ArgumentB, 4, Some(2.5)),
            of(Kind::Not, 0, None, vec![time.clone()]),
            of(Kind::And, 1, Some("&&"), vec![time.clone(), of(Kind::Compare, 2, Some(">"), vec![time])]),
            of(Kind::Compare, 2, None, Vec::new()),
        ];
        let numbers = |kind, numbers: &[f64]| value(kind, FxContent::Numbers(numbers.to_vec()));
        let typed = |name: Option<&str>| FxValue {
            file_type: Some(FxFileType { id: 7, name: name.map(String::from) }),
            ..numbers(FxValueKind::Other, &[1.0])
        };
        let values = [
            numbers(FxValueKind::Int, &[16777217.0, -5.0]),
            numbers(FxValueKind::Float, &[16777217.0, 0.1f32.into()]),
            typed(Some("Float")),
            typed(None),
            value(FxValueKind::Curve, FxContent::Nothing),
            value(FxValueKind::IntList, FxContent::List(None)),
            FxValue { is_stored: true, ..value(FxValueKind::Other, FxContent::Nothing) },
            value(FxValueKind::Other, FxContent::Nothing),
            value(FxValueKind::Other, FxContent::Argument { index: 3, extra: vec![1, 2] }),
        ];

        let effect = FxrEffect::new(
            Fxr::default(),
            Arc::new(FxrSchema::parse(r#"{"actions": [], "enums": {}}"#).unwrap()),
            FxrGame::Er,
        )
        .into();
        let mut lines = IndexMap::new();
        let flattener = Flattener::new(&effect, &mut lines);
        let texts = expressions.iter().map(expression_text).chain(values.iter().map(|v| flattener.value_text(v)));
        let expected = include_str!("../../tests/fixtures/fx_model/other_texts.txt");
        assert_eq!(texts.collect::<Vec<_>>(), expected.lines().collect::<Vec<_>>());

        // C# doesn't write what is wrapped, nor what is called
        let inner = Box::new(numbers(FxValueKind::Float, &[2.0]));
        let wrapped = value(FxValueKind::Other, FxContent::Wrapped { inner, factor: vec![0.5, 1.0] });
        assert_eq!(flattener.value_text(&wrapped), "[1] [1] 2 * 0.5 1");
        let action = effect.root().unwrap();
        assert_eq!(flattener.value_text(&value(FxValueKind::Other, FxContent::Call(action))), "[1] call ");
    }
}
