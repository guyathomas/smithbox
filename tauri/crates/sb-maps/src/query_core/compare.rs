use sb_core::filter::{Candidate, Filter};
use sb_fields::Value;
use serde::{Deserialize, Serialize};

use super::number::{parse_number, parse_numbers};
use super::value::{enum_name, value_text, Numbers};

/// How the input is compared with a value (`MsbQueryComparison`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Comparison {
    #[default]
    Contains,
    Equals,
    NotEquals,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Between,
}

impl Comparison {
    /// Whether the inputs ask for anything. A range can be given by its upper end alone.
    pub fn has_input(self, value: &str, value2: &str) -> bool {
        !value.trim().is_empty() || (self == Self::Between && !value2.trim().is_empty())
    }
}

/// An input for text, parsed once: the filter syntax of the lists, where an empty input matches everything
/// (`MsbQueryMatcher.MatchText`).
#[derive(Debug, Clone, Default)]
pub struct TextTest(Option<Filter>);

impl TextTest {
    pub fn new(input: &str, exact: bool) -> Self {
        let input = input.trim();
        Self((!input.is_empty()).then(|| Filter::parse(input, exact)))
    }

    /// Whether one of the two texts matches.
    pub fn matches(&self, text: &str, alias: &str) -> bool {
        self.0.as_ref().is_none_or(|filter| filter.matches(&Candidate::new(text).alias(alias)))
    }
}

/// An input for values, parsed once (`MsbQueryMatcher.Compare`).
///
/// Text is matched as text, and numbers as numbers, so that `1` finds 1.0. A vector is a list of numbers: it equals an
/// input with as many numbers when they are all the same, and otherwise it matches one number when any of its
/// components does.
#[derive(Debug, Clone)]
pub struct ValueTest {
    comparison: Comparison,
    exact: bool,
    input: String,
    text: TextTest,
    /// The numbers of the input, if it is numbers.
    numbers: Option<Vec<f64>>,
    low: Option<f64>,
    high: Option<f64>,
}

impl ValueTest {
    /// `value2` is the other end for [`Comparison::Between`]. Either can be left out, and they can be given either way
    /// round.
    pub fn new(comparison: Comparison, value: &str, value2: &str, exact: bool) -> Self {
        let input = value.trim();
        let (mut low, mut high) = (parse_number(input), parse_number(value2));
        if low > high && high.is_some() {
            (low, high) = (high, low);
        }
        Self {
            comparison,
            exact,
            input: input.to_owned(),
            text: TextTest::new(input, exact),
            numbers: parse_numbers(input),
            low,
            high,
        }
    }

    pub fn matches(&self, value: &Value) -> bool {
        match self.comparison {
            Comparison::Contains => {
                self.exact.then(|| self.equals_numbers(value)).flatten().unwrap_or_else(|| self.contains(value))
            }
            Comparison::Equals => self.equals(value),
            Comparison::NotEquals => !self.equals(value),
            Comparison::Less => self.any(value, |a, b| a < b),
            Comparison::LessOrEqual => self.any(value, |a, b| a <= b),
            Comparison::Greater => self.any(value, |a, b| a > b),
            Comparison::GreaterOrEqual => self.any(value, |a, b| a >= b),
            Comparison::Between => self.is_between(value),
        }
    }

    fn contains(&self, value: &Value) -> bool {
        let name = if let Value::Enum(value) = value { enum_name(value) } else { "".into() };
        match value {
            Value::String(text) => self.text.matches(text, &name),
            value => self.text.matches(&value_text(value), &name),
        }
    }

    fn equals(&self, value: &Value) -> bool {
        self.equals_numbers(value).unwrap_or_else(|| {
            let is_input = |text: &str| eq_ignore_case(text.trim(), &self.input);
            is_input(&value_text(value)) || matches!(value, Value::Enum(value) if is_input(&enum_name(value)))
        })
    }

    /// `None` if one of the two isn't numbers.
    fn equals_numbers(&self, value: &Value) -> Option<bool> {
        let input = self.numbers.as_deref()?;
        let numbers = Numbers::of(value)?;
        if input.len() == numbers.len() {
            return Some(input.iter().zip(&*numbers).all(|(a, b)| is_same(*a, *b)));
        }
        Some(matches!(input, [input] if numbers.iter().any(|number| is_same(*number, *input))))
    }

    fn any(&self, value: &Value, compare: impl Fn(f64, f64) -> bool) -> bool {
        let Some([input]) = self.numbers.as_deref() else { return false };
        Numbers::of(value).is_some_and(|numbers| numbers.iter().any(|number| compare(*number, *input)))
    }

    fn is_between(&self, value: &Value) -> bool {
        if self.low.is_none() && self.high.is_none() {
            return false;
        }
        let is_in =
            |number: f64| self.low.is_none_or(|low| number >= low) && self.high.is_none_or(|high| number <= high);
        Numbers::of(value).is_some_and(|numbers| numbers.iter().any(|number| is_in(*number)))
    }
}

/// C#'s `Equals`, for which NaN is NaN.
fn is_same(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

/// `StringComparison.OrdinalIgnoreCase`: compares character by character in upper case, so that "ß" isn't "SS".
fn eq_ignore_case(a: &str, b: &str) -> bool {
    let fold = |c: char| {
        let mut upper = c.to_uppercase();
        match (upper.next(), upper.next()) {
            // For .NET they aren't forms of I and S
            _ if matches!(c, 'ı' | 'ſ') => c,
            (Some(upper), None) => upper,
            // "ᾳ" is "ᾼ" as one character, but Rust only knows "ΑΙ"
            _ => c.to_lowercase().next().unwrap_or(c),
        }
    };
    a.chars().map(fold).eq(b.chars().map(fold))
}
