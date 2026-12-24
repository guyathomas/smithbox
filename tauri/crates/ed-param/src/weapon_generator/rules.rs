//! What an infusion makes of a row (`WeaponGeneratorCore.cs`, its rows and rules).

use std::collections::HashMap;

use sb_params::{format_f64, Column, Param, Value};
use sb_settings::Localization;

use super::store::{Infusion, Rule, RuleOp};

pub(super) const NAME: &str = "{name}";
pub(super) const INFUSION: &str = "{infusion}";

/// The upgrades of a weapon have the IDs up to this many behind it. Dark Souls has 15.
const UPGRADES: i32 = 99;

/// The index of the first row with each ID.
pub fn index_by_id(param: &Param) -> HashMap<i32, usize> {
    let mut by_id = HashMap::with_capacity(param.rows().len());
    for (index, row) in param.rows().iter().enumerate() {
        by_id.entry(row.id).or_insert(index);
    }
    by_id
}

/// A weapon and the upgrades it has, by ID.
pub fn source_rows(param: &Param, by_id: &HashMap<i32, usize>, base: usize, with_upgrades: bool) -> Vec<usize> {
    let id = param.rows()[base].id;
    let last = if with_upgrades { UPGRADES } else { 0 };
    let upgrades = (1..=last).filter_map(|level| by_id.get(&id.checked_add(level)?).copied());
    std::iter::once(base).chain(upgrades).collect()
}

/// A name by a template. A row without a name gives one without a name.
pub fn format_name(template: &str, source: &str, infusion: &str) -> String {
    match (source.is_empty(), template.is_empty()) {
        (true, _) => String::new(),
        (_, true) => source.to_owned(),
        _ => template.replace(INFUSION, infusion).replace(NAME, source),
    }
}

/// The names between `+`.
pub fn split_fields(fields: &str) -> impl Iterator<Item = &str> {
    fields.split('+').map(str::trim).filter(|field| !field.is_empty())
}

/// Why a rule changed nothing.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Reason {
    UnknownField,
    OnlySet,
    Unsupported,
    NotANumber,
    NoSources,
    UnknownSource(String),
    SourceNotANumber(String),
    OutOfRange,
}

impl Reason {
    pub fn text(&self, words: &Localization) -> String {
        let key = match self {
            Self::UnknownSource(field) => return words.format("PARAM_WeaponGenerator_Error_Unknown_Source", &[field]),
            Self::SourceNotANumber(field) => {
                return words.format("PARAM_WeaponGenerator_Error_Source_Not_A_Number", &[field])
            }
            Self::UnknownField => "PARAM_WeaponGenerator_Error_Unknown_Field",
            Self::OnlySet => "PARAM_WeaponGenerator_Error_Only_Set",
            Self::Unsupported => "PARAM_WeaponGenerator_Error_Unsupported",
            Self::NotANumber => "PARAM_WeaponGenerator_Error_Not_A_Number",
            Self::NoSources => "PARAM_WeaponGenerator_Error_No_Sources",
            Self::OutOfRange => "PARAM_WeaponGenerator_Error_Out_Of_Range",
        };
        words.get(key).to_owned()
    }
}

/// A rule of an infusion that changed nothing, and why.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Failure {
    pub field: String,
    pub reason: Reason,
}

/// Applies the rules that are on to `row`, a copy of `source`; both are the data of a row. Every rule reads the values of
/// `source`, so their order doesn't matter: fire damage from physical damage still sees that of the weapon after another rule
/// lowered it. Gives the rules that can't be applied, which leave the field as it is.
pub fn apply_rules(param: &Param, row: &mut [u8], source: &[u8], infusion: &Infusion) -> Vec<Failure> {
    let rules = infusion.rules.iter().filter(|rule| rule.enabled && !rule.field.trim().is_empty());
    let failure = |rule: &Rule, reason| Failure { field: rule.field.clone(), reason };
    rules.filter_map(|rule| apply(param, row, source, rule).err().map(|reason| failure(rule, reason))).collect()
}

/// `None` for text and bytes.
pub(super) fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Text(_) | Value::Bytes(_) => None,
        value => value.to_f64().ok(),
    }
}

fn find<'a>(param: &'a Param, field: &str) -> Option<&'a Column> {
    param.column(field.trim())
}

/// The value of its group, if it lists that of the row, or its own.
fn value_for<'a>(param: &Param, source: &[u8], rule: &'a Rule) -> &'a str {
    let key = || {
        let column = find(param, &rule.group_field).filter(|_| !rule.groups.is_empty())?;
        match column.read(source, param.big_endian).ok()? {
            Value::Text(text) => Some(text),
            value => number(&value).map(format_f64),
        }
    };
    let group = key().and_then(|key| rule.groups.iter().find(|group| group.key.trim() == key));
    group.map_or(&rule.value, |group| &group.value)
}

/// `double.TryParse` without the commas that `double.Parse` takes for thousands.
fn parse(text: &str) -> Option<f64> {
    let text = Some(text).filter(|text| !text.contains(','))?;
    Value::Text(text.to_owned()).to_f64().ok()
}

fn apply(param: &Param, row: &mut [u8], source: &[u8], rule: &Rule) -> Result<(), Reason> {
    let read = |column: &Column, data: &[u8]| column.read(data, param.big_endian).map_err(|_| Reason::Unsupported);
    let column = find(param, &rule.field).ok_or(Reason::UnknownField)?;
    let current = read(column, source)?;
    let value = value_for(param, source, rule);
    if let Value::Text(_) = current {
        if rule.op != RuleOp::Set {
            return Err(Reason::OnlySet);
        }
        let value = Value::Text(value.to_owned());
        return column.write(row, param.big_endian, &value).map_err(|_| Reason::Unsupported);
    }
    let base = number(&current).ok_or(Reason::Unsupported)?;
    let value = parse(value).ok_or(Reason::NotANumber)?;
    let result = match rule.op {
        // It refers to nothing, and one more would be some other row
        RuleOp::Add | RuleOp::Multiply if base == -1.0 => return Ok(()),
        RuleOp::Set => value,
        RuleOp::Add => base + value,
        RuleOp::Multiply => base * value,
        RuleOp::ScaleFrom => {
            let mut sum = None;
            for field in split_fields(&rule.sources) {
                let column = find(param, field).ok_or_else(|| Reason::UnknownSource(field.to_owned()))?;
                let value = number(&read(column, source)?);
                let value = value.ok_or_else(|| Reason::SourceNotANumber(field.to_owned()))?;
                *sum.get_or_insert(0.0) += value;
            }
            sum.ok_or(Reason::NoSources)? * value
        }
    };
    let is_whole = !matches!(current, Value::F32(_) | Value::F64(_));
    let result = if rule.round || is_whole { result.round() } else { result };
    let new = Value::F64(result).convert(column.display_type(), !column.is_byte_array());
    let new = new.map_err(|_| Reason::OutOfRange)?;
    let old = read(column, row)?;
    let write =
        |row: &mut [u8], value: &Value| column.write(row, param.big_endian, value).map_err(|_| Reason::Unsupported);
    write(row, &new)?;
    // A bitfield keeps only its low bits
    if column.is_bit_field() && number(&read(column, row)?) != Some(result) {
        write(row, &old)?;
        return Err(Reason::OutOfRange);
    }
    Ok(())
}
