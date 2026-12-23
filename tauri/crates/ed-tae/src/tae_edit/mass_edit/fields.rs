use sb_project::vfs::Text;
use sb_scripts::tae::{EventTemplate, ParamType, ParamValue, ParameterTemplate};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::tae_data::TimeActDef;
use crate::tae_edit::actions::AnimationField;
use crate::tae_edit::query::{Reader, END_TIME, START_TIME};
use crate::tae_edit::value_text;

/// The start and end together, which can be moved and scaled as one.
pub(super) const TIMES: &str = "Times";

/// What a step does to its field.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Operator {
    #[default]
    Set,
    Add,
    Subtract,
    MultiplyBy,
    DivideBy,
    AtLeast,
    AtMost,
    ResetToDefault,
    Toggle,
    /// These are for both times at once.
    Shift,
    Scale,
    SetLength,
}

impl Operator {
    pub fn takes_value(self) -> bool {
        !matches!(self, Self::ResetToDefault | Self::Toggle)
    }

    /// Whether the value is a time, which can be given in frames. Others take a factor.
    pub fn takes_time(self) -> bool {
        self.takes_value() && !matches!(self, Self::MultiplyBy | Self::DivideBy | Self::Scale)
    }
}

/// What a field holds, which decides what can be done with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum FieldKind {
    /// The start or the end.
    Time,
    Times,
    Number,
    /// A number that is 0 or 1.
    NumberBool,
    Bool,
    Enum,
    /// It isn't one number: bytes or a gradient.
    Other,
    Text,
    /// In a condition, where every comparison can be made.
    Any,
}

impl FieldKind {
    fn of(parameter: &ParameterTemplate, is_bool: bool) -> Self {
        match parameter.param_type {
            _ if parameter.enum_entries.is_some() => Self::Enum,
            ParamType::B => Self::Bool,
            ParamType::Aob | ParamType::F32Grad => Self::Other,
            _ if is_bool => Self::NumberBool,
            _ => Self::Number,
        }
    }

    /// What an edit can do with it, the usual first.
    fn operators(self) -> &'static [Operator] {
        use Operator::*;
        match self {
            Self::Time => &[Set, Add, Subtract, MultiplyBy, DivideBy, AtLeast, AtMost],
            Self::Times => &[Shift, Scale, SetLength],
            Self::Number => &[Set, Add, Subtract, MultiplyBy, DivideBy, AtLeast, AtMost, ResetToDefault],
            Self::NumberBool | Self::Bool => &[Set, Toggle, ResetToDefault],
            Self::Enum | Self::Other | Self::Text => &[Set, ResetToDefault],
            Self::Any => &[],
        }
    }
}

/// A value to choose from a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FieldChoice {
    pub label: String,
    /// What to give for it.
    pub value: String,
}

/// A field to choose in the form of a mass edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FormField {
    /// The internal name, which steps and conditions give.
    pub name: String,
    pub label: String,
    pub kind: FieldKind,
    /// The type of a parameter, such as `s32`.
    pub value_type: Option<String>,
    /// How many of the matches have it.
    pub count: usize,
    /// What a step can do with it. Empty for a condition.
    pub operators: Vec<Operator>,
    /// The values it can be set to or compared with, when they aren't typed.
    pub choices: Vec<FieldChoice>,
}

impl FormField {
    pub(super) fn plain(name: &str, label: String, kind: FieldKind) -> Self {
        let operators = kind.operators().to_vec();
        Self { name: name.to_owned(), label, kind, value_type: None, count: 0, operators, choices: Vec::new() }
    }

    pub(super) fn times(text: &Text, kind: FieldKind) -> [Self; 2] {
        [
            Self::plain(START_TIME, text("TAE_PropertiesWindow_Start_Time", &[]), kind),
            Self::plain(END_TIME, text("TAE_PropertiesWindow_End_Time", &[]), kind),
        ]
    }

    /// Those of an event type, without the ones that always have the same value.
    pub(super) fn parameters<'a>(
        reader: &'a Reader,
        def: &'a TimeActDef,
        layout: &'a EventTemplate,
        purpose: Purpose,
    ) -> impl Iterator<Item = Self> + 'a {
        let parameters = layout.parameters.values().filter(|parameter| parameter.value_to_assert.is_none());
        parameters.map(move |parameter| {
            let is_bool = def.field(layout.id, &parameter.name).is_some_and(|field| field.is_bool);
            let kind = FieldKind::of(parameter, is_bool);
            let label = reader.display_name(def, layout.id, &parameter.name).to_owned();
            let choices = choices(&reader.text, kind, parameter, purpose);
            let kind = match purpose {
                Purpose::Condition if choices.is_empty() => FieldKind::Any,
                _ => kind,
            };
            let value_type = Some(type_name(parameter.param_type));
            let field = Self { value_type, choices, ..Self::plain(&parameter.name, label, kind) };
            match purpose {
                Purpose::Step => field,
                Purpose::Condition => Self { operators: Vec::new(), ..field },
            }
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Purpose {
    Step,
    /// A value that is chosen is only ever the same or not.
    Condition,
}

/// `x32`, as the templates have it.
pub(super) fn type_name(param_type: ParamType) -> String {
    format!("{param_type:?}").to_lowercase()
}

fn choices(text: &Text, kind: FieldKind, parameter: &ParameterTemplate, purpose: Purpose) -> Vec<FieldChoice> {
    let two = |a: (&str, &str), b: (&str, &str)| {
        [a, b].map(|(key, value)| FieldChoice { label: text(key, &[]), value: value.to_owned() }).to_vec()
    };
    match kind {
        FieldKind::Enum => {
            let entries = parameter.enum_entries.iter().flatten();
            // An entry can be called by the number of another one. A step takes the name first, and a condition the value
            let choice = |(name, value): (&String, &ParamValue)| {
                let value = value_text(value);
                let label = format!("{name} ({value})");
                FieldChoice { label, value: if purpose == Purpose::Step { name.clone() } else { value } }
            };
            entries.map(choice).collect()
        }
        FieldKind::Bool => two(("TAE_MassEditTool_Value_True", "True"), ("TAE_MassEditTool_Value_False", "False")),
        FieldKind::NumberBool => two(("TAE_MassEditTool_Value_On", "1"), ("TAE_MassEditTool_Value_Off", "0")),
        _ => Vec::new(),
    }
}

/// The animation properties that steps can change. The ID isn't one: animations are kept in the order of their IDs, and
/// many new ones at once would get in each other's way.
pub(super) const ANIMATION_FIELDS: [AnimationField; 7] = [
    AnimationField::FileName,
    AnimationField::LoopByDefault,
    AnimationField::ImportsHkx,
    AnimationField::ImportHkxSource,
    AnimationField::AllowDelayLoad,
    AnimationField::ImportFrom,
    AnimationField::ImportUnknown,
];

pub(super) fn animation_kind(field: AnimationField) -> FieldKind {
    match field {
        AnimationField::LoopByDefault | AnimationField::ImportsHkx | AnimationField::AllowDelayLoad => FieldKind::Bool,
        AnimationField::FileName | AnimationField::MiniHeaderType => FieldKind::Text,
        _ => FieldKind::Number,
    }
}
