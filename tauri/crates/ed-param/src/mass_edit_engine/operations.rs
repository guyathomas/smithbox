//! What an operation makes of a value (`MEValueOperation.cs`).
//!
//! Numbers are computed as `f64`. For a type of whole numbers the result is rounded, halves away from zero, and has to fit
//! into it. Bytes are changed through their text, `[1|2]`.

use sb_contract::{AppError, Result};
use sb_params::{parse_integer, Value};
use sb_settings::Localization;

use crate::edit_core::{integer_range, ParamField};
use crate::search_engine::pattern::{Clock, PatternError, Replacer};

/// An operation with its arguments.
pub(super) enum Work {
    Set(String),
    /// Adds to a number, and to the end of a text.
    Add {
        number: Option<f64>,
        text: String,
    },
    Prepend(String),
    Replace {
        what: String,
        with: String,
    },
    ReplacePattern(Box<Replacer>, Clock),
    /// Only for numbers.
    Compute(Box<dyn Fn(f64) -> f64>),
}

fn compute(compute: impl Fn(f64) -> f64 + 'static) -> Work {
    Work::Compute(Box::new(compute))
}

impl Work {
    /// `name` is one of [`FIELD`](super::help::FIELD), with as many arguments as it has there.
    pub fn new(name: &str, args: &[String], words: &Localization) -> Result<Self> {
        let text = |index: usize| args[index].clone();
        let number = |index: usize| number(&args[index], words);
        Ok(match name {
            "=" => Self::Set(text(0)),
            "+" => Self::Add { number: number(0).ok(), text: text(0) },
            "-" => {
                let less = number(0)?;
                compute(move |value| value - less)
            }
            "*" => {
                let times = number(0)?;
                compute(move |value| value * times)
            }
            "/" => {
                let by = number(0)?;
                compute(move |value| value / by)
            }
            "%" => {
                let by = number(0)?;
                compute(move |value| value % by)
            }
            "scale" => {
                let (times, center) = (number(0)?, number(1)?);
                compute(move |value| (value - center) * times + center)
            }
            "replace" if args[0].is_empty() => {
                return Err(AppError::invalid(words.get("PARAM_ME_Error_Replace_Nothing")));
            }
            "replace" => Self::Replace { what: text(0), with: text(1) },
            "replacex" => {
                let replacer = Replacer::new(&args[0], &args[1]).map_err(|error| pattern_error(&error, words))?;
                Self::ReplacePattern(Box::new(replacer), Clock::default())
            }
            "max" => {
                let least = number(0)?;
                compute(move |value| greater(value, least))
            }
            "min" => {
                let most = number(0)?;
                compute(move |value| -greater(-value, -most))
            }
            "round" => {
                let digits = parse_integer::<i32>(&args[0]).ok().filter(|digits| (0..=15).contains(digits));
                let digits = digits.ok_or_else(|| invalid(words, "PARAM_ME_Error_Round_Digits", &args[0]))?;
                compute(move |value| round(value, digits))
            }
            "ceil" => compute(f64::ceil),
            "floor" => compute(f64::floor),
            "prepend" => Self::Prepend(text(0)),
            _ => return Err(AppError::invalid(format!("There is no operation {name}"))),
        })
    }

    /// The answer has the type of `value`.
    pub fn on(&self, value: &Value, words: &Localization) -> Result<Value> {
        let is_number = !matches!(value, Value::Text(_) | Value::Bytes(_));
        let text = match self {
            Self::Add { number: Some(more), .. } if is_number => return typed(value, value.to_f64()? + more, words),
            Self::Compute(compute) if is_number => return typed(value, compute(value.to_f64()?), words),
            Self::Compute(_) => return Err(invalid(words, "PARAM_ME_Error_Needs_Number", &value.to_string())),
            Self::Set(text) => text.clone(),
            Self::Add { text, .. } => format!("{value}{text}"),
            Self::Prepend(text) => format!("{text}{value}"),
            Self::Replace { what, with } => value.to_string().replace(what, with),
            Self::ReplacePattern(replacer, clock) => {
                replacer.replace(&value.to_string(), clock).map_err(|error| pattern_error(&error, words))?
            }
        };
        convert(value, Value::Text(text), words)
    }
}

/// `Math.Max`. What isn't a number wins, and 0 is more than -0.
fn greater(a: f64, b: f64) -> f64 {
    if a.is_nan() || a > b || a == b && b.is_sign_negative() {
        a
    } else {
        b
    }
}

/// `Math.Round`, halves to the even digit.
fn round(value: f64, digits: i32) -> f64 {
    let factor = 10f64.powi(digits);
    if value.abs() < 1e16 {
        (value * factor).round_ties_even() / factor
    } else {
        value
    }
}

/// A result, in the type of the old value.
fn typed(old: &Value, new: f64, words: &Localization) -> Result<Value> {
    let is_whole = !matches!(old, Value::F32(_) | Value::F64(_));
    convert(old, Value::F64(if is_whole { new.round() } else { new }), words)
}

fn convert(old: &Value, new: Value, words: &Localization) -> Result<Value> {
    let result = match old {
        Value::I8(_) => new.to_i8().map(Value::I8),
        Value::U8(_) => new.to_u8().map(Value::U8),
        Value::I16(_) => new.to_i16().map(Value::I16),
        Value::U16(_) => new.to_u16().map(Value::U16),
        Value::I32(_) => new.to_i32().map(Value::I32),
        Value::U32(_) => new.to_u32().map(Value::U32),
        Value::F32(_) => new.to_f32().map(Value::F32),
        Value::F64(_) => new.to_f64().map(Value::F64),
        Value::Bytes(bytes) => Value::parse_bytes(&new.to_string(), bytes.len()),
        Value::Text(_) => Ok(Value::Text(new.to_string())),
    };
    result.map_err(|_| {
        let text = new.to_string();
        let range = match old {
            Value::I8(_) => (i8::MIN.into(), i8::MAX.into()),
            Value::U8(_) => (0, u8::MAX.into()),
            Value::I16(_) => (i16::MIN.into(), i16::MAX.into()),
            Value::U16(_) => (0, u16::MAX.into()),
            Value::I32(_) => (i32::MIN.into(), i32::MAX.into()),
            Value::U32(_) => (0, u32::MAX.into()),
            Value::Bytes(bytes) => {
                return AppError::invalid(words.format("PARAM_Edit_Invalid_Bytes", &[&text, &bytes.len()]))
            }
            _ => return not_a_number(&text, words),
        };
        match new {
            Value::Text(_) if parse_integer::<i128>(&text).is_err() => {
                invalid(words, "PARAM_ME_Error_Not_Whole", &text)
            }
            _ => out_of_range(&text, range, words),
        }
    })
}

/// Refuses a number that a field of a few bits can't hold, although its type can. It would lose its upper bits.
pub fn check_field(field: &ParamField, value: &Value, words: &Localization) -> Result<()> {
    match integer_range(field) {
        Some((min, max)) if !(min as f64..=max as f64).contains(&value.to_f64()?) => {
            Err(out_of_range(&value.to_string(), (min, max), words))
        }
        _ => Ok(()),
    }
}

/// `double.Parse`
pub(super) fn number(text: &str, words: &Localization) -> Result<f64> {
    Value::Text(text.to_owned()).to_f64().map_err(|_| not_a_number(text, words))
}

pub(super) fn not_a_number(text: &str, words: &Localization) -> AppError {
    invalid(words, "PARAM_SE_Error_Not_A_Number", text)
}

fn out_of_range(number: &str, (min, max): (i64, i64), words: &Localization) -> AppError {
    AppError::invalid(words.format("PARAM_ME_Error_Out_Of_Range", &[&number, &min, &max]))
}

fn pattern_error(error: &PatternError, words: &Localization) -> AppError {
    let (key, text) = error.text();
    invalid(words, key, text)
}

/// A message about a text.
pub(super) fn invalid(words: &Localization, key: &str, text: &str) -> AppError {
    AppError::invalid(words.format(key, &[&text]))
}
