//! Finds actions in all effects (`FxSearchTool.cs`).

use sb_contract::{Project, Registry, Result, TaskContext};
use sb_fx::fxr3::FxrCurve;
use sb_fxmodel::fx_model::{usage, FxAction, FxContent, FxEffect, FxValue, ItemId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::views::PlaceInEffect;
use crate::core::FxBank;
use crate::edits::is_changed;

/// No more are looked for.
const MOST: usize = 2000;

pub(super) fn register(r: &mut Registry) {
    r.task("fx/search", |cx, args: Search| search(&cx, &args));
}

/// What to look for. An action has to fit all of it.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "SearchFx")]
pub struct Search {
    /// The number of a type, or a part of its name. Empty for all.
    pub action: String,
    /// A part of the name of a value that the action stores.
    pub value: String,
    /// Such a value has a number between these.
    pub range: Option<(f64, f64)>,
    /// The number of a texture or model that the action uses. 0 for all.
    pub resource: i32,
    pub only_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FoundFxAction")]
pub struct FoundAction {
    pub effect: i32,
    pub place: PlaceInEffect,
    /// The effect, where the action is, its name, and the value that fits.
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FoundFxActions")]
pub struct FoundActions {
    pub found: Vec<FoundAction>,
    /// There are more than were looked for.
    pub is_cut: bool,
}

pub fn search(cx: &TaskContext, args: &Search) -> Result<FoundActions> {
    let sources = cx.read(|project: &Project| {
        let bank = project.parts.get::<FxBank>()?;
        bank.check_indexed()?;
        let wanted = bank.all().filter(|entry| !args.only_changed || is_changed(project, entry));
        wanted
            .map(|entry| Ok((entry.effect_id(), entry.stem().to_owned(), bank.source(entry.id())?)))
            .collect::<Result<Vec<_>>>()
    })?;
    let mut answer = FoundActions::default();
    for (done, (id, stem, source)) in sources.iter().enumerate() {
        cx.progress(done, sources.len())?;
        // Reading all of them is what the scan does, and it has told which can't be read
        let Ok(effect) = source.read() else { continue };
        for (place, label) in args.actions_in(&effect) {
            if answer.found.len() == MOST {
                answer.is_cut = true;
                return Ok(answer);
            }
            answer.found.push(FoundAction { effect: *id, place, label: format!("{stem}  {label}") });
        }
    }
    Ok(answer)
}

/// All actions of an effect with their places and what to call these. Those of the newer games are in the order of the tree.
fn places(effect: &FxEffect) -> Vec<(ItemId, PlaceInEffect, String)> {
    if !matches!(effect, FxEffect::Fxr(_)) {
        let numbered = usage::actions(effect).into_iter().enumerate();
        return numbered.map(|(index, action)| (action.id, PlaceInEffect::Action { index }, String::new())).collect();
    }
    let mut places = Vec::new();
    for (path, id) in node_paths(effect) {
        let Some(node) = effect.node(id) else { continue };
        let name = if path.is_empty() { "root" } else { &path };
        let mut add = |actions: &[ItemId], config: Option<usize>, label: String| {
            for (index, action) in actions.iter().enumerate() {
                let place = PlaceInEffect::Node { path: path.clone(), config, action: Some(index) };
                places.push((*action, place, format!("{label}  ")));
            }
        };
        add(&node.actions, None, format!("node {name}"));
        for (index, config) in node.configs.iter().flatten().enumerate() {
            add(&config.actions, Some(index), format!("node {name} config {index}"));
        }
    }
    places
}

impl Search {
    fn actions_in(&self, effect: &FxEffect) -> Vec<(PlaceInEffect, String)> {
        let (action, value) = (self.action.trim().to_lowercase(), self.value.trim().to_lowercase());
        let number = action.parse::<i32>().ok();
        let mut found = Vec::new();
        for (id, place, label) in places(effect) {
            let Some(shown) = effect.action(id) else { continue };
            let name = shown.name.clone().unwrap_or_else(|| shown.type_id.to_string());
            let is_wanted = match number {
                Some(number) => shown.type_id == number,
                None => action.is_empty() || name.to_lowercase().contains(&action),
            };
            if !is_wanted || self.resource > 0 && !self.uses_resource(effect, &shown) {
                continue;
            }
            let fitting = match value.is_empty() {
                true => String::new(),
                false => match self.value_in(effect, &shown, &value) {
                    Some(value) => format!("  {value}"),
                    None => continue,
                },
            };
            found.push((place, format!("{label}{name}{fitting}")));
        }
        found
    }

    fn uses_resource(&self, effect: &FxEffect, action: &FxAction) -> bool {
        let values = effect.values(action.id).unwrap_or_default();
        action.is_typed
            && values.iter().any(|value| {
                matches!(value.resource.as_deref(), Some("texture" | "model"))
                    && value.is_stored
                    && match &value.content {
                        FxContent::Numbers(numbers) => {
                            numbers.first().is_some_and(|id| *id == f64::from(self.resource))
                        }
                        FxContent::Curve(curve) => (curve.curve.constant.as_ref())
                            .and_then(|constant| constant.first())
                            .is_some_and(|id| id.round_ties_even() == self.resource as f32),
                        _ => false,
                    }
            })
    }

    /// The first value that fits, with up to four of its numbers.
    fn value_in(&self, effect: &FxEffect, action: &FxAction, wanted: &str) -> Option<String> {
        let values = effect.values(action.id).filter(|_| action.is_typed)?;
        let fits = |value: &&FxValue| value.is_stored && value.name.to_lowercase().contains(wanted);
        values.iter().filter(fits).find_map(|value| {
            let numbers = numbers_of(value);
            if let Some((a, b)) = self.range {
                let range = a.min(b)..=a.max(b);
                if !numbers.iter().any(|number| range.contains(number)) {
                    return None;
                }
            }
            let shown: Vec<_> = numbers.iter().take(4).map(|number| short(*number)).collect();
            let more = if numbers.len() > 4 { ", ..." } else { "" };
            Some(format!("{} = {}{more}", pretty_name(&value.name), shown.join(", ")))
        })
    }
}

fn numbers_of(value: &FxValue) -> Vec<f64> {
    match &value.content {
        FxContent::Numbers(numbers) => numbers.clone(),
        FxContent::Curve(curve) => curve_numbers(&curve.curve),
        FxContent::List(list) => list.iter().flatten().map(|number| f64::from(*number)).collect(),
        _ => Vec::new(),
    }
}

/// The constant and the values of all keys.
fn curve_numbers(curve: &FxrCurve) -> Vec<f64> {
    let constant = curve.constant.iter().flatten();
    let keys = curve.keyframes.iter().chain(curve.component_keyframes.iter().flatten().flatten());
    constant.chain(keys.flat_map(|key| &key.value)).map(|number| f64::from(*number)).collect()
}

/// `G4` of .NET.
fn short(number: f64) -> String {
    if number == 0.0 || !number.is_finite() {
        return sb_params::format_f64(number);
    }
    // One digit, three more, and the exponent: rounded to them
    let rounded = format!("{number:.3e}");
    let (digits, exponent) = rounded.split_once('e').unwrap_or((&rounded, "0"));
    let exponent: i32 = exponent.parse().unwrap_or_default();
    if !(-4..4).contains(&exponent) {
        let digits = digits.trim_end_matches('0').trim_end_matches('.');
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{digits}E{sign}{:02}", exponent.abs());
    }
    let decimals = usize::try_from(3 - exponent).unwrap_or_default();
    let text = format!("{number:.decimals$}");
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    }
}

/// `FxNames.Pretty`: `particleSpeed2` as `Particle Speed 2`.
fn pretty_name(name: &str) -> String {
    let mut pretty = String::with_capacity(name.len() + 4);
    let mut last: Option<char> = None;
    for c in name.chars() {
        let Some(before) = last.replace(c) else {
            pretty.extend(c.to_uppercase());
            continue;
        };
        let is_word = c.is_uppercase() && !before.is_uppercase();
        let is_number = c.is_numeric() && !before.is_numeric() && before != '_';
        if is_word || is_number {
            pretty.push(' ');
        }
        pretty.push(c);
    }
    pretty
}

/// The nodes in the order of the tree with their paths, as [`PlaceInEffect::Node`] has them.
fn node_paths(effect: &FxEffect) -> Vec<(String, ItemId)> {
    let mut nodes = Vec::new();
    let mut stack: Vec<_> = effect.root().map(|root| (String::new(), root)).into_iter().collect();
    while let Some((path, id)) = stack.pop() {
        let children = effect.node(id).map(|node| node.children).unwrap_or_default();
        for (index, child) in children.into_iter().enumerate().rev() {
            stack.push((if path.is_empty() { index.to_string() } else { format!("{path}/{index}") }, child));
        }
        nodes.push((path, id));
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_four_digits() {
        for (number, text) in [
            (0.0, "0"),
            (1.0, "1"),
            (0.123_456, "0.1235"),
            (12.0, "12"),
            (-3.140_15, "-3.14"),
            (9999.6, "1E+04"),
            (12345.0, "1.234E+04"),
            (1234.4, "1234"),
            (0.000_123_45, "0.0001234"),
            (0.000_01, "1E-05"),
            (0.000_012_345, "1.234E-05"),
            (1235.5, "1236"),
            (123_456.0, "1.235E+05"),
        ] {
            assert_eq!(short(number), text);
        }
    }

    #[test]
    fn names_are_made_readable() {
        assert_eq!(pretty_name("particleSpeed2"), "Particle Speed 2");
        assert_eq!(pretty_name("unk_ds3_p1_2"), "Unk_ds 3_p 1_2");
        assert_eq!(pretty_name("RGBColor"), "RGBColor");
    }
}
