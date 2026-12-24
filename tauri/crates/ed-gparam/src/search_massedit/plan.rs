//! What a mass edit will do to each match (`GparamMassEditPlanner.cs`).
//!
//! A row is changed by every step or by none.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use sb_core::matching::{eq_ignore_case, max, min, parse_bool, parse_number, parse_numbers};
use sb_core::props;
use sb_fields::Value as FieldValue;
use sb_io::{Color, Vector2, Vector3, Vector4};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::found::{part_text, value_shown, Found, Match, Options, Values};
use super::query::RowPart;
use crate::gparam_core::{float_key, Slots, Value, ValueRow, ValueType};

/// The part of a row that a step changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "GparamStepField")]
pub enum StepField {
    Value,
    /// X or R of a vector or colour.
    Component1,
    Component2,
    Component3,
    Component4,
    #[serde(rename = "ID")]
    Id,
    TimeOfDay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "GparamStepOperator")]
pub enum Operator {
    Set,
    Add,
    Subtract,
    MultiplyBy,
    DivideBy,
    AtLeast,
    AtMost,
    /// Takes no value. Only for the value.
    Toggle,
}

/// Each step goes on with what the one before it left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "GparamMassEditStep")]
pub struct Step {
    pub field: StepField,
    pub operator: Operator,
    pub value: String,
}

#[derive(Debug, Default)]
pub(super) struct EditPlan {
    /// The rows that change, as they will be.
    pub rows: Vec<(Match, ValueRow)>,
    pub changes: Vec<Change>,
    /// Those that stay as they are, by the reason.
    pub skips: IndexMap<String, Vec<Match>>,
    /// Those that the steps make no difference to.
    pub unchanged: usize,
    /// How many fields the changed rows are in.
    pub fields: usize,
}

#[derive(Debug)]
pub(super) struct Change {
    pub found: Match,
    pub part: RowPart,
    pub old: String,
    pub new: String,
}

pub(super) fn edit(found: &Found, steps: &[Step], words: &Localization) -> EditPlan {
    let mut plan = EditPlan::default();
    let mut taken = Vec::new();
    for matches in found.matches.chunk_by(|a, b| a.place == b.place) {
        let values = &found.place(matches[0]).values;
        let planner = Planner { words, values };
        let mut planned = Vec::new();
        for found_at in matches {
            let Some((index, old)) = found_at.row.zip(found.row(*found_at)) else { continue };
            let mut new = old.clone();
            match steps.iter().try_for_each(|step| planner.apply(step, &mut new)) {
                Err(reason) => plan.skips.entry(reason).or_default().push(*found_at),
                Ok(()) if is_changed(old, &new) => planned.push((index as usize, *found_at, new)),
                Ok(()) => plan.unchanged += 1,
            }
        }
        let skipped = without_slot(&values.rows, &planned);
        plan.fields += usize::from(skipped.len() < planned.len());
        for (at, (index, found_at, new)) in planned.into_iter().enumerate() {
            if skipped.contains(&at) {
                let time = part_text(&new, RowPart::TimeOfDay);
                taken.push((words.format("GPARAM_MassEditTool_Skip_ID_Taken", &[&new.id, &time]), found_at));
                continue;
            }
            planner.add_changes(&mut plan.changes, found_at, &values.rows[index], &new);
            plan.rows.push((found_at, new));
        }
    }
    for (reason, found_at) in taken {
        plan.skips.entry(reason).or_default().push(found_at);
    }
    plan
}

fn is_changed(old: &ValueRow, new: &ValueRow) -> bool {
    !old.value.is_same(&new.value) || is_moved(old, new)
}

fn is_moved(old: &ValueRow, new: &ValueRow) -> bool {
    old.id != new.id || old.time_of_day != new.time_of_day
}

/// Two values of a field can't have the same ID and time. Of the planned rows, given with their indices in the field, those
/// that would get what another one has (`SkipTakenIDs`).
///
/// A row that is skipped keeps its old ID and time, which can take them from the next one. So it goes on until none is left.
fn without_slot(rows: &[ValueRow], planned: &[(usize, Match, ValueRow)]) -> HashSet<usize> {
    let slot = |row: &ValueRow| (row.id, float_key(row.time_of_day));
    let moved: Vec<_> = (0..planned.len()).filter(|at| is_moved(&rows[planned[*at].0], &planned[*at].2)).collect();
    let mut skipped = HashSet::new();
    if moved.is_empty() {
        return skipped;
    }
    let mut slots: Vec<_> = rows.iter().map(slot).collect();
    for (index, _, new) in planned {
        slots[*index] = slot(new);
    }
    loop {
        let mut counts: HashMap<_, usize> = HashMap::new();
        for slot in &slots {
            *counts.entry(*slot).or_default() += 1;
        }
        let taken = |at: &usize| !skipped.contains(at) && counts[&slot(&planned[*at].2)] > 1;
        let taken: Vec<_> = moved.iter().copied().filter(taken).collect();
        if taken.is_empty() {
            return skipped;
        }
        for at in taken {
            let index = planned[at].0;
            slots[index] = slot(&rows[index]);
            skipped.insert(at);
        }
    }
}

/// Why a step can't be applied to a row.
type Reason = String;

struct Planner<'a> {
    words: &'a Localization,
    /// Of the field that the row is in.
    values: &'a Values,
}

impl Planner<'_> {
    fn reason(&self, key: &str) -> Reason {
        self.words.get(key).to_owned()
    }

    fn not_a_number(&self, step: &Step) -> Reason {
        self.words.format("GPARAM_MassEditTool_Skip_Invalid_Number", &[&step.value.trim()])
    }

    fn out_of_range(&self, numbers: &[f64], of: &str) -> Reason {
        let numbers: Vec<_> = numbers.iter().map(|number| props::format(&FieldValue::F64(*number))).collect();
        self.words.format("GPARAM_MassEditTool_Skip_Out_Of_Range", &[&numbers.join(", "), &of])
    }

    fn apply(&self, step: &Step, row: &mut ValueRow) -> Result<(), Reason> {
        match step.field {
            StepField::Id => {
                let new = self.scalar(step, row.id.into())?;
                let is_in = (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&new.round());
                row.id = is_in.then_some(new.round() as i32).ok_or_else(|| self.out_of_range(&[new], "int"))?;
            }
            StepField::TimeOfDay => {
                if !self.values.is_timed {
                    return Err(self.reason("GPARAM_MassEditTool_Skip_No_Time"));
                }
                let new = self.scalar(step, row.time_of_day.into())?;
                row.time_of_day = to_f32(new).ok_or_else(|| self.out_of_range(&[new], "float"))?;
            }
            StepField::Value => row.value = self.value(step, &row.value)?,
            StepField::Component1 => row.value = self.component(step, &row.value, 0)?,
            StepField::Component2 => row.value = self.component(step, &row.value, 1)?,
            StepField::Component3 => row.value = self.component(step, &row.value, 2)?,
            StepField::Component4 => row.value = self.component(step, &row.value, 3)?,
        }
        Ok(())
    }

    fn scalar(&self, step: &Step, current: f64) -> Result<f64, Reason> {
        let operand = parse_number(&step.value).ok_or_else(|| self.not_a_number(step))?;
        self.calculate(step.operator, current, operand)
    }

    fn calculate(&self, operator: Operator, current: f64, operand: f64) -> Result<f64, Reason> {
        let result = match operator {
            Operator::Set => operand,
            Operator::Add => current + operand,
            Operator::Subtract => current - operand,
            Operator::MultiplyBy => current * operand,
            Operator::DivideBy if operand == 0.0 => {
                return Err(self.reason("GPARAM_MassEditTool_Skip_Divide_By_Zero"));
            }
            Operator::DivideBy => current / operand,
            Operator::AtLeast => max(current, operand),
            Operator::AtMost => min(current, operand),
            Operator::Toggle => return Err(self.reason("GPARAM_MassEditTool_Skip_Not_Toggle")),
        };
        if result.is_finite() {
            Ok(result)
        } else {
            Err(self.out_of_range(&[result], "number"))
        }
    }

    fn value(&self, step: &Step, current: &Value) -> Result<Value, Reason> {
        let type_name = current.value_type().label();
        match step.operator {
            Operator::Set => {
                return self.parsed(&step.value, current).ok_or_else(|| {
                    self.words.format("GPARAM_MassEditTool_Skip_Invalid_Value", &[&step.value.trim(), &type_name])
                });
            }
            Operator::Toggle => {
                let toggled = match current {
                    Value::Bool(value) => Some(Value::Bool(!value)),
                    _ => number(current).and_then(|number| from_number(if number == 0.0 { 1.0 } else { 0.0 }, current)),
                };
                return toggled.ok_or_else(|| self.reason("GPARAM_MassEditTool_Skip_Not_Toggle"));
            }
            _ => {}
        }
        let components = components(current).ok_or_else(|| self.reason("GPARAM_MassEditTool_Skip_Not_Number"))?;
        let operands = parse_numbers(&step.value).ok_or_else(|| self.not_a_number(step))?;
        // One for all components, or one for each
        if operands.len() != 1 && operands.len() != components.len() {
            let counts = (operands.len(), components.len());
            return Err(self.words.format("GPARAM_MassEditTool_Skip_Component_Count", &[&counts.0, &counts.1]));
        }
        let operands = operands.iter().cycle();
        let new = components.iter().zip(operands).map(|(old, by)| self.calculate(step.operator, *old, *by));
        let new = new.collect::<Result<Vec<_>, _>>()?;
        with_components(current, &new).ok_or_else(|| self.out_of_range(&new, type_name))
    }

    fn component(&self, step: &Step, current: &Value, index: usize) -> Result<Value, Reason> {
        let components = components(current).filter(|_| number(current).is_none());
        let mut components = components.ok_or_else(|| self.reason("GPARAM_MassEditTool_Skip_Not_Vector"))?;
        let Some(old) = components.get(index).copied() else {
            let counts = (index + 1, components.len());
            return Err(self.words.format("GPARAM_MassEditTool_Skip_No_Component", &[&counts.0, &counts.1]));
        };
        if step.operator == Operator::Toggle {
            return Err(self.reason("GPARAM_MassEditTool_Skip_Not_Toggle"));
        }
        components[index] = self.scalar(step, old)?;
        with_components(current, &components).ok_or_else(|| self.out_of_range(&[components[index]], "component"))
    }

    /// A text as a value of the type of another. In a field with an enum it can be the name of an option.
    fn parsed(&self, text: &str, like: &Value) -> Option<Value> {
        let text = option_value(self.values.options.as_deref(), text.trim());
        match like {
            Value::String(_) => Some(Value::String(text.to_owned())),
            Value::Bool(_) => {
                let number = || parse_number(text).filter(|number| [0.0, 1.0].contains(number));
                Some(Value::Bool(parse_bool(text).or_else(|| number().map(|number| number == 1.0))?))
            }
            like if number(like).is_some() => from_number(parse_number(text)?, like),
            like => {
                let numbers = parse_numbers(text)?;
                with_components(like, &numbers)
                    .filter(|_| components(like).is_some_and(|old| old.len() == numbers.len()))
            }
        }
    }

    fn add_changes(&self, changes: &mut Vec<Change>, found: Match, old: &ValueRow, new: &ValueRow) {
        if !old.value.is_same(&new.value) {
            let text = |value: &Value| value_shown(self.values.options.as_deref(), value);
            changes.push(Change { found, part: RowPart::Value, old: text(&old.value), new: text(&new.value) });
        }
        let mut add = |part: RowPart| {
            changes.push(Change { found, part, old: part_text(old, part), new: part_text(new, part) });
        };
        if old.id != new.id {
            add(RowPart::Id);
        }
        if old.time_of_day != new.time_of_day {
            add(RowPart::TimeOfDay);
        }
    }
}

/// The value of an option by its name, or else the text itself.
fn option_value<'a>(options: Option<&'a Options>, text: &'a str) -> &'a str {
    let options = options.into_iter().flatten();
    let mut named = options.filter(|(_, name)| eq_ignore_case(name, text));
    named.next().map_or(text, |(value, _)| value)
}

/// Of a value that is one number.
fn number(value: &Value) -> Option<f64> {
    Some(match value {
        Value::Sbyte(value) => f64::from(*value),
        Value::Short(value) => f64::from(*value),
        Value::Int(value) => f64::from(*value),
        Value::Long(value) => *value as f64,
        Value::Byte(value) => f64::from(*value),
        Value::Ushort(value) => f64::from(*value),
        Value::Uint(value) => f64::from(*value),
        Value::Ulong(value) => *value as f64,
        Value::Float(value) => f64::from(*value),
        Value::Double(value) => *value,
        _ => return None,
    })
}

/// The numbers of a value: itself, or the parts of a vector or colour.
fn components(value: &Value) -> Option<Vec<f64>> {
    let numbers = |parts: &[f32]| Some(parts.iter().map(|part| f64::from(*part)).collect());
    match value {
        Value::Vec2(value) => numbers(&[value.x, value.y]),
        Value::Vec3(value) => numbers(&[value.x, value.y, value.z]),
        Value::Vec4(value) => numbers(&[value.x, value.y, value.z, value.w]),
        Value::Color(value) => Some([value.r, value.g, value.b, value.a].map(f64::from).to_vec()),
        value => Some(vec![number(value)?]),
    }
}

/// `None` when a number is out of the range of the type.
fn with_components(like: &Value, numbers: &[f64]) -> Option<Value> {
    let floats =
        || numbers.iter().map(|number| to_f32(*number).filter(|part| !part.is_nan())).collect::<Option<Vec<_>>>();
    Some(match (like, numbers.len()) {
        (Value::Vec2(_), 2) => {
            let parts = floats()?;
            Value::Vec2(Vector2 { x: parts[0], y: parts[1] })
        }
        (Value::Vec3(_), 3) => {
            let parts = floats()?;
            Value::Vec3(Vector3 { x: parts[0], y: parts[1], z: parts[2] })
        }
        (Value::Vec4(_), 4) => {
            let parts = floats()?;
            Value::Vec4(Vector4 { x: parts[0], y: parts[1], z: parts[2], w: parts[3] })
        }
        (Value::Color(_), 4) => {
            let parts = numbers.iter().map(|number| to_whole(*number, 0.0, 255.0).map(|part| part as u8));
            let parts = parts.collect::<Option<Vec<_>>>()?;
            Value::Color(Color { r: parts[0], g: parts[1], b: parts[2], a: parts[3] })
        }
        (like, 1) => from_number(numbers[0], like)?,
        _ => return None,
    })
}

/// Rounds for whole numbers, away from zero.
fn from_number(number: f64, like: &Value) -> Option<Value> {
    macro_rules! whole {
        ($name:ident, $type:ty) => {
            Value::$name(to_whole(number, <$type>::MIN as f64, <$type>::MAX as f64)? as $type)
        };
    }
    Some(match like.value_type() {
        ValueType::Sbyte => whole!(Sbyte, i8),
        ValueType::Short => whole!(Short, i16),
        ValueType::Int => whole!(Int, i32),
        ValueType::Byte => whole!(Byte, u8),
        ValueType::Ushort => whole!(Ushort, u16),
        ValueType::Uint => whole!(Uint, u32),
        // The ends of these ranges can't be told from the numbers next to them in floating point
        ValueType::Long => Value::Long(to_whole(number, -9.2e18, 9.2e18)? as i64),
        ValueType::Ulong => Value::Ulong(to_whole(number, 0.0, 1.8e19)? as u64),
        ValueType::Float => Value::Float(to_f32(number)?),
        ValueType::Double => Value::Double(number),
        _ => return None,
    })
}

fn to_whole(number: f64, least: f64, most: f64) -> Option<f64> {
    Some(number.round()).filter(|number| (least..=most).contains(number))
}

fn to_f32(number: f64) -> Option<f32> {
    let is_out = number < f64::from(f32::MIN) || number > f64::from(f32::MAX);
    (!is_out).then_some(number as f32)
}

#[derive(Debug)]
pub(super) struct DuplicatePlan {
    pub offset: i32,
    /// The values to copy, with the IDs that the copies get.
    pub copies: Vec<(Match, i32)>,
    /// How many get another ID than the one asked for, because that is taken.
    pub moved: usize,
}

/// A copy of each value at the same time, with the offset added to its ID, or the next one that is free (`PlanDuplicates`).
/// `None` when the offset isn't a whole number.
pub(super) fn duplicates(found: &Found, offset: &str) -> Option<DuplicatePlan> {
    let mut plan = DuplicatePlan { offset: offset.trim().parse().ok()?, copies: Vec::new(), moved: 0 };
    for matches in found.matches.chunk_by(|a, b| a.place == b.place) {
        let mut slots = Slots::from_iter(&found.place(matches[0]).values.rows);
        for found_at in matches {
            let Some(row) = found.row(*found_at) else { continue };
            let wanted = row.id.wrapping_add(plan.offset);
            let id = slots.next_free(wanted, row.time_of_day);
            slots.insert(id, row.time_of_day);
            plan.moved += usize::from(id != wanted);
            plan.copies.push((*found_at, id));
        }
    }
    Some(plan)
}
