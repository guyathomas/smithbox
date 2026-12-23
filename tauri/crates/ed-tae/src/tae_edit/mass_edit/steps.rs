//! What a step makes of a value. The steps of an edit go one after another, each with what the one before it left. An error
//! is the reason that the user sees.

use sb_project::vfs::Text;
use sb_scripts::tae::{ParamValue, ParameterTemplate};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::fields::{animation_kind, type_name, FieldKind, Operator, TIMES};
use crate::tae_edit::actions::{parse_bool, AnimationField, AnimationValue};
use crate::tae_edit::numbers::{from_number, number_text, parse_number, to_number, FRAME_DURATION};
use crate::tae_edit::query::{END_TIME, START_TIME};
use crate::tae_edit::value_text;

/// One step of an edit. Without a field it does nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct Step {
    /// The internal name, or `Times` for the start and end together.
    pub field: String,
    pub operator: Operator,
    pub value: String,
    /// A time is in frames rather than seconds.
    pub in_frames: bool,
}

impl Step {
    pub(super) fn is_time(&self) -> bool {
        [START_TIME, END_TIME, TIMES].contains(&self.field.as_str())
    }

    fn number(&self, text: &Text) -> Result<f64, String> {
        parse_number(&self.value).ok_or_else(|| text("TAE_MassEditTool_Skip_Invalid_Number", &[self.value.trim()]))
    }

    fn arithmetic(&self, text: &Text, current: f64) -> Result<f64, String> {
        let operand = self.number(text)?;
        apply(text, self.operator, current, operand)
    }

    /// The new start and end.
    pub(super) fn times(&self, text: &Text, (start, end): (f32, f32)) -> Result<(f32, f32), String> {
        let mut value = self.number(text)?;
        if self.in_frames && self.operator.takes_time() {
            value *= f64::from(FRAME_DURATION);
        }
        let as_time = |old: f32, number: f64| {
            let time = number as f32;
            match time.is_finite() || !old.is_finite() && !time.is_nan() {
                true => Ok(time),
                false => Err(out_of_range(text, number, "f32")),
            }
        };
        let change = |time: f32| apply(text, self.operator, f64::from(time), value).and_then(|new| as_time(time, new));
        let (wide_start, wide_end) = (f64::from(start), f64::from(end));
        Ok(match (self.field.as_str(), self.operator) {
            (START_TIME, _) => (change(start)?, end),
            (END_TIME, _) => (start, change(end)?),
            (_, Operator::Shift) => (as_time(start, wide_start + value)?, as_time(end, wide_end + value)?),
            (_, Operator::Scale) => (as_time(start, wide_start * value)?, as_time(end, wide_end * value)?),
            (_, Operator::SetLength) => (start, as_time(start, wide_start + value)?),
            _ => return Err(text("TAE_MassEditTool_Skip_Invalid_Operator", &[])),
        })
    }

    /// `default` is only asked for a reset.
    pub(super) fn parameter(
        &self,
        text: &Text,
        parameter: &ParameterTemplate,
        current: &ParamValue,
        default: impl FnOnce() -> Option<ParamValue>,
    ) -> Result<ParamValue, String> {
        let type_name = type_name(parameter.param_type);
        let not_number = || text("TAE_MassEditTool_Skip_Not_Number", &[]);
        match self.operator {
            Operator::Set => parse_value(parameter, &self.value)
                .ok_or_else(|| text("TAE_MassEditTool_Skip_Invalid_Value", &[self.value.trim(), &type_name])),
            Operator::ResetToDefault => default().ok_or_else(|| text("TAE_MassEditTool_Skip_No_Default", &[])),
            Operator::Toggle => match current {
                ParamValue::B(value) => Ok(ParamValue::B(!value)),
                _ => {
                    let toggled = if to_number(current).ok_or_else(not_number)? == 0.0 { 1.0 } else { 0.0 };
                    from_number(toggled, current).ok_or_else(not_number)
                }
            },
            _ => {
                let number = self.arithmetic(text, to_number(current).ok_or_else(not_number)?)?;
                from_number(number, current).ok_or_else(|| out_of_range(text, number, &type_name))
            }
        }
    }

    pub(super) fn animation(
        &self,
        text: &Text,
        field: AnimationField,
        current: &AnimationValue,
    ) -> Result<AnimationValue, String> {
        match (self.operator, animation_kind(field), current) {
            (Operator::Set, FieldKind::Text, _) => Ok(AnimationValue::Text(self.value.trim().to_owned())),
            (Operator::Set, FieldKind::Bool, _) => match parse_bool(&self.value) {
                Some(value) => Ok(AnimationValue::Bool(value)),
                None => Err(text("TAE_MassEditTool_Skip_Invalid_Value", &[self.value.trim(), "bool"])),
            },
            (Operator::Toggle, _, AnimationValue::Bool(value)) => Ok(AnimationValue::Bool(!value)),
            (Operator::Toggle, ..) => Err(text("TAE_MassEditTool_Skip_Invalid_Operator", &[])),
            (_, _, AnimationValue::Int(current)) => {
                let current = ParamValue::S32(*current);
                let number = self.arithmetic(text, to_number(&current).unwrap_or_default())?;
                match from_number(number, &current) {
                    Some(ParamValue::S32(value)) => Ok(AnimationValue::Int(value)),
                    _ => Err(out_of_range(text, number, "s32")),
                }
            }
            _ => Err(text("TAE_MassEditTool_Skip_Not_Number", &[])),
        }
    }
}

fn out_of_range(text: &Text, number: f64, type_name: &str) -> String {
    text("TAE_MassEditTool_Skip_Out_Of_Range", &[&number_text(number), type_name])
}

fn apply(text: &Text, operator: Operator, current: f64, operand: f64) -> Result<f64, String> {
    let is_nan = current.is_nan() || operand.is_nan();
    let result = match operator {
        Operator::Set => operand,
        Operator::Add => current + operand,
        Operator::Subtract => current - operand,
        Operator::MultiplyBy => current * operand,
        Operator::DivideBy if operand == 0.0 => return Err(text("TAE_MassEditTool_Skip_Divide_By_Zero", &[])),
        Operator::DivideBy => current / operand,
        // Rust's take the other one
        Operator::AtLeast | Operator::AtMost if is_nan => f64::NAN,
        Operator::AtLeast => current.max(operand),
        Operator::AtMost => current.min(operand),
        _ => return Err(text("TAE_MassEditTool_Skip_Invalid_Operator", &[])),
    };
    match result.is_finite() {
        true => Ok(result),
        false => Err(out_of_range(text, result, "number")),
    }
}

/// The value for a text: an entry of its enum by name or by value, or as the type is typed. An entry's value would be read
/// as hex for the hex types otherwise.
pub(super) fn parse_value(parameter: &ParameterTemplate, text: &str) -> Option<ParamValue> {
    let text = text.trim();
    let entries = parameter.enum_entries.as_ref();
    let named = entries.and_then(|entries| entries.get(text));
    let known = named.or_else(|| entries?.values().find(|value| value_text(value) == text)).cloned();
    let value = known.or_else(|| parameter.parse_value(text).ok())?;
    // Another number of bytes couldn't be written
    (!matches!(&value, ParamValue::Aob(bytes) if bytes.len() != parameter.aob_length)).then_some(value)
}

/// An enum entry is shown with the value it stands for.
pub(super) fn shown_value(parameter: &ParameterTemplate, value: &ParamValue) -> String {
    let text = parameter.format_value(value);
    match parameter.enum_entries.as_ref().is_some_and(|entries| entries.contains_key(&text)) {
        true => format!("{text} ({})", value_text(value)),
        false => text,
    }
}
