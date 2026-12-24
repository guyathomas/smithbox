//! A template filled with a range or a list, one copy for each value (`Framework/EmevdTemplateFill.cs`).

use sb_scripts::emevd::Event;
use sb_scripts::tae::ParamValue;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::build::{build, make_event};
use crate::emevd_core::{BlockKind, ClipLine, EmevdTemplate, Layouts, Script, TemplateField};

/// So that a typo doesn't insert a million lines.
pub(super) const MAX_COPIES: usize = 500;
const MAX_LINES: usize = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "EmevdFillMode")]
pub enum FillMode {
    /// The same in every copy.
    Value,
    /// `from`, `from` and `step`, … up to `to`.
    Range,
    /// The numbers in `list`, between commas, semicolons or blanks.
    List,
    /// `from`, `from` and `step`, … for as many copies as the others make.
    Counter,
}

/// What a field is filled with, as it was typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "EmevdFill")]
pub struct Fill {
    pub mode: FillMode,
    pub value: String,
    pub from: String,
    pub to: String,
    pub step: String,
    pub list: String,
}

impl Fill {
    /// The field's default.
    pub fn of(field: &TemplateField) -> Self {
        let text = format(field, field.default);
        Self {
            mode: FillMode::Value,
            value: text.clone(),
            from: text.clone(),
            to: text.clone(),
            step: "1".to_owned(),
            list: text,
        }
    }

    pub fn is_sequence(&self) -> bool {
        matches!(self.mode, FillMode::Range | FillMode::List)
    }
}

/// Why copies don't work one after the other in one event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[ts(rename = "EmevdRepeatHazard")]
pub enum RepeatHazard {
    /// A goto can land on the label of another copy.
    Labels,
    /// The event ends before the later ones.
    Ends,
    /// Each one waits for those before it.
    Waits,
}

fn name(field: &TemplateField) -> &str {
    field.name.as_deref().unwrap_or_default()
}

/// The value of each field in each copy, or what is wrong. `fills` has one for each field.
pub fn expand(template: &EmevdTemplate, fills: &[Fill]) -> Result<Vec<Vec<f64>>, String> {
    enum Column {
        One(f64),
        Each(Vec<f64>),
        Counter(f64, f64),
    }
    let mut columns = Vec::new();
    let mut count: Option<(usize, &str)> = None;
    for (at, field) in template.fields.iter().enumerate() {
        let Some(fill) = fills.get(at) else {
            columns.push(Column::One(field.default));
            continue;
        };
        let values = match fill.mode {
            FillMode::Value => {
                let value = parse(field, &fill.value);
                let value = value.ok_or_else(|| format!("{}: '{}' isn't a number", name(field), fill.value))?;
                columns.push(Column::One(value));
                continue;
            }
            FillMode::Counter => {
                let (start, step) = counter(field, fill)?;
                columns.push(Column::Counter(start, step));
                continue;
            }
            FillMode::Range => range(field, fill)?,
            FillMode::List => list(field, fill)?,
        };
        match count {
            Some((count, first)) if count != values.len() => {
                return Err(format!(
                    "{first}: {count} values, {}: {} values (ranges and lists must give the same count)",
                    name(field),
                    values.len()
                ));
            }
            _ => count = count.or(Some((values.len(), name(field)))),
        }
        columns.push(Column::Each(values));
    }
    let copies = count.map_or(1, |(count, _)| count);
    if copies > MAX_COPIES {
        return Err(format!("{copies} copies: at most {MAX_COPIES}"));
    }
    if copies * template.lines.len() > MAX_LINES {
        return Err(format!("{copies} copies of {} lines: at most {MAX_LINES} lines", template.lines.len()));
    }
    let value = |column: &Column, copy: usize| match column {
        Column::One(value) => *value,
        Column::Each(values) => values[copy],
        Column::Counter(start, step) => start + copy as f64 * step,
    };
    Ok((0..copies).map(|copy| columns.iter().map(|column| value(column, copy)).collect()).collect())
}

/// Leaves out the copies whose value of a field isn't wanted. Counters count those that stay, without gaps.
pub fn keep(
    template: &EmevdTemplate,
    fills: &[Fill],
    copies: Vec<Vec<f64>>,
    field: usize,
    is_wanted: impl Fn(f64) -> bool,
) -> Vec<Vec<f64>> {
    let mut kept: Vec<_> = copies.into_iter().filter(|copy| is_wanted(copy[field])).collect();
    for (at, (field, fill)) in template.fields.iter().zip(fills).enumerate() {
        if fill.mode != FillMode::Counter {
            continue;
        }
        let Ok((start, step)) = counter(field, fill) else { continue };
        for (copy, values) in kept.iter_mut().enumerate() {
            values[at] = start + copy as f64 * step;
        }
    }
    kept
}

/// The lines of all copies.
pub fn build_all(template: &EmevdTemplate, copies: &[Vec<f64>]) -> Result<Vec<ClipLine>, String> {
    let mut lines = Vec::new();
    for (at, values) in copies.iter().enumerate() {
        let built = build(template, values);
        lines.extend(built.map_err(|problem| match copies.len() {
            0 | 1 => problem,
            _ => format!("{problem} (copy {})", at + 1),
        })?);
    }
    Ok(lines)
}

/// What the lines of a template do that several copies can't.
pub fn repeat_hazards(layouts: Layouts, template: &EmevdTemplate) -> Vec<RepeatHazard> {
    let Ok(lines) = build(template, &[]) else { return Vec::new() };
    let event: Event = make_event(template, 0, &lines);
    let hazard = |kind| match kind {
        BlockKind::Label | BlockKind::Goto => Some(RepeatHazard::Labels),
        BlockKind::End => Some(RepeatHazard::Ends),
        BlockKind::Condition | BlockKind::Wait => Some(RepeatHazard::Waits),
        _ => None,
    };
    let script = Script::new(layouts, &event);
    let mut hazards: Vec<_> = script.lines.iter().filter_map(|line| hazard(line.kind)).collect();
    hazards.sort_unstable();
    hazards.dedup();
    hazards
}

/// A number for a field: with a point only for a float, and for others also `0x1F`.
fn parse(field: &TemplateField, text: &str) -> Option<f64> {
    let text = text.trim();
    if field.is_float() {
        // "inf" and "nan" are numbers in Rust
        let is_number = text.bytes().all(|byte| byte.is_ascii_digit() || b"+-.eE".contains(&byte));
        return text.parse::<f64>().ok().filter(|value| is_number && value.is_finite());
    }
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
    let value = match hex {
        Some(hex) if hex.bytes().all(|digit| digit.is_ascii_hexdigit()) => {
            u64::from_str_radix(hex, 16).ok().map(|value| value as i64)
        }
        Some(_) => None,
        None => text.parse::<i64>().ok(),
    };
    value.map(|value| value as f64)
}

pub fn format(field: &TemplateField, value: f64) -> String {
    if field.is_float() {
        ParamValue::F32(value as f32).to_string()
    } else {
        (value as i64).to_string()
    }
}

fn counter(field: &TemplateField, fill: &Fill) -> Result<(f64, f64), String> {
    let number = |what: &str, text: &str| {
        parse(field, text).ok_or_else(|| format!("{}: {what} '{text}' isn't a number", name(field)))
    };
    Ok((number("start", &fill.from)?, number("step", &fill.step)?))
}

fn range(field: &TemplateField, fill: &Fill) -> Result<Vec<f64>, String> {
    let name = name(field);
    let number =
        |what: &str, text: &str| parse(field, text).ok_or_else(|| format!("{name}: {what} '{text}' isn't a number"));
    let (from, to) = (number("from", &fill.from)?, number("to", &fill.to)?);
    let step = parse(field, &fill.step).filter(|step| *step != 0.0);
    let step = step.ok_or_else(|| format!("{name}: step '{}' must be a number other than 0", fill.step))?;
    if from != to && (to - from > 0.0) != (step > 0.0) {
        let [step, to, from] = [step, to, from].map(|value| format(field, value));
        return Err(format!("{name}: a step of {step} never reaches {to} from {from}"));
    }
    if !field.is_float() {
        let [from, to, step] = [from, to, step].map(|value| i128::from(value as i64));
        let count = (to - from) / step + 1;
        if count > MAX_COPIES as i128 {
            return Err(format!("{name}: {count} values, at most {MAX_COPIES}"));
        }
        return Ok((0..count).map(|at| (from + at * step) as f64).collect());
    }
    // From 0 to 1 by 0.1 ends with 1 and not with 0.9
    let count = ((to - from) / step + 1e-6).floor() + 1.0;
    if count > MAX_COPIES as f64 {
        return Err(format!("{name}: {} values, at most {MAX_COPIES}", ParamValue::F64(count)));
    }
    Ok((0..count as usize).map(|at| from + at as f64 * step).collect())
}

fn list(field: &TemplateField, fill: &Fill) -> Result<Vec<f64>, String> {
    let name = name(field);
    let parts = fill.list.split([',', ';', ' ', '\t', '\r', '\n']).filter(|part| !part.is_empty());
    let number = |part| parse(field, part).ok_or_else(|| format!("{name}: '{part}' isn't a number"));
    let values = parts.map(number).collect::<Result<Vec<_>, _>>()?;
    if values.is_empty() {
        Err(format!("{name}: the list is empty"))
    } else {
        Ok(values)
    }
}
