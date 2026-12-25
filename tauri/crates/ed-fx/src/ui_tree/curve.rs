//! `fx/curve`: the curve editor (`FxCurveEditor.cs`).
//!
//! The page has no copy of the curve. Each change is an [`CurveEdit`] of the curve as it is in the effect, and what is drawn
//! while a key is dragged is what a live edit left in the effect.

use sb_contract::{AppError, Changes, DocId, Project, Registry, Result};
use sb_fx::fxr3::{FxrCurve, FxrModifier, FxrPropertyFunction as Function};
use sb_fxmodel::fx_model::{curves, modifiers, FxContent, FxCurveContent, FxEffect, FxValue, ItemId, ValuePath};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

use super::inspector::action_name;
use super::names::Names;
use super::state::shown;
use crate::core::pretty_name;
use crate::edits::{edit_values, text_of, CurveData, CurveFunction, Target};
use crate::ui_list::FxViews;

pub(super) fn register(r: &mut Registry) {
    r.query("fx/curve", |project, args: ReadFxCurve| read(project, args.view, args.edit.as_ref()));
    r.edit("fx/curve/edit", |project, args: EditFxCurve| edit(project, args));
}

#[derive(Debug, Deserialize, TS)]
struct ReadFxCurve {
    view: u32,
    /// Shows the curve as it would be then, for a drag while the live preview is off.
    #[serde(default)]
    edit: Option<CurveEdit>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct EditFxCurve {
    view: u32,
    doc: DocId,
    #[ts(type = "number")]
    action: ItemId,
    /// The index of the value.
    value: usize,
    edit: CurveEdit,
    /// While a key is dragged. The curve goes back with the next edit, so the last one has to come without this.
    #[serde(default)]
    is_live: bool,
}

/// Which numbers of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "FxKeyPart")]
pub enum KeyPart {
    Value,
    /// The first control point of Bezier, the incoming tangent of Hermite.
    Before,
    /// The second control point of Bezier, the outgoing tangent of Hermite.
    After,
}

/// A change of a curve as the curve editor shows it. `component` matters only for ComponentHermite, whose components have
/// keys of their own.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(rename = "FxCurveEdit")]
pub enum CurveEdit {
    Function {
        function: CurveFunction,
    },
    Loop {
        repeats: bool,
    },
    /// The length that ComponentHermite stores.
    Duration {
        duration: f32,
    },
    Constant {
        values: Vec<f32>,
    },
    /// Without a position it goes after the last one.
    AddKey {
        component: usize,
        position: Option<f32>,
    },
    RemoveKey {
        component: usize,
        key: usize,
    },
    /// Drags a key: its position, and the value of the component.
    Drag {
        component: usize,
        key: usize,
        position: f32,
        value: f32,
    },
    Position {
        component: usize,
        key: usize,
        position: f32,
    },
    Values {
        component: usize,
        key: usize,
        part: KeyPart,
        values: Vec<f32>,
    },
}

/// Which of the bands around a curve.
#[derive(Debug, Serialize, TS)]
#[ts(rename = "FxCurveBand")]
struct Band {
    name: String,
    component: usize,
    low: Vec<f32>,
    high: Vec<f32>,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "FxCurveGraph")]
struct Graph {
    /// The time that it shows, from 0.
    span: f32,
    /// The values of each component, at even distances over the span.
    lines: Vec<Vec<f32>>,
    /// Where random modifiers can take the values.
    bands: Vec<Band>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxModifier")]
struct Modifier {
    #[serde(rename = "type")]
    kind: i32,
    name: String,
    /// The keys of the texts of its ranges, with a number for each component.
    ranges: Vec<Range>,
    seeds: Vec<u32>,
    /// Which of the game's values gives the factor. None for a random one.
    external: Option<i32>,
    /// The factor by that value.
    factor: Option<CurveData>,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "FxModifierRange")]
struct Range {
    name: String,
    values: Vec<f32>,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "FxModifierType")]
struct ModifierType {
    #[serde(rename = "type")]
    kind: i32,
    name: String,
}

/// The curve that a view edits.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ShownFxCurve")]
struct Curve {
    doc: DocId,
    #[ts(type = "number")]
    action: ItemId,
    value: usize,
    title: String,
    description: Option<String>,
    /// The key of the text for what its position is, or its name if there is none.
    argument: Option<String>,
    is_converted: bool,
    is_color: bool,
    /// Whether only its keys can be changed.
    is_fixed: bool,
    /// The tangents of Hermite are the angles as stored.
    curve: CurveData,
    /// Of ComponentHermite.
    duration: f32,
    functions: Vec<CurveFunction>,
    graph: Graph,
    /// None if the game has none.
    modifiers: Option<Vec<Modifier>>,
    modifier_types: Vec<ModifierType>,
}

/// What a value is, and its curve.
struct Found {
    index: usize,
    value: FxValue,
    content: FxCurveContent,
}

fn find(effect: &FxEffect, action: ItemId, name: &str) -> Option<Found> {
    let mut values = effect.values(action)?;
    let index = values.iter().position(|value| value.name == name)?;
    let mut value = values.swap_remove(index);
    let FxContent::Curve(content) = std::mem::replace(&mut value.content, FxContent::Nothing) else { return None };
    Some(Found { index, value, content })
}

fn read(project: &Project, view: u32, edit: Option<&CurveEdit>) -> Result<Option<Curve>> {
    let Some(shown) = shown(project, view)? else { return Ok(None) };
    let item = project.parts.get::<FxViews>()?.get(view)?.item();
    let (Some(item), Some(name)) = (item, &shown.tree.property) else { return Ok(None) };
    let effect = shown.effect;
    let Some(action) = effect.action(item).filter(|action| action.is_typed) else { return Ok(None) };
    let Some(Found { index, value, content }) = find(effect, item, name) else { return Ok(None) };
    let factors = &content.display_factors;
    let mut curve = curves::to_editable(&content.curve, factors);
    if let Some(edit) = edit {
        edit.run(&mut curve)?;
        curves::sort_keys(&mut curve);
    }
    let names = Names(text_of(project));
    let stored: Option<Vec<_>> = match &**effect {
        FxEffect::Fxr(effect) => Some(effect.modifiers(item, index.into())),
        _ => None,
    };
    let types: Vec<i32> = match &**effect {
        FxEffect::Fxr(effect) => modifiers::modifier_types(effect.game()).collect(),
        _ => Vec::new(),
    };
    let functions = match &**effect {
        FxEffect::Fxr(effect) => curves::functions(effect.game()),
        _ => vec![curve.function],
    };
    let graph = Graph::new(&curve, stored.as_deref().unwrap_or_default(), factors, value.is_color);
    let Some(mut data) = CurveData::new(&curve) else { return Ok(None) };
    if !curves::is_keyed(curve.function) {
        // Zero and One are how a constant is stored
        data.function = CurveFunction::Constant;
        data.constant.get_or_insert_with(|| vec![0.0; curve.components()]);
    }
    let settings = project.shared.get::<Settings>();
    Ok(Some(Curve {
        doc: shown.entry.id(),
        action: item,
        value: index,
        title: format!("{}: {}", action_name(&action), pretty_name(&value.name)),
        description: value.description.filter(|_| settings.fx_editor.FxEditor_Inspector_Show_Descriptions),
        argument: value.argument.map(|argument| match &*argument {
            "ParticleAge" => names.get("FX_Argument_ParticleAge"),
            "ActiveTime" => names.get("FX_Argument_ActiveTime"),
            "EmissionTime" => names.get("FX_Argument_EmissionTime"),
            "Constant0" => names.get("FX_Argument_Constant0"),
            _ => argument,
        }),
        is_converted: value.is_converted,
        is_color: value.is_color,
        is_fixed: content.is_shape_fixed,
        curve: data,
        duration: curve.duration,
        functions: functions.into_iter().filter_map(CurveFunction::of).collect(),
        graph,
        modifiers: stored.map(|list| list.iter().map(|modifier| Modifier::new(&names, modifier, factors)).collect()),
        modifier_types: types
            .into_iter()
            .map(|kind| ModifierType { kind, name: modifiers::modifier_name(kind) })
            .collect(),
    }))
}

/// How many points of a line.
const POINTS: usize = 256;

impl Graph {
    fn new(curve: &FxrCurve, modifiers: &[Arc<FxrModifier>], factors: &[f32], is_color: bool) -> Self {
        let is_keyed = curves::is_keyed(curve.function);
        let stored = if curve.function == Function::ComponentHermite { curve.duration } else { 0.0 };
        let end = curve.sequence_duration().max(stored);
        // Some more than the last key, or a second round of a loop
        let span = if is_keyed { (end * if curve.r#loop { 2.0 } else { 1.25 }).max(0.1) } else { 1.0 };
        let mut lines = vec![Vec::with_capacity(POINTS); curve.components()];
        for point in 0..POINTS {
            let values = curves::value(curve, span * point as f32 / (POINTS - 1) as f32);
            for (line, value) in lines.iter_mut().zip(values) {
                line.push(if value.is_finite() { value } else { 0.0 });
            }
        }
        let names = if is_color { ["R", "G", "B", "A"] } else { ["X", "Y", "Z", "W"] };
        let mut bands = Vec::new();
        for modifier in modifiers.iter().filter(|modifier| modifiers::is_random(modifier.modifier_type())) {
            let ranges = modifiers::ranges(modifier, factors);
            let name = modifiers::modifier_name(modifier.modifier_type());
            for (component, line) in lines.iter().enumerate() {
                let range = |index: usize| ranges.get(index).and_then(|range| range.get(component)).copied();
                let first = range(0).unwrap_or(0.0);
                let around = |value: f32| match &*name {
                    "RandomRange" => (value + first, value + range(1).unwrap_or(0.0)),
                    "RandomFraction" => (value - (value * first).abs(), value + (value * first).abs()),
                    _ => (value - first, value + first),
                };
                let (low, high) = line.iter().copied().map(around).unzip();
                bands.push(Band { name: format!("{name} {}", names[component]), component, low, high });
            }
        }
        Self { span, lines, bands }
    }
}

impl Modifier {
    fn new(names: &Names, modifier: &FxrModifier, factors: &[f32]) -> Self {
        let kind = modifier.modifier_type();
        let name = modifiers::modifier_name(kind);
        let is_random = modifiers::is_random(kind);
        let titles = match &*name {
            "RandomRange" => ["FX_CurveEditor_Modifier_Min", "FX_CurveEditor_Modifier_Max"],
            "RandomFraction" => ["FX_CurveEditor_Modifier_Fraction"; 2],
            _ => ["FX_CurveEditor_Modifier_Delta"; 2],
        };
        let ranges = if is_random { modifiers::ranges(modifier, factors) } else { Vec::new() };
        let factor = modifier.properties.first().filter(|_| !is_random);
        Self {
            kind,
            name,
            ranges: ranges
                .into_iter()
                .zip(titles)
                .map(|(values, title)| Range { name: names.get(title), values })
                .collect(),
            seeds: if is_random { modifiers::seeds(modifier) } else { Vec::new() },
            external: (!is_random).then(|| modifiers::external_id(modifier)),
            factor: factor.and_then(|factor| CurveData::new(&FxrCurve::decode(factor).ok()?)),
        }
    }
}

// ---- Changes ----

fn edit(project: &mut Project, args: EditFxCurve) -> Result<Option<Changes>> {
    let EditFxCurve { view, doc, action, value, edit, is_live } = args;
    edit_values(project, Target { view, doc, item: action, live: is_live }, "FX_Edit_Value", move |effect| {
        let path = ValuePath::from(value);
        let Some(FxContent::Curve(content)) = effect.value(action, path).map(|value| value.content) else {
            return Err(AppError::invalid("This value is no curve"));
        };
        let is_shape = matches!(edit, CurveEdit::Function { .. } | CurveEdit::Loop { .. } | CurveEdit::Duration { .. });
        if content.is_shape_fixed && is_shape {
            return Err(AppError::invalid("Only the keys of this curve can be changed"));
        }
        let factors = &content.display_factors;
        let mut curve = curves::to_editable(&content.curve, factors);
        edit.run(&mut curve)?;
        curves::sort_keys(&mut curve);
        let mut curve = curves::to_display(&curve, factors);
        curves::normalize(&mut curve);
        Ok(effect.set_curve(action, path, &curve)?)
    })
}

impl CurveEdit {
    fn run(&self, curve: &mut FxrCurve) -> Result<()> {
        let is_keyed = curves::is_keyed(curve.function);
        let no_key = || AppError::invalid("The curve doesn't have this key");
        let components = curve.components();
        let is_by_component = curve.function == Function::ComponentHermite;
        let count = if is_by_component { 1 } else { components };
        let has_tangents = matches!(curve.function, Function::Bezier | Function::Hermite) || is_by_component;
        let fits = |values: &[f32], count: usize| match values.len() == count {
            true => Ok(()),
            false => Err(AppError::invalid("The value has another number of components")),
        };
        match self {
            Self::Function { function } => *curve = curves::convert(curve, function.stored()),
            Self::Loop { repeats } => curve.r#loop = *repeats,
            Self::Duration { duration } => curve.duration = duration.max(0.0),
            Self::Constant { values } => {
                fits(values, components)?;
                if is_keyed {
                    return Err(AppError::invalid("The curve has keys"));
                }
                curve.function = Function::Constant;
                curve.constant = Some(values.clone());
            }
            Self::AddKey { component, position } => {
                let after_last = || {
                    let keys = curves::keys(curve, *component);
                    let at = |back: usize| Some(keys.get(keys.len().checked_sub(back)?)?.position);
                    let last = at(1).unwrap_or(0.0);
                    let gap = at(2).map_or(0.1, |before| last - before);
                    last + if gap > 0.0 { gap } else { 0.1 }
                };
                let position = position.map_or_else(after_last, |position| position.max(0.0));
                if !is_keyed || curves::add_key(curve, *component, position).is_none() {
                    return Err(no_key());
                }
            }
            Self::RemoveKey { component, key } => {
                if !is_keyed || !curves::remove_key(curve, *component, *key) {
                    return Err(no_key());
                }
            }
            Self::Drag { component, key, .. }
            | Self::Position { component, key, .. }
            | Self::Values { component, key, .. } => {
                let keys = curves::keys_mut(curve, *component).filter(|_| is_keyed);
                let key = keys.and_then(|keys| keys.get_mut(*key)).ok_or_else(no_key)?;
                match self {
                    Self::Position { position, .. } => key.position = position.max(0.0),
                    Self::Drag { position, value, .. } => {
                        key.position = position.max(0.0);
                        let at = if is_by_component { 0 } else { *component };
                        *key.value.get_mut(at).ok_or_else(no_key)? = *value;
                    }
                    Self::Values { part: KeyPart::Value, values, .. } => {
                        fits(values, count)?;
                        key.value.clone_from(values);
                    }
                    Self::Values { part, values, .. } if has_tangents => {
                        fits(values, count)?;
                        let zeros = || Some(vec![0.0; count]);
                        key.r#in = key.r#in.take().or_else(zeros);
                        key.out = key.out.take().or_else(zeros);
                        let numbers = if *part == KeyPart::Before { &mut key.r#in } else { &mut key.out };
                        *numbers = Some(values.clone());
                    }
                    _ => return Err(AppError::invalid("The keys of this curve have no tangents")),
                }
            }
        }
        Ok(())
    }
}
