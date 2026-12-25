//! `fx/inspector`: what the selected part of an effect holds (`FxInspector.cs`).

use sb_contract::{DocId, Project, Registry, Result};
use sb_fx::fxr3::{FxrAction, FxrCurve, FxrPropertyFunction};
use sb_fxmodel::fx_model::{
    modifiers, FxAction, FxContent, FxCurveContent, FxEffect, FxExpression, FxExpressionKind, FxFileType, FxItemKind,
    FxResourceListKind, FxState, FxTransition, FxValue, ItemId,
};
use sb_fxmodel::fx_runtime::config_index;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::files::FxResourceValue;
use super::names::Names;
use super::state::{shown, Shown};
use crate::core::{general, pretty_name, FxBank, ResourceKind};
use crate::edits::{plain, text_of};
use crate::ui_list::FxViews;

pub(super) fn register(r: &mut Registry) {
    r.query("fx/inspector", |project, args: InspectFx| inspect(project, args.view));
}

#[derive(Debug, Deserialize, TS)]
struct InspectFx {
    view: u32,
}

/// The selected part.
#[derive(Debug, Serialize, TS)]
#[ts(rename = "InspectedFx")]
struct Inspected {
    doc: DocId,
    #[ts(type = "number")]
    item: ItemId,
    content: Content,
}

#[derive(Debug, Serialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
#[ts(rename = "InspectedFxPart")]
#[allow(clippy::large_enum_variant)] // There is only one
enum Content {
    Node {
        text: String,
        /// Of an effect of Demon's Souls or Dark Souls II: the numbers of what it uses, by their kinds.
        lists: Option<Vec<ResourceNumbers>>,
    },
    Config {
        text: String,
    },
    State(State),
    Action(Action),
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "FxResourceNumbers")]
struct ResourceNumbers {
    kind: String,
    ids: Vec<i32>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "InspectedFxState")]
struct State {
    #[ts(type = "number")]
    item: ItemId,
    index: usize,
    /// Whether the conditions are those of the newer games: two sides, which can be of any type.
    is_newer: bool,
    /// Of the newer games: how many nodes use another config than in the first state.
    changed: usize,
    /// How many states the exits can lead to.
    states: usize,
    exits: Vec<Exit>,
    /// Which of them is selected.
    #[ts(type = "number | null")]
    exit: Option<ItemId>,
    actions: Vec<Named>,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "NamedFxItem")]
struct Named {
    #[ts(type = "number")]
    item: ItemId,
    name: String,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxExit")]
struct Exit {
    #[ts(type = "number")]
    item: ItemId,
    name: String,
    /// The index of a state, or -1 for the end.
    target: i32,
    condition: Part,
    is_editable: bool,
}

/// A part of a condition.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxConditionPart")]
struct Part {
    kind: PartKind,
    text: String,
    operator: Option<String>,
    /// What the operator can be changed to.
    operators: Vec<String>,
    value: Option<f64>,
    index: i32,
    parts: Vec<Self>,
    is_editable: bool,
    /// Of the newer games: the type of a side as the file has it. -4 is a number, -3 a value of the game, -2 unknown,
    /// -1 the time in the state.
    side_type: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FxPartKind")]
enum PartKind {
    Compare,
    /// "And" or "or".
    Logic,
    Not,
    Number,
    External,
    Argument,
    /// It has only a name.
    Named,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "InspectedFxAction")]
struct Action {
    title: String,
    slot: Option<String>,
    description: Option<String>,
    /// Why only the raw data is shown, if the values can't be.
    raw_reason: Option<String>,
    values: Vec<Value>,
    /// Which value the curve editor shows.
    property: Option<String>,
    raw: Option<Raw>,
}

/// The data as the file has it.
#[derive(Debug, Default, Serialize, TS)]
#[ts(rename = "RawFxAction")]
struct Raw {
    lines: Vec<String>,
    /// Of the newer games.
    words: Vec<Words>,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "RawFxWords")]
struct Words {
    title: String,
    /// In hexadecimal, as an integer, and as a float.
    rows: Vec<[String; 3]>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxValue")]
struct Value {
    index: usize,
    name: String,
    label: String,
    tip: String,
    is_unknown: bool,
    is_stored: bool,
    content: ValueContent,
    /// Of Demon's Souls and Dark Souls II: how the game can store the value. Empty if it is no choice.
    types: Vec<TypeChoice>,
    /// The names of what varies a curve.
    modifiers: Vec<String>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxTypeChoice")]
struct TypeChoice {
    file_type: i32,
    name: String,
    is_current: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "FxChoice")]
struct Choice {
    name: String,
    value: i32,
    description: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
#[ts(rename = "FxValueContent")]
enum ValueContent {
    Flag {
        value: bool,
    },
    Choice {
        value: i32,
        choices: Vec<Choice>,
    },
    Resource {
        value: i32,
        resource: FxResourceValue,
        /// Whether it is stored as a curve.
        is_curve: bool,
    },
    Integer {
        value: i32,
    },
    Numbers {
        values: Vec<f64>,
        is_color: bool,
        /// Whether it is a curve that never changes.
        is_curve: bool,
    },
    Curve {
        summary: String,
        keys: Vec<String>,
    },
    Call {
        #[ts(type = "number")]
        item: ItemId,
        name: String,
    },
    /// What can't be changed here.
    Text {
        text: String,
        /// Whether it is another value times a factor.
        is_wrapped: bool,
    },
}

fn joined(numbers: impl IntoIterator<Item = f64>) -> String {
    numbers.into_iter().map(|number| general(number, 6)).collect::<Vec<_>>().join(", ")
}

fn list_text(list: &[i32]) -> String {
    list.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
}

const NOTHING: &str = "—";

fn inspect(project: &Project, view: u32) -> Result<Option<Inspected>> {
    let Some(shown) = shown(project, view)? else { return Ok(None) };
    let Some(item) = project.parts.get::<FxViews>()?.get(view)?.item() else { return Ok(None) };
    let names = Names(text_of(project));
    let effect = shown.effect;
    let content = match effect.kind_of(item) {
        Some(FxItemKind::Node) => node(&names, effect, item),
        Some(FxItemKind::Config) => effect.config(item).map(|config| Content::Config {
            text: names.with("FX_Inspector_Config", &[&names.config(&config), &config.actions.len().to_string()]),
        }),
        Some(FxItemKind::State) => {
            effect.state(item).map(|state| Content::State(State::new(&names, &shown, state, None)))
        }
        Some(FxItemKind::Exit) => {
            let state = effect.place(item).and_then(|place| effect.state(place.parent?));
            state.map(|state| Content::State(State::new(&names, &shown, state, Some(item))))
        }
        Some(FxItemKind::Action) => action(project, &names, &shown, item)?.map(Content::Action),
        None => None,
    };
    Ok(content.map(|content| Inspected { doc: shown.entry.id(), item, content }))
}

fn node(names: &Names, effect: &FxEffect, item: ItemId) -> Option<Content> {
    let node = effect.node(item)?;
    let count = |count: usize| count.to_string();
    let configs = node.configs.as_ref().map_or(0, Vec::len);
    let lists = node.resource_lists.iter().map(|(kind, ids)| ResourceNumbers {
        kind: names.get(match kind {
            FxResourceListKind::Models => "FX_Resource_List_Models",
            FxResourceListKind::Textures => "FX_Resource_List_Textures",
            FxResourceListKind::Unknown3 => "FX_Resource_List_Unknown3",
            FxResourceListKind::Actions => "FX_Resource_List_Actions",
            FxResourceListKind::Effects => "FX_Resource_List_Effects",
        }),
        ids: ids.clone(),
    });
    Some(Content::Node {
        text: names.with(
            "FX_Inspector_Node",
            &[&names.node(&node), &count(configs), &count(node.actions.len()), &count(node.children.len())],
        ),
        lists: (!node.resource_lists.is_empty()).then(|| lists.collect()),
    })
}

// ---- States ----

impl State {
    fn new(names: &Names, shown: &Shown, state: FxState, exit: Option<ItemId>) -> Self {
        let effect = shown.effect;
        let is_newer = matches!(**effect, FxEffect::Fxr(_));
        let action = |item: &ItemId| Some(Named { item: *item, name: names.action(&effect.action(*item)?) });
        Self {
            item: state.id,
            index: state.index,
            is_newer,
            changed: if is_newer { changed_configs(shown, state.index) } else { 0 },
            states: states_with(shown, state.id),
            exits: state.transitions.iter().map(|exit| Exit::new(names, exit, is_newer)).collect(),
            exit,
            actions: state.actions.iter().filter_map(action).collect(),
        }
    }
}

/// How many states there are in the list that a state is in.
fn states_with(shown: &Shown, state: ItemId) -> usize {
    let has = |states: &[FxState]| states.iter().any(|known| known.id == state);
    if has(&shown.states) {
        return shown.states.len();
    }
    let mut stack: Vec<ItemId> = shown.root.into_iter().collect();
    while let Some(node) = stack.pop().and_then(|id| shown.effect.node(id)) {
        if let Some(states) = node.states.filter(|states| has(states)) {
            return states.len();
        }
        stack.extend(node.children);
    }
    0
}

/// How many nodes use another config in a state than in the first.
fn changed_configs(shown: &Shown, state: usize) -> usize {
    let mut stack: Vec<ItemId> = shown.root.into_iter().collect();
    let mut changed = 0;
    while let Some(id) = stack.pop() {
        let Some(node) = shown.effect.node(id) else { continue };
        let configs = node.configs.as_ref().map_or(0, Vec::len);
        let map = node.state_config_map.as_deref().filter(|map| !map.is_empty());
        let index = |state: usize| config_index(map, configs, state as i32);
        changed += usize::from(map.is_some() && index(state) != index(0));
        stack.extend(node.children);
    }
    changed
}

impl Exit {
    fn new(names: &Names, exit: &FxTransition, is_newer: bool) -> Self {
        let mut condition = Part::new(names, &exit.condition);
        if is_newer {
            condition.is_editable = true;
            condition.operators = ["==", "!=", "<", "<="].map(str::to_owned).into();
            for (part, side) in condition.parts.iter_mut().zip(&exit.condition.operands) {
                part.is_editable = true;
                part.side_type = Some(match side.kind {
                    FxExpressionKind::Constant => -4,
                    FxExpressionKind::External => -3,
                    _ => side.index,
                });
            }
        }
        Self {
            item: exit.id,
            name: names.exit(exit),
            target: exit.target_state,
            condition,
            is_editable: is_newer || exit.is_editable,
        }
    }
}

impl Part {
    fn new(names: &Names, part: &FxExpression) -> Self {
        Self {
            kind: match part.kind {
                FxExpressionKind::Compare => PartKind::Compare,
                FxExpressionKind::And | FxExpressionKind::Or => PartKind::Logic,
                FxExpressionKind::Not => PartKind::Not,
                FxExpressionKind::Constant => PartKind::Number,
                FxExpressionKind::External => PartKind::External,
                FxExpressionKind::ArgumentA | FxExpressionKind::ArgumentB => PartKind::Argument,
                _ => PartKind::Named,
            },
            text: names.expression(part),
            operator: part.operator.map(str::to_owned),
            operators: part.operators.iter().map(|operator| (*operator).to_owned()).collect(),
            value: part.value.map(plain),
            index: part.index,
            parts: part.operands.iter().map(|part| Self::new(names, part)).collect(),
            is_editable: part.is_editable,
            side_type: None,
        }
    }
}

// ---- Actions ----

fn action(project: &Project, names: &Names, shown: &Shown, item: ItemId) -> Result<Option<Action>> {
    let effect = shown.effect;
    let (Some(action), Some(values)) = (effect.action(item), effect.values(item)) else { return Ok(None) };
    let settings = project.shared.get::<Settings>();
    let settings = &settings.fx_editor;
    let type_id = action.type_id.to_string();
    let raw_reason = (!action.is_typed).then(|| match action.has_layout {
        true => names.get("FX_Inspector_Does_Not_Fit"),
        false => names.with("FX_Inspector_No_Layout", &[&game_name(effect)]),
    });
    let raw = (raw_reason.is_some() || settings.FxEditor_Inspector_Show_Raw).then(|| match &**effect {
        FxEffect::Fxr(effect) => effect.action(item).map(|action| Raw::of_words(names, action)).unwrap_or_default(),
        _ => Raw::of_values(&values),
    });
    let reader = Reader { bank: project.parts.get::<FxBank>()?, names, shown, item };
    Ok(Some(Action {
        title: match &action.name {
            Some(name) => format!("{name} ({type_id})"),
            None => names.with("FX_Action_Unknown", &[&type_id]),
        },
        slot: action.slot,
        description: action.description.filter(|_| settings.FxEditor_Inspector_Show_Descriptions),
        raw_reason,
        values: match raw {
            Some(_) => Vec::new(),
            None => values.into_iter().enumerate().map(|(index, value)| reader.read(index, value)).collect(),
        },
        property: shown.tree.property.clone(),
        raw,
    }))
}

fn game_name(effect: &FxEffect) -> String {
    match effect {
        FxEffect::Fxr(effect) => format!("{:?}", effect.game()).to_uppercase(),
        FxEffect::Dlse(effect) => format!("{:?}", effect.game()),
        FxEffect::Fxr1(effect) => format!("{:?}", effect.game()),
    }
}

/// `ComponentHermite, 4 keys, loops`
pub(super) fn curve_summary(names: &Names, curve: &FxrCurve) -> String {
    let loops = if curve.r#loop { names.get("FX_Inspector_Curve_Loop") } else { String::new() };
    let keys = curve.component_keyframes.as_ref().filter(|_| is_by_component(curve));
    let count = keys.map_or(curve.keyframes.len(), |lists| lists.iter().map(Vec::len).sum());
    names.with("FX_Inspector_Curve_Summary", &[&format!("{:?}", curve.function), &count.to_string(), &loops])
}

fn is_by_component(curve: &FxrCurve) -> bool {
    curve.function == FxrPropertyFunction::ComponentHermite
}

/// Every key as a line.
fn key_lines(names: &Names, curve: &FxrCurve) -> Vec<String> {
    let short = |number: &f32| general(f64::from(*number), 5);
    let line = |key: &sb_fx::fxr3::FxrKeyframe| {
        format!("{}: {}", short(&key.position), key.value.iter().map(short).collect::<Vec<_>>().join(", "))
    };
    if !is_by_component(curve) {
        return curve.keyframes.iter().map(line).collect();
    }
    let lists = curve.component_keyframes.iter().flatten().enumerate();
    lists
        .flat_map(|(index, keys)| {
            let title = names.with("FX_Inspector_Component", &[&index.to_string()]);
            std::iter::once(title).chain(keys.iter().map(line))
        })
        .collect()
}

/// One line for any value: its numbers, keys, list, argument or call.
fn summary(names: &Names, effect: &FxEffect, value: &FxValue) -> String {
    match &value.content {
        FxContent::Argument { index, extra } if *index >= 0 || !extra.is_empty() => {
            names.with("FX_Inspector_Argument_Value", &[&index.to_string(), &list_text(extra)])
        }
        FxContent::Call(item) => {
            let name = effect.action(*item).map(|action| names.action(&action));
            name.map_or_else(|| NOTHING.to_owned(), |name| format!("→ {name}"))
        }
        FxContent::Wrapped { inner, factor } => {
            let factor = joined(factor.iter().copied());
            names.with("FX_Inspector_Wrapped", &[&summary(names, effect, inner), &factor])
        }
        FxContent::Curve(content) => curve_summary(names, &content.curve),
        FxContent::List(list) => list_text(list.as_deref().unwrap_or_default()),
        FxContent::Numbers(numbers) => joined(numbers.iter().copied()),
        FxContent::Unreadable(why) => why.clone(),
        FxContent::Nothing | FxContent::Argument { .. } => NOTHING.to_owned(),
    }
}

/// The name of a type in the file, as `Name (number)`.
fn type_text(file_type: &FxFileType) -> String {
    format!("{} ({})", file_type.name.as_deref().unwrap_or(&file_type.id.to_string()), file_type.id)
}

struct Reader<'a> {
    bank: &'a FxBank,
    names: &'a Names,
    shown: &'a Shown<'a>,
    item: ItemId,
}

impl Reader<'_> {
    fn read(&self, index: usize, value: FxValue) -> Value {
        let modifiers = match &value.content {
            FxContent::Curve(content) => {
                content.modifier_types.iter().map(|kind| modifiers::modifier_name(*kind)).collect()
            }
            _ => Vec::new(),
        };
        Value {
            index,
            label: pretty_name(&value.name),
            tip: self.tip(&value),
            is_unknown: value.is_unknown,
            is_stored: value.is_stored,
            types: self.types(index, &value),
            modifiers,
            content: self.content(&value),
            name: value.name,
        }
    }

    fn tip(&self, value: &FxValue) -> String {
        let names = self.names;
        let mut lines = vec![value.name.clone()];
        lines.extend(value.description.clone());
        lines.extend(value.file_type.as_ref().map(|file_type| {
            let name = file_type.name.as_deref().unwrap_or("?");
            names.with("FX_Inspector_Value_Type", &[name, &file_type.id.to_string()])
        }));
        lines.extend(value.argument.as_ref().map(|argument| names.with("FX_Inspector_Argument", &[argument])));
        lines.extend(value.is_converted.then(|| names.get("FX_Inspector_Converted")));
        lines.extend((!value.is_stored).then(|| names.get("FX_Inspector_Not_Stored")));
        lines.join("\n\n")
    }

    fn types(&self, index: usize, value: &FxValue) -> Vec<TypeChoice> {
        let FxEffect::Dlse(effect) = &**self.shown.effect else { return Vec::new() };
        let Some(current) = &value.file_type else { return Vec::new() };
        let choice = |choice: FxFileType| TypeChoice {
            file_type: choice.id,
            name: type_text(&choice),
            is_current: choice.id == current.id,
        };
        effect.type_choices(self.item, index).into_iter().map(choice).collect()
    }

    fn resource(&self, value: &FxValue, id: f64) -> Option<FxResourceValue> {
        let kind = ResourceKind::from_schema(value.resource.as_deref()?)?;
        Some(FxResourceValue::new(self.bank, self.shown.entry.id(), kind, value.texture_type.clone(), id as i32))
    }

    fn content(&self, value: &FxValue) -> ValueContent {
        use sb_fxmodel::fx_model::FxValueKind as Kind;
        match (&value.content, value.kind) {
            (FxContent::Numbers(numbers), Kind::Bool) => {
                ValueContent::Flag { value: numbers.first().is_some_and(|number| *number != 0.0) }
            }
            (FxContent::Numbers(numbers), Kind::Int) => {
                let number = numbers.first().copied().unwrap_or(0.0);
                let value_now = number as i32;
                if value.enum_name.is_some() && !value.enum_members.is_empty() {
                    let choices = value.enum_members.iter().map(|member| Choice {
                        name: format!("{} ({})", member.name, member.value),
                        value: member.value,
                        description: member.description.clone(),
                    });
                    return ValueContent::Choice { value: value_now, choices: choices.collect() };
                }
                match self.resource(value, number) {
                    Some(resource) => ValueContent::Resource { value: value_now, resource, is_curve: false },
                    None => ValueContent::Integer { value: value_now },
                }
            }
            (FxContent::Numbers(numbers), _) => ValueContent::Numbers {
                values: numbers.iter().copied().map(plain).collect(),
                is_color: value.is_color,
                is_curve: false,
            },
            (FxContent::Curve(content), _) => self.curve(value, content),
            (FxContent::Call(item), _) => {
                ValueContent::Call { item: *item, name: summary(self.names, self.shown.effect, value) }
            }
            (FxContent::List(list), _) if list.as_ref().is_none_or(Vec::is_empty) => {
                ValueContent::Text { text: NOTHING.to_owned(), is_wrapped: false }
            }
            (content, _) => ValueContent::Text {
                text: summary(self.names, self.shown.effect, value),
                is_wrapped: matches!(content, FxContent::Wrapped { .. }),
            },
        }
    }

    fn curve(&self, value: &FxValue, content: &FxCurveContent) -> ValueContent {
        let Some(constant) = &content.curve.constant else {
            return ValueContent::Curve {
                summary: curve_summary(self.names, &content.curve),
                keys: key_lines(self.names, &content.curve),
            };
        };
        if let [id] = constant[..] {
            let id = f64::from(id.round_ties_even());
            if let Some(resource) = self.resource(value, id) {
                return ValueContent::Resource { value: id as i32, resource, is_curve: true };
            }
        }
        let values = constant.iter().map(|number| plain((*number).into())).collect();
        ValueContent::Numbers { values, is_color: value.is_color, is_curve: true }
    }
}

// ---- Raw data ----

impl Raw {
    fn of_values(values: &[FxValue]) -> Self {
        let line = |value: &FxValue| match &value.content {
            FxContent::Numbers(numbers) => format!("{}  {}", value.name, joined(numbers.iter().copied())),
            _ => format!("{}  {:?}", value.name, value.kind),
        };
        Self { lines: values.iter().map(line).collect(), words: Vec::new() }
    }

    fn of_words(names: &Names, action: &FxrAction) -> Self {
        let words = [("FX_Inspector_Raw_Fields1", &action.fields1), ("FX_Inspector_Raw_Fields2", &action.fields2)];
        let row = |word: &u32| {
            let float = general(f32::from_bits(*word).into(), 6);
            [format!("0x{word:08X}"), (*word as i32).to_string(), float]
        };
        let words = words.into_iter().filter(|(_, words)| !words.is_empty());
        let mut lines = vec![format!("Unk02 {}  Unk03 {}  Unk04 {}", action.unk02, action.unk03, action.unk04)];
        for (list, name) in [(&action.properties1, "P1"), (&action.properties2, "P2")] {
            for (index, property) in list.iter().enumerate() {
                let constant = FxrCurve::decode(property).ok().and_then(|curve| curve.constant);
                let text = match constant {
                    Some(constant) => joined(constant.into_iter().map(f64::from)),
                    None => format!("{:?}, {} words", property.function, property.fields.len()),
                };
                let loops = if property.r#loop { " loop" } else { "" };
                let count = property.modifiers.len();
                let more = if count > 0 { format!("  (+{count} mod)") } else { String::new() };
                lines.push(format!(
                    "{name}[{index}]  {:?} {:?}{loops}: {text}{more}",
                    property.value_type, property.function
                ));
            }
        }
        let lists = action.section10s.iter().enumerate();
        lines.extend(lists.map(|(index, list)| format!("S10[{index}]  {}", list_text(list))));
        Self {
            lines,
            words: words
                .map(|(title, words)| Words { title: names.get(title), rows: words.iter().map(row).collect() })
                .collect(),
        }
    }
}

/// The title of an action in the curve editor.
pub(super) fn action_name(action: &FxAction) -> String {
    action.name.clone().unwrap_or_else(|| action.type_id.to_string())
}
