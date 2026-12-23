//! What the arguments of an operation stand for (`MEOperationArgument.cs`).
//!
//! An argument is worked out in steps: when the command is read, for the first row of each param, for each row and for each
//! field. So what a command has no rows for can't fail.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::LazyLock;

use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use sb_params::{format_f64, parse_integer, Value};
use sb_project::project_model::names::culture_order;

use super::help::{self, ARGUMENT};
use super::operations::{invalid, not_a_number, number};
use super::script::unescape;
use crate::bank::ParamDoc;
use crate::edit_core::ParamField;
use crate::search_engine::{find_field, RowRef, RowSearch, SearchContext};

pub(super) enum Argument {
    Text(String),
    /// `self`, `vanilla`, `aux`: the field that is changed, in a bank.
    Same(Source),
    /// `field`, `vanillafield`, `auxfield`: a field with a name.
    Field(Source, String),
    Statistic {
        kind: Statistic,
        field: String,
        rows: RowSearch,
    },
    Random {
        min: f64,
        max: f64,
    },
    RandomWhole {
        min: i32,
        max: i32,
    },
    RandomOf(Vec<String>),
    ParamIndex,
    RowIndex,
    FieldIndex,
}

/// Where the row is that a value is taken from.
#[derive(Debug, Clone, Copy)]
pub(super) enum Source {
    Here,
    Vanilla,
    /// The index of another project that is loaded.
    Other(usize),
}

impl Source {
    /// For a param, a row and a field that isn't there.
    fn errors(self) -> [&'static str; 3] {
        match self {
            Self::Here | Self::Vanilla => [
                "PARAM_OpArg_Vanilla_Error_Locate_Vanilla_Param",
                "PARAM_OpArg_Vanilla_Error_Locate_Vanilla_Row",
                "PARAM_OpArg_Vanilla_Error_Locate_Property",
            ],
            Self::Other(_) => [
                "PARAM_OpArg_Aux_Error_Locate_Aux_Param",
                "PARAM_OpArg_Aux_Error_Locate_Aux_Row",
                "PARAM_OpArg_Aux_Error_Locate_Property",
            ],
        }
    }

    /// The param with the rows. `None` when they are those that are changed.
    fn param<'a>(self, cx: &'a SearchContext<'a>, doc: &'a ParamDoc) -> Result<Option<&'a ParamDoc>> {
        let bank = match self {
            Self::Here => return Ok(None),
            Self::Vanilla => &cx.banks.vanilla,
            Self::Other(index) => &cx.banks.others[index],
        };
        let param_type = doc.param().param_type.as_deref().unwrap_or(&doc.name);
        bank.get(&doc.name).map(Some).ok_or_else(|| invalid(&cx.texts, self.errors()[0], param_type))
    }

    fn row<'a>(self, cx: &SearchContext, other: Option<&'a ParamDoc>, row: RowRef<'a>) -> Result<RowRef<'a>> {
        let Some(other) = other else { return Ok(row) };
        row.equivalent(other).ok_or_else(|| invalid(&cx.texts, self.errors()[1], &row.id.to_string()))
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Statistic {
    Average,
    Median,
    Mode,
    Min,
    Max,
}

impl Argument {
    pub fn read(cx: &SearchContext, text: &str) -> Result<Self> {
        let words = &cx.texts;
        let mut text = unescape(text);
        if let Some(quoted) = text.strip_prefix('"').and_then(|text| text.strip_suffix('"')) {
            return Ok(Self::Text(quoted.to_owned()));
        }
        if let Some(name) = text.strip_prefix('$') {
            text = variable(cx, name)?;
        }
        let (name, rest) = text.split_once(' ').map_or((&*text, None), |(name, rest)| (name, Some(rest)));
        let Some(function) = help::find(ARGUMENT, name.trim()) else { return Ok(Self::Text(text)) };
        let count = function.args.len();
        let args = rest.filter(|_| count > 0).map(|rest| rest.splitn(count, ' ')).into_iter().flatten();
        let args = args.map(|arg| match arg.strip_prefix('$') {
            Some(name) => variable(cx, name),
            None => Ok(arg.to_owned()),
        });
        let args = args.collect::<Result<Vec<_>>>()?;
        if args.len() != count {
            let key = "PARAM_OpArg_ContextualArg_Wrong_Arg_Count";
            return Err(AppError::invalid(words.format(key, &[&function.name, &count])));
        }
        let other = || {
            let index = cx.banks.others.iter().position(|bank| bank.name() == args[0]);
            let error = || invalid(words, "PARAM_OpArg_Aux_Error_Locate_Param_Bank", &args[0]);
            index.map(Source::Other).ok_or_else(error)
        };
        let statistic =
            |kind| Self::Statistic { kind, field: args[0].clone(), rows: RowSearch::parse(&args[1], false) };
        Ok(match function.name {
            "self" => Self::Same(Source::Here),
            "field" => Self::Field(Source::Here, args[0].clone()),
            "vanilla" => Self::Same(Source::Vanilla),
            "aux" => Self::Same(other()?),
            "vanillafield" => Self::Field(Source::Vanilla, args[0].clone()),
            "auxfield" => Self::Field(other()?, args[1].clone()),
            "paramlookup" => Self::Text(look_up(cx, &args[0], &args[1], &args[2])?),
            "average" => statistic(Statistic::Average),
            "median" => statistic(Statistic::Median),
            "mode" => statistic(Statistic::Mode),
            "min" => statistic(Statistic::Min),
            "max" => statistic(Statistic::Max),
            "random" => {
                let [Ok(min), Ok(max)] = [&args[0], &args[1]].map(|arg| number(arg, words)) else {
                    return Err(AppError::invalid(words.get("PARAM_OpArg_Random_Error_Parse_Min_Max_Values")));
                };
                if max <= min {
                    return Err(AppError::invalid(words.get("PARAM_OpArg_Random_Error_Max_Higher_Than_Min")));
                }
                Self::Random { min, max }
            }
            "randint" => {
                let [Ok(min), Ok(max)] = [&args[0], &args[1]].map(|arg| parse_integer(arg)) else {
                    return Err(AppError::invalid(words.get("PARAM_OpArg_RandInt_Error_Parse_Min_Max_Values")));
                };
                if max <= min {
                    return Err(AppError::invalid(words.get("PARAM_OpArg_RandInt_Error_Max_Higher_Than_Min")));
                }
                Self::RandomWhole { min, max }
            }
            "randFrom" => {
                let doc = param(cx, &args[0])?;
                let values = values(cx, doc, &args[1], &RowSearch::parse(&args[2], false))?;
                Self::RandomOf(values.iter().map(Value::to_string).collect())
            }
            "paramIndex" => Self::ParamIndex,
            "rowIndex" => Self::RowIndex,
            _ => Self::FieldIndex,
        })
    }

    /// For the rows of a param, or without one for an operation that isn't about rows.
    pub fn in_param<'a>(
        &'a self,
        cx: &'a SearchContext<'a>,
        index: usize,
        doc: Option<&'a ParamDoc>,
    ) -> Result<InParam<'a>> {
        let need_doc = || doc.ok_or_else(|| AppError::invalid(cx.texts.get("PARAM_ME_Error_Needs_Row")));
        Ok(match self {
            Self::Text(text) => InParam::Text(text.into()),
            Self::Same(source) => InParam::Same(*source, source.param(cx, need_doc()?)?),
            Self::Field(source, name) => {
                let doc = need_doc()?;
                let other = source.param(cx, doc)?;
                InParam::Field(*source, other, field(cx, other.unwrap_or(doc), name)?)
            }
            Self::Statistic { kind, field, rows } => {
                InParam::Text(kind.of(cx, field, values(cx, need_doc()?, field, rows)?)?.into())
            }
            Self::ParamIndex => InParam::Text(index_text(doc.map(|_| index)).into()),
            Self::Random { .. } | Self::RandomWhole { .. } | Self::RandomOf(_) | Self::RowIndex | Self::FieldIndex => {
                InParam::Later(self)
            }
        })
    }
}

/// An argument for the rows of a param.
pub(super) enum InParam<'a> {
    Text(Cow<'a, str>),
    Same(Source, Option<&'a ParamDoc>),
    Field(Source, Option<&'a ParamDoc>, ParamField),
    Later(&'a Argument),
}

impl<'a> InParam<'a> {
    /// `None` for an operation that isn't about rows.
    pub fn in_row(&self, cx: &'a SearchContext<'a>, index: usize, row: Option<RowRef<'a>>) -> Result<InRow<'a>> {
        let need_row = || row.ok_or_else(|| AppError::invalid(cx.texts.get("PARAM_ME_Error_Needs_Row")));
        Ok(match self {
            Self::Text(text) => InRow::Text(text.clone()),
            Self::Same(source, other) => {
                let row = need_row()?;
                InRow::Same(*source, row.doc, source.row(cx, *other, row)?)
            }
            Self::Field(source, other, field) => {
                InRow::Text(source.row(cx, *other, need_row()?)?.value(field)?.to_string().into())
            }
            Self::Later(Argument::RowIndex) => InRow::Text(index_text(row.map(|_| index)).into()),
            Self::Later(argument) => InRow::Later(argument),
        })
    }
}

/// An argument for the fields of a row.
pub(super) enum InRow<'a> {
    Text(Cow<'a, str>),
    /// The param of the row that is changed, and the row with the value.
    Same(Source, &'a ParamDoc, RowRef<'a>),
    Later(&'a Argument),
}

impl InRow<'_> {
    /// Without a field for an operation that isn't about fields. `None` when the value is in a param of another version,
    /// which doesn't have the field.
    pub fn in_field(
        &self,
        cx: &SearchContext,
        index: usize,
        field: Option<&ParamField>,
    ) -> Result<Option<Cow<'_, str>>> {
        Ok(Some(match self {
            Self::Text(text) => Cow::Borrowed(text),
            Self::Same(Source::Here, _, row) => row.value(field.unwrap_or(&ParamField::Id))?.to_string().into(),
            Self::Same(source, doc, row) => {
                let field = field.ok_or_else(|| AppError::invalid(cx.texts.get(source.errors()[2])))?;
                let Some(theirs) = field.in_other(doc.param(), row.doc.param()) else { return Ok(None) };
                row.value(&theirs)?.to_string().into()
            }
            Self::Later(argument) => match argument {
                Argument::Random { min, max } => format_f64(random_below_1() * (max - min) + min).into(),
                Argument::RandomWhole { min, max } => {
                    let count = i64::from(*max) - i64::from(*min) + 1;
                    (i64::from(*min) + random_below(count as u64) as i64).to_string().into()
                }
                Argument::RandomOf(values) if values.is_empty() => return Err(no_rows(cx)),
                Argument::RandomOf(values) => Cow::Borrowed(&values[random_below(values.len() as u64) as usize]),
                _ => index_text(field.map(|_| index)).into(),
            },
        }))
    }
}

/// An operation that isn't about params, rows or fields has -1 for them.
fn index_text(index: Option<usize>) -> String {
    index.map_or_else(|| "-1".to_owned(), |index| index.to_string())
}

fn variable(cx: &SearchContext, name: &str) -> Result<String> {
    let value = cx.variables.and_then(|variables| variables.0.get(name));
    value.map(Value::to_string).ok_or_else(|| invalid(&cx.texts, "PARAM_SE_Error_Unknown_Variable", name))
}

fn param<'a>(cx: &SearchContext<'a>, name: &str) -> Result<&'a ParamDoc> {
    let error = || invalid(&cx.texts, "PARAM_OpArg_ParamLookup_Error_Locate_Param", name);
    cx.banks.primary.get(name).ok_or_else(error)
}

fn field(cx: &SearchContext, doc: &ParamDoc, name: &str) -> Result<ParamField> {
    let error = || invalid(&cx.texts, "PARAM_OpArg_Field_Error_Locate_Field", name);
    find_field(doc.param(), name).ok_or_else(error)
}

fn look_up(cx: &SearchContext, name: &str, id: &str, field: &str) -> Result<String> {
    let doc = param(cx, name)?;
    let id = parse_integer::<i32>(id).map_err(|_| invalid(&cx.texts, "PARAM_ME_Error_Not_Whole", id))?;
    let missing =
        |key, what: &dyn sb_settings::localization::Argument| AppError::invalid(cx.texts.format(key, &[what, &name]));
    let found = find_field(doc.param(), field);
    let found = found.ok_or_else(|| missing("PARAM_OpArg_ParamLookup_Error_Locate_Field", &field))?;
    let row = doc.rows_with_id(id).next().and_then(|index| RowRef::new(doc, index));
    let row = row.ok_or_else(|| missing("PARAM_OpArg_ParamLookup_Error_Locate_Row", &id))?;
    Ok(row.value(&found)?.to_string())
}

/// The values of a field in the rows of a param that a search finds.
fn values(cx: &SearchContext, doc: &ParamDoc, name: &str, rows: &RowSearch) -> Result<Vec<Value>> {
    let field = field(cx, doc, name)?;
    rows.run_on(cx, doc, RowRef::all(doc))?.iter().map(|row| row.value(&field)).collect()
}

fn no_rows(cx: &SearchContext) -> AppError {
    AppError::invalid(cx.texts.get("PARAM_ME_Error_No_Rows"))
}

impl Statistic {
    fn of(self, cx: &SearchContext, field: &str, values: Vec<Value>) -> Result<String> {
        if values.is_empty() {
            return Err(no_rows(cx));
        }
        let not_comparable = || invalid(&cx.texts, "PARAM_ME_Error_Not_Comparable", field);
        let number = |value: &Value| {
            value.to_f64().map_err(|_| match value {
                Value::Text(text) => not_a_number(text, &cx.texts),
                _ => not_comparable(),
            })
        };
        Ok(match self {
            Self::Average => {
                if matches!(values[0], Value::Text(_) | Value::Bytes(_)) {
                    return Err(invalid(&cx.texts, "PARAM_OpArg_Average_Error_Invalid_Type", field));
                }
                let numbers = values.iter().map(|value| Ok(value.to_f64()?)).collect::<Result<Vec<_>>>()?;
                format_f64(numbers.iter().sum::<f64>() / numbers.len() as f64)
            }
            Self::Median => {
                let mut sorted = values.iter().map(|value| Ok((number(value)?, value))).collect::<Result<Vec<_>>>()?;
                sorted.sort_by(|a, b| compare(a.0, b.0));
                sorted[sorted.len() / 2].1.to_string()
            }
            Self::Mode => {
                let mut counts = IndexMap::<String, usize>::new();
                for value in values {
                    let text = match value {
                        // -0 is 0
                        Value::F32(0.0) | Value::F64(0.0) => "0".to_owned(),
                        value => value.to_string(),
                    };
                    *counts.entry(text).or_default() += 1;
                }
                // The first of those that are there most often
                counts.into_iter().rev().max_by_key(|(_, count)| *count).map(|(text, _)| text).unwrap_or_default()
            }
            Self::Min | Self::Max => {
                let wanted = if matches!(self, Self::Min) { Ordering::Less } else { Ordering::Greater };
                let mut best = &values[0];
                for value in &values[1..] {
                    let order = match (value, best) {
                        (Value::Text(a), Value::Text(b)) => culture_order(a, b),
                        _ => compare(number(value)?, number(best)?),
                    };
                    if order == wanted {
                        best = value;
                    }
                }
                best.to_string()
            }
        })
    }
}

/// `double.CompareTo`: what isn't a number comes first.
fn compare(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()))
}

/// `SplitMix64`, started from what the standard library has for its hash maps.
fn random() -> u64 {
    const STEP: u64 = 0x9E37_79B9_7F4A_7C15;
    static STATE: LazyLock<AtomicU64> = LazyLock::new(|| AtomicU64::new(RandomState::new().build_hasher().finish()));
    let mut bits = STATE.fetch_add(STEP, Relaxed);
    bits = (bits ^ bits >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    bits = (bits ^ bits >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    bits ^ bits >> 31
}

fn random_below_1() -> f64 {
    (random() >> 11) as f64 / (1u64 << 53) as f64
}

fn random_below(count: u64) -> u64 {
    ((u128::from(random()) * u128::from(count)) >> 64) as u64
}
