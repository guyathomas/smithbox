//! Finds rows, and works out what steps make of them (`ParamStructuredMassEditPlanner.cs`). Nothing here changes a param.

use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, LazyLock};

use fancy_regex::Regex;
use indexmap::IndexMap;
use sb_contract::{AppError, DocId, Result};
use sb_params::{format_f64, parse_integer, Column, DefType, Param, Value};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::assets::ParamAssets;
use crate::bank::{Against, ParamBanks, ParamDoc};
use crate::edit_core::{integer_range, ParamField};
use crate::mass_edit_engine::{check_field, operate};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MassEditComparison")]
pub enum Comparison {
    Equals,
    NotEquals,
    Contains,
    AtLeast,
    AtMost,
    /// With `value2` as the other end. Either can be the lower one.
    Between,
}

/// A row has to meet it to be found. Without a field it isn't there yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MassEditCondition")]
pub struct Condition {
    /// `ID`, `Name` or an internal name.
    pub field: String,
    pub comparison: Comparison,
    pub value: String,
    pub value2: String,
}

/// What a row must be to be found. What is empty matches everything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MassEditFilter")]
pub struct Filter {
    /// `10, 20, 100-199`
    pub ids: String,
    pub name: String,
    pub exact_name: bool,
    /// Only rows that differ from the game's.
    pub modified_only: bool,
    pub conditions: Vec<Condition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MassEditFieldKind")]
pub enum FieldKind {
    Number,
    Text,
    /// A byte array. No step can change it, but a condition can compare its text.
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(rename = "MassEditOperator")]
pub enum Operator {
    Set,
    Add,
    Subtract,
    MultiplyBy,
    DivideBy,
    AtLeast,
    AtMost,
    Round,
    SetRandom,
    SetRandomInteger,
    /// `value` is the other field.
    CopyField,
    Prefix,
    Suffix,
    /// `value` with `value2`
    Replace,
}

/// One change to every row that was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MassEditStep")]
pub struct Step {
    pub field: String,
    pub operator: Operator,
    pub value: String,
    /// Of the operators that take two.
    pub value2: String,
}

impl Operator {
    /// Those that can change a field of a kind. The first is the default.
    pub fn of(kind: FieldKind) -> &'static [Self] {
        match kind {
            FieldKind::Number => &[
                Self::Set,
                Self::Add,
                Self::Subtract,
                Self::MultiplyBy,
                Self::DivideBy,
                Self::AtLeast,
                Self::AtMost,
                Self::Round,
                Self::SetRandom,
                Self::SetRandomInteger,
                Self::CopyField,
            ],
            FieldKind::Text => &[Self::Set, Self::Prefix, Self::Suffix, Self::Replace, Self::CopyField],
            FieldKind::Unsupported => &[Self::Set],
        }
    }
}

impl Step {
    /// Whether the user has filled in what it needs. A text can be set to nothing, a number can't.
    pub fn is_complete(&self, kind: FieldKind) -> bool {
        let is_given = |value: &str| !value.trim().is_empty();
        !self.field.is_empty()
            && match self.operator {
                Operator::Round => true,
                Operator::Replace => !self.value.is_empty(),
                Operator::SetRandom | Operator::SetRandomInteger => is_given(&self.value) && is_given(&self.value2),
                Operator::CopyField => is_given(&self.value),
                _ => kind != FieldKind::Number || is_given(&self.value),
            }
    }
}

/// A row that was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Match {
    pub doc: DocId,
    pub row: u32,
}

impl Match {
    /// `NpcParam  100  Wolf`. `None` when the row is gone.
    pub fn label(&self, banks: &ParamBanks) -> Option<String> {
        let doc = banks.doc(self.doc)?;
        let row = &doc.param().rows()[doc.index(self.row)?];
        Some(match row.name.as_deref().unwrap_or_default() {
            "" => format!("{}  {}", doc.name, row.id),
            name => format!("{}  {}  {name}", doc.name, row.id),
        })
    }
}

/// A field that some of the params have.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldInfo {
    pub field: String,
    /// Its name for people, or the internal one again.
    pub name: String,
    pub kind: FieldKind,
    /// As .NET calls it.
    pub type_name: &'static str,
    /// How many of the params, or of the rows found, have it.
    pub count: usize,
}

/// A new value for a field of a row.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub found: Match,
    /// Its internal name.
    pub name: Arc<str>,
    pub field: ParamField,
    pub old: Value,
    pub new: Value,
}

/// What an edit will do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub changes: Vec<Change>,
    /// What can't be changed, by the reason.
    pub skips: IndexMap<String, Vec<Match>>,
    /// Rows with a change.
    pub rows: usize,
    /// Params with a change.
    pub params: usize,
    /// Fields that have the new value already.
    pub unchanged: usize,
}

pub fn kind_of(field: &ParamField) -> FieldKind {
    match field {
        ParamField::Id => FieldKind::Number,
        ParamField::Name => FieldKind::Text,
        ParamField::Column(column) if column.is_byte_array() => FieldKind::Unsupported,
        ParamField::Column(column) => match column.display_type() {
            DefType::FixStr | DefType::FixStrW => FieldKind::Text,
            _ => FieldKind::Number,
        },
    }
}

fn type_name(column: &Column) -> &'static str {
    match column.display_type() {
        DefType::S8 => "SByte",
        DefType::U8 => "Byte",
        DefType::S16 => "Int16",
        DefType::U16 => "UInt16",
        DefType::S32 | DefType::B32 => "Int32",
        DefType::U32 => "UInt32",
        DefType::F32 | DefType::Angle32 => "Single",
        DefType::F64 => "Double",
        DefType::FixStr | DefType::FixStrW => "String",
        DefType::Dummy8 if column.is_byte_array() => "Byte[]",
        DefType::Dummy8 => "Byte",
    }
}

/// The fields of params, `ID` and `Name` first, then in the order in which the first param that has them does. Each param
/// counts for as many as is given with it.
pub fn fields(assets: &ParamAssets, language: &str, params: &[(&ParamDoc, usize)]) -> Vec<FieldInfo> {
    let total = params.iter().map(|(_, count)| count).sum();
    let own = |field: &str, kind, type_name| FieldInfo {
        field: field.to_owned(),
        name: field.to_owned(),
        kind,
        type_name,
        count: total,
    };
    let mut fields = vec![own("ID", FieldKind::Number, "Int32"), own("Name", FieldKind::Text, "String")];
    let mut known: IndexMap<&str, FieldInfo> = IndexMap::new();
    for (doc, count) in params {
        let param = doc.param();
        let annotation = assets.param_annotation(param.param_type.as_deref().unwrap_or_default(), language);
        let mut seen = HashSet::new();
        for column in param.columns() {
            let Some(def) = param.field(column).filter(|def| seen.insert(def.internal_name.as_str())) else { continue };
            let info = known.entry(&def.internal_name).or_insert_with(|| {
                let name = annotation.and_then(|annotation| annotation.fields.get(&def.internal_name));
                let names = [name.map_or("", |annotation| &annotation.name), &def.display_name, &def.internal_name];
                let name = names.into_iter().find(|name| !name.trim().is_empty()).unwrap_or_default();
                FieldInfo {
                    field: def.internal_name.clone(),
                    name: name.to_owned(),
                    kind: kind_of(&ParamField::Column(*column)),
                    type_name: type_name(column),
                    count: 0,
                }
            });
            info.count += count;
        }
    }
    fields.extend(known.into_values());
    fields
}

/// Reads `10, 20, 100-199` or `100..199`. `None` when a part of it means nothing.
pub fn parse_ids(text: &str) -> Option<Vec<(i32, i32)>> {
    static RANGE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(-?\d+)\s*(?:\.\.|-)\s*(-?\d+)\s*$").expect("the pattern is right"));
    let part = |part: &str| {
        if let Ok(id) = parse_integer(part) {
            return Some((id, id));
        }
        let range = RANGE.captures(part).ok()??;
        let end = |at| parse_integer::<i32>(range.get(at)?.as_str()).ok();
        let (first, last) = (end(1)?, end(2)?);
        Some((first.min(last), first.max(last)))
    };
    text.split(',').map(str::trim).filter(|part| !part.is_empty()).map(part).collect()
}

/// `double.TryParse` without separators for thousands, and without `NaN`, which nothing can be compared with.
fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.contains(',') {
        return None;
    }
    Value::Text(text.to_owned()).to_f64().ok().filter(|number| !number.is_nan())
}

fn number_of(value: &Value) -> Option<f64> {
    match value {
        Value::Text(_) | Value::Bytes(_) => None,
        value => value.to_f64().ok(),
    }
}

/// Why nothing can be found with a filter.
pub fn filter_problem(filter: &Filter, words: &Localization) -> Option<String> {
    if parse_ids(&filter.ids).is_none() {
        return Some(words.format("PARAM_StructuredMassEdit_Problem_IDs", &[&filter.ids.trim()]));
    }
    let wrong = |condition: &Condition| {
        let values: &[&String] = match condition.comparison {
            Comparison::AtLeast | Comparison::AtMost => &[&condition.value],
            Comparison::Between => &[&condition.value, &condition.value2],
            _ => &[],
        };
        let value = values.iter().find(|value| number(value).is_none())?.trim();
        Some(words.format("PARAM_StructuredMassEdit_Problem_Number", &[&condition.field.trim(), &value]))
    };
    conditions(filter).find_map(wrong)
}

fn conditions(filter: &Filter) -> impl Iterator<Item = &Condition> {
    filter.conditions.iter().filter(|condition| !condition.field.trim().is_empty())
}

/// The rows that match a filter without a problem, param by param. With `limit`, only those among these. A param without a
/// field that a condition is about has none.
pub fn find(
    banks: &ParamBanks,
    params: &[&ParamDoc],
    limit: Option<&HashSet<u32>>,
    filter: &Filter,
) -> Result<Vec<Match>> {
    let ids = parse_ids(&filter.ids).unwrap_or_default();
    let name = folded(filter.name.trim());
    let mut found = Vec::new();
    for doc in params {
        let param = doc.param();
        let tests: Option<Vec<_>> = conditions(filter)
            .map(|condition| Some((ParamField::of(param, condition.field.trim())?, Test::new(condition))))
            .collect();
        let Some(tests) = tests else { continue };
        let modified = filter.modified_only.then(|| banks.changed_rows(doc.id, Against::Vanilla));
        for (index, (row, uid)) in param.rows().iter().zip(doc.rows()).enumerate() {
            let has_name = || {
                let own = folded(row.name.as_deref().unwrap_or_default());
                name.is_empty() || if filter.exact_name { own == name } else { own.contains(&name) }
            };
            let is_candidate = limit.is_none_or(|limit| limit.contains(uid))
                && (ids.is_empty() || ids.iter().any(|&(first, last)| (first..=last).contains(&row.id)))
                && has_name()
                && modified.as_ref().is_none_or(|modified| modified.contains(uid));
            if !is_candidate {
                continue;
            }
            let mut matches = true;
            for (field, test) in &tests {
                matches = matches && test.passes(&field.value(param, index)?);
            }
            if matches {
                found.push(Match { doc: doc.id, row: *uid });
            }
        }
    }
    Ok(found)
}

/// For a comparison without case, as `OrdinalIgnoreCase`: letter by letter in upper case, where both small sigmas are the
/// same and the Kelvin sign isn't a `k`.
fn folded(text: &str) -> String {
    let upper = |letter: char| {
        let mut upper = letter.to_uppercase();
        match letter {
            // They would be an I and an S, but not the other way round
            'ı' | 'ſ' => letter,
            _ if upper.len() == 1 => upper.next().unwrap_or(letter),
            _ => letter,
        }
    };
    text.chars().map(upper).collect()
}

/// A condition with its values read.
struct Test {
    comparison: Comparison,
    text: String,
    number: Option<f64>,
    other: Option<f64>,
}

impl Test {
    fn new(condition: &Condition) -> Self {
        Self {
            comparison: condition.comparison,
            text: folded(condition.value.trim()),
            number: number(&condition.value),
            other: number(&condition.value2),
        }
    }

    fn passes(&self, value: &Value) -> bool {
        let text = || folded(&value.to_string());
        // Or a field that shows 0.1 wouldn't be 0.1
        let is_f32 = matches!(value, Value::F32(_));
        let wanted = |number: f64| if is_f32 { f64::from(number as f32) } else { number };
        let numbers = number_of(value).zip(self.number.map(wanted));
        // Numbers as numbers, so that 1 is 1.0
        let is_equal = || numbers.map_or_else(|| text() == self.text, |(value, wanted)| value == wanted);
        match self.comparison {
            Comparison::Equals => is_equal(),
            Comparison::NotEquals => !is_equal(),
            Comparison::Contains => text().contains(&self.text),
            Comparison::AtLeast => numbers.is_some_and(|(value, least)| value >= least),
            Comparison::AtMost => numbers.is_some_and(|(value, most)| value <= most),
            Comparison::Between => numbers
                .zip(self.other.map(wanted))
                .is_some_and(|((value, one), other)| value >= one.min(other) && value <= one.max(other)),
        }
    }
}

/// Changes that can't be made, by their step and by what the field needs. A reason can have the value that doesn't fit, so
/// there could be one for each row. When there are several, what the field needs is the reason for all of them.
struct Skipped<'a> {
    words: &'a Localization,
    groups: IndexMap<(usize, String), (String, Vec<Match>)>,
}

impl Skipped<'_> {
    fn add(&mut self, step: usize, general: String, reason: String, found: Match) {
        let new = || (reason.clone(), Vec::new());
        let (shown, rows) = self.groups.entry((step, general.clone())).or_insert_with(new);
        if *shown != reason {
            *shown = general;
        }
        rows.push(found);
    }

    fn add_failed(&mut self, step: usize, name: &str, field: &ParamField, error: &AppError, found: Match) {
        let words = self.words;
        let failed = |reason: &str| words.format("PARAM_StructuredMassEdit_Skip_Failed", &[&name, &reason]);
        let reason = failed(&error.message);
        let general = match integer_range(field) {
            Some((min, max)) => failed(&words.format("PARAM_StructuredMassEdit_Skip_Not_Whole", &[&min, &max])),
            None if kind_of(field) == FieldKind::Unsupported => reason.clone(),
            None => failed(words.get("PARAM_StructuredMassEdit_Skip_Not_A_Number")),
        };
        self.add(step, general, reason, found);
    }

    fn by_reason(self) -> IndexMap<String, Vec<Match>> {
        let mut skips: IndexMap<_, Vec<_>> = IndexMap::new();
        for (reason, rows) in self.groups.into_values() {
            skips.entry(reason).or_default().extend(rows);
        }
        skips
    }
}

/// The field that a step changes in a param, and the one it copies. Or why it changes no row of it.
fn fields_of(words: &Localization, param: &Param, step: &Step) -> Result<(ParamField, Option<ParamField>), String> {
    let no_field = || words.format("PARAM_StructuredMassEdit_Skip_No_Field", &[&step.field]);
    let field = ParamField::of(param, &step.field).ok_or_else(no_field)?;
    if step.operator != Operator::CopyField {
        return Ok((field, None));
    }
    let name = step.value.trim();
    let no_source = || {
        let reason = words.format("PARAM_StructuredMassEdit_Skip_No_Source_Field", &[&name]);
        words.format("PARAM_StructuredMassEdit_Skip_Failed", &[&step.field, &reason])
    };
    Ok((field, Some(ParamField::of(param, name).ok_or_else(no_source)?)))
}

/// What the steps have made of a row so far, in the order in which the fields were changed first.
type Pending = IndexMap<Arc<str>, (ParamField, Value)>;

/// Works out what the steps change in each row. They run in their order, each on what the last one left. One that can't
/// change a row is left out for that row.
pub fn plan(banks: &ParamBanks, words: &Localization, found: &[Match], steps: &[Step]) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut skipped = Skipped { words, groups: IndexMap::new() };
    let names: Vec<Arc<str>> = steps.iter().map(|step| step.field.as_str().into()).collect();
    for matches in found.chunk_by(|a, b| a.doc == b.doc) {
        let Some(doc) = banks.doc(matches[0].doc) else { continue };
        let fields: Vec<_> = steps.iter().map(|step| fields_of(words, doc.param(), step)).collect();
        let rows_before = plan.rows;
        for found in matches {
            // Deleted since
            let Some(index) = doc.index(found.row) else { continue };
            let mut pending = Pending::new();
            for (at, step) in steps.iter().enumerate() {
                let (field, source) = match &fields[at] {
                    Ok(fields) => fields,
                    Err(reason) => {
                        skipped.add(at, reason.clone(), reason.clone(), *found);
                        continue;
                    }
                };
                let value = |name: &str, field: &ParamField| match pending.get(name) {
                    Some((_, value)) => Ok(value.clone()),
                    None => field.value(doc.param(), index),
                };
                let current = value(&step.field, field)?;
                let source = source.map(|source| value(step.value.trim(), &source)).transpose()?;
                match compute(words, step, &current, source.as_ref()) {
                    Ok(value) => drop(pending.insert(names[at].clone(), (*field, value))),
                    Err(error) => skipped.add_failed(at, &step.field, field, &error, *found),
                }
            }
            let changes_before = plan.changes.len();
            for (name, (field, new)) in pending {
                let old = field.value(doc.param(), index)?;
                // Not after each step, as a later one can bring a number back into the few bits of the field
                if let Err(error) = check_field(&field, &new, words) {
                    skipped.add_failed(steps.len(), &name, &field, &error, *found);
                } else if old == new {
                    plan.unchanged += 1;
                } else {
                    plan.changes.push(Change { found: *found, name, field, old, new });
                }
            }
            plan.rows += usize::from(plan.changes.len() > changes_before);
        }
        plan.params += usize::from(plan.rows > rows_before);
    }
    plan.skips = skipped.by_reason();
    Ok(plan)
}

/// With the operations of the mass edit language, so that a step gives the same as the command that has its operation.
/// `source` is what `CopyField` copies.
fn compute(words: &Localization, step: &Step, current: &Value, source: Option<&Value>) -> Result<Value> {
    let run = |name: &str, value: &str| operate(name, current, &[value.to_owned()], words);
    let (value, trimmed) = (step.value.as_str(), step.value.trim());
    match step.operator {
        Operator::Set => run("=", value),
        Operator::Add => run("+", trimmed),
        Operator::Subtract => run("-", trimmed),
        Operator::MultiplyBy => run("*", trimmed),
        Operator::DivideBy => run("/", trimmed),
        Operator::AtLeast => run("max", trimmed),
        Operator::AtMost => run("min", trimmed),
        Operator::Round => run("round", if trimmed.is_empty() { "0" } else { trimmed }),
        Operator::SetRandom => run("=", &random(words, step)?),
        Operator::SetRandomInteger => run("=", &random_integer(words, step)?),
        Operator::CopyField => run("=", &source.map_or_else(String::new, Value::to_string)),
        Operator::Prefix => run("prepend", value),
        Operator::Suffix => match current {
            Value::Text(text) => Ok(Value::Text(format!("{text}{value}"))),
            number => run("=", &format!("{number}{value}")),
        },
        Operator::Replace => operate("replace", current, &[value.to_owned(), step.value2.clone()], words),
    }
}

/// The ends of a random range, the lower one first.
fn range(words: &Localization, step: &Step) -> Result<(f64, f64)> {
    let end = |text| number(text).filter(|end| end.is_finite());
    let ends = end(&step.value).zip(end(&step.value2));
    let (one, other) =
        ends.ok_or_else(|| AppError::invalid(words.get("PARAM_StructuredMassEdit_Skip_Random_Range")))?;
    Ok((one.min(other), one.max(other)))
}

fn random(words: &Localization, step: &Step) -> Result<String> {
    let (low, high) = range(words, step)?;
    Ok(format_f64(low + random_part() * (high - low)))
}

fn random_integer(words: &Localization, step: &Step) -> Result<String> {
    let (low, high) = range(words, step)?;
    let (first, last) = (low.ceil() as i64, high.floor() as i64);
    if first > last {
        let key = "PARAM_StructuredMassEdit_Skip_No_Whole_Number";
        return Err(AppError::invalid(words.format(key, &[&step.value.trim(), &step.value2.trim()])));
    }
    let count = i128::from(last) - i128::from(first) + 1;
    let step = (random_part() * count as f64) as i128;
    Ok((i128::from(first) + step.min(count - 1)).to_string())
}

/// From 0 up to but without 1.
fn random_part() -> f64 {
    // Every state has other keys, which come from the system
    (RandomState::new().hash_one(0) >> 11) as f64 / (1u64 << 53) as f64
}
