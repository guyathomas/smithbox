//! What the finders look for in one param (`Tools/Finders`).

use sb_contract::{AppError, DocId, Result};
use sb_io::encoding::to_lower_invariant;
use sb_params::{parse_integer, Column, DefType, Value};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::assets::ParamAnnotation;
use crate::bank::ParamDoc;

/// What to look for. Words are separated by spaces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum Search {
    /// The fields with any of the words in their name. Case doesn't count. Without words every field.
    FieldNames {
        text: String,
        /// A word has to be a whole part of the name: `isBonus_Weapon` has `is`, `bonus` and `weapon`.
        exact: bool,
        community_names: bool,
        descriptions: bool,
    },
    /// The rows that have a value in some field.
    FieldValues {
        text: String,
        /// From `start` to `end`, instead of `text`. A text field has to be one of the two.
        range: bool,
        start: String,
        end: String,
        /// Only the first field of each row.
        first_only: bool,
    },
    /// The rows with any of the words in their name. Case counts.
    RowNames {
        text: String,
        /// Only the row at this place in its param, from 0.
        index: Option<u32>,
    },
    /// The first row with this ID in each param.
    RowIds { id: i32, index: Option<u32> },
    /// The fields that have every one of the values in some row.
    ValueSets { text: String },
    /// The params that have a row with every one of the IDs.
    IdSets { text: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum Finder {
    FieldNames,
    FieldValues,
    RowNames,
    RowIds,
    ValueSets,
    IdSets,
}

impl Search {
    pub fn finder(&self) -> Finder {
        match self {
            Self::FieldNames { .. } => Finder::FieldNames,
            Self::FieldValues { .. } => Finder::FieldValues,
            Self::RowNames { .. } => Finder::RowNames,
            Self::RowIds { .. } => Finder::RowIds,
            Self::ValueSets { .. } => Finder::ValueSets,
            Self::IdSets { .. } => Finder::IdSets,
        }
    }
}

/// Something that was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Hit {
    pub doc: DocId,
    pub row: Option<u32>,
    /// Its index in the paramdef.
    pub field: Option<u32>,
}

/// A search that was read, for as many params as needed.
pub(super) enum Prepared {
    FieldNames { words: Vec<String>, exact: bool, community_names: bool, descriptions: bool },
    FieldValues { wanted: Wanted, first_only: bool },
    RowNames { words: Vec<String>, index: Option<u32> },
    RowIds { id: i32, index: Option<u32> },
    ValueSets(Vec<Wanted>),
    IdSets(Vec<i32>),
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(' ').filter(|word| !word.is_empty())
}

impl Prepared {
    pub fn new(search: &Search, texts: &Localization) -> Result<Self> {
        let owned = |text: &str| words(text).map(str::to_owned).collect();
        let some = |text| match words(text).next() {
            None => Err(AppError::invalid(texts.get("PARAM_Find_Error_Nothing_Given"))),
            Some(_) => Ok(words(text)),
        };
        Ok(match search {
            Search::FieldNames { text, exact, community_names, descriptions } => Self::FieldNames {
                words: owned(&to_lower_invariant(text)),
                exact: *exact,
                community_names: *community_names,
                descriptions: *descriptions,
            },
            Search::FieldValues { text, range, start, end, first_only } => Self::FieldValues {
                wanted: match range {
                    true => Wanted::between(start, end),
                    false => Wanted::exactly(text),
                },
                first_only: *first_only,
            },
            Search::RowNames { text, index } => Self::RowNames { words: owned(text), index: *index },
            Search::RowIds { id, index } => Self::RowIds { id: *id, index: *index },
            Search::ValueSets { text } => Self::ValueSets(some(text)?.map(Wanted::exactly).collect()),
            Search::IdSets { text } => {
                let id = |word: &str| {
                    let error = |_| AppError::invalid(texts.format("PARAM_Find_Error_Not_An_ID", &[&word]));
                    parse_integer::<i32>(word).map_err(error)
                };
                Self::IdSets(some(text)?.map(id).collect::<Result<_>>()?)
            }
        })
    }

    /// Calls `add` for everything that matches in a param, in the order of its rows and fields.
    pub fn run(&self, doc: &ParamDoc, names: Option<&ParamAnnotation>, add: &mut dyn FnMut(Hit)) {
        let whole = Hit { doc: doc.id, row: None, field: None };
        let at = |index: usize| Hit { row: Some(doc.row_uid(index)), ..whole };
        let field = |column: &Column| Some(column.field_index() as u32);
        match self {
            Self::FieldNames { words, exact, community_names, descriptions } => {
                let Some(def) = doc.param().applied_paramdef() else { return };
                for (index, field) in (0..).zip(&def.fields) {
                    let name = field.internal_name.as_str();
                    let annotation = names.and_then(|names| names.fields.get(name));
                    let community_name = annotation.filter(|_| *community_names).map(|names| names.name.as_str());
                    let description = annotation.filter(|_| *descriptions).map(|names| names.description.as_str());
                    let others = [community_name, description].into_iter().flatten();
                    if has_word(words, *exact, name, others) {
                        add(Hit { field: Some(index), ..whole });
                    }
                }
            }
            Self::FieldValues { wanted, first_only } => {
                let is_searched = |column: &&Column| column.display_type() != DefType::Dummy8;
                let columns = doc.param().columns().iter().filter(is_searched);
                let tests: Vec<_> = columns.filter_map(|column| Some((column, wanted.of(column)?))).collect();
                for index in 0..doc.rows().len() {
                    for (column, test) in &tests {
                        if doc.param().value(index, column).is_ok_and(|value| test.matches(&value)) {
                            add(Hit { field: field(column), ..at(index) });
                            if *first_only {
                                break;
                            }
                        }
                    }
                }
            }
            Self::RowNames { words, index: wanted } => {
                for (index, row) in doc.param().rows().iter().enumerate() {
                    let name = row.name.as_deref().unwrap_or_default();
                    let is_at = wanted.is_none_or(|wanted| wanted as usize == index);
                    let matches = || words.is_empty() || words.iter().any(|word| name.contains(word.as_str()));
                    if is_at && !name.is_empty() && matches() {
                        add(at(index));
                    }
                }
            }
            Self::RowIds { id, index: wanted } => {
                let is_at = |index: &usize| wanted.is_none_or(|wanted| wanted as usize == *index);
                if let Some(index) = doc.rows_with_id(*id).find(is_at) {
                    add(at(index));
                }
            }
            Self::ValueSets(values) => {
                for column in doc.param().columns().iter().filter(|column| !column.is_byte_array()) {
                    if has_all(doc, column, values) {
                        add(Hit { field: field(column), ..whole });
                    }
                }
            }
            Self::IdSets(ids) => {
                if ids.iter().all(|id| doc.rows_with_id(*id).len() > 0) {
                    add(whole);
                }
            }
        }
    }
}

fn has_word<'a>(wanted: &[String], exact: bool, name: &str, mut others: impl Iterator<Item = &'a str>) -> bool {
    if wanted.is_empty() {
        return true;
    }
    if exact {
        let is_wanted = |part: &str| wanted.contains(&to_lower_invariant(part));
        return parts(name).into_iter().any(is_wanted) || others.any(|text| words(text).any(is_wanted));
    }
    let has = |text: &str| {
        let text = to_lower_invariant(text);
        wanted.iter().any(|word| text.contains(word.as_str()))
    };
    has(name) || others.any(has)
}

/// The parts of an internal name: each capital of `isBonus_HPRate` begins one, and `_` is between two.
fn parts(name: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    for part in name.split('_') {
        let mut from = 0;
        for (at, _) in part.char_indices().filter(|(at, letter)| *at > 0 && letter.is_ascii_uppercase()) {
            parts.push(&part[from..at]);
            from = at;
        }
        parts.push(&part[from..]);
    }
    parts
}

/// Whether every value is in some row.
fn has_all(doc: &ParamDoc, column: &Column, values: &[Wanted]) -> bool {
    let Some(mut missing) = values.iter().map(|value| value.of(column)).collect::<Option<Vec<_>>>() else {
        return false;
    };
    for index in 0..doc.rows().len() {
        let Ok(value) = doc.param().value(index, column) else { return false };
        missing.retain(|test| !test.matches(&value));
        if missing.is_empty() {
            return true;
        }
    }
    false
}

/// A value as it was typed, read for each type a field can have.
#[derive(Debug, Clone)]
pub(super) struct Wanted {
    texts: [String; 2],
    /// A whole number.
    integers: Option<[i64; 2]>,
    /// For fields with whole numbers too, because `0.5` to `20` has some.
    numbers: Option<[f64; 2]>,
    /// As exact as the fields are: `0.1` is what a field with 0.1 has.
    floats: Option<[f32; 2]>,
    /// `true` and `false`, for fields with one of the two.
    truths: Option<[bool; 2]>,
    is_range: bool,
}

/// [`Wanted`] for one field.
#[derive(Debug, Clone)]
pub(super) enum Test<'a> {
    Integer(i64),
    Integers([f64; 2]),
    Float([f32; 2]),
    Double([f64; 2]),
    Truth([bool; 2]),
    Text(&'a [String; 2]),
}

fn both<T>(texts: &[String; 2], read: impl Fn(&str) -> Option<T>) -> Option<[T; 2]> {
    Some([read(&texts[0])?, read(&texts[1])?])
}

impl Wanted {
    fn exactly(text: &str) -> Self {
        Self { is_range: false, ..Self::between(text, text) }
    }

    fn between(start: &str, end: &str) -> Self {
        let texts = [start.to_owned(), end.to_owned()];
        let value = |text: &str| Value::Text(text.to_owned());
        Self {
            integers: both(&texts, |text| parse_integer(text).ok()),
            numbers: both(&texts, |text| value(text).to_f64().ok()),
            floats: both(&texts, |text| value(text).to_f32().ok()),
            truths: both(&texts, |text| match to_lower_invariant(text.trim()).as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            }),
            texts,
            is_range: true,
        }
    }

    /// `None` when no value of the field can match.
    fn of(&self, column: &Column) -> Option<Test<'_>> {
        let integer = || match (self.is_range, self.integers) {
            (false, Some([value, _])) => Some(Test::Integer(value)),
            (false, None) => None,
            (true, _) => self.numbers.map(Test::Integers),
        };
        match column.display_type() {
            DefType::F32 | DefType::Angle32 => self.floats.map(Test::Float),
            DefType::F64 => self.numbers.map(Test::Double),
            DefType::FixStr | DefType::FixStrW => Some(Test::Text(&self.texts)),
            DefType::B32 => self.truths.map(Test::Truth).or_else(integer),
            _ => integer(),
        }
    }
}

impl Test<'_> {
    fn matches(&self, value: &Value) -> bool {
        // NaN is found by its name
        let between = |value: f64, [least, most]: [f64; 2]| {
            value >= least && value <= most || value.is_nan() && (least.is_nan() || most.is_nan())
        };
        match (self, value) {
            (Self::Text(texts), Value::Text(value)) => texts.contains(value),
            (Self::Float(limits), Value::F32(value)) => between((*value).into(), limits.map(f64::from)),
            (Self::Double(limits), Value::F64(value)) => between(*value, *limits),
            (Self::Integer(wanted), _) => value.to_f64().is_ok_and(|value| value == *wanted as f64),
            (Self::Integers(limits), _) => value.to_f64().is_ok_and(|value| between(value, *limits)),
            (Self::Truth(truths), Value::I32(value)) => truths.contains(&(*value != 0)),
            _ => false,
        }
    }
}
