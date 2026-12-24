//! What is asked for, and how it is compared (`GparamQuery.cs`, `GparamMassEditFilter.cs`).

use std::collections::HashSet;

use sb_core::matching::{contains_ignore_case, eq_ignore_case, is_same, parse_number, parse_numbers};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// How the input is compared with a value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "GparamComparison")]
pub enum Comparison {
    #[default]
    Contains,
    Equals,
    NotEquals,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    /// With `value2` as the other end. Either can be left out, and they can be given either way round.
    Between,
}

/// The part of a value's row that is compared.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "GparamRowPart")]
pub enum RowPart {
    #[default]
    Value,
    #[serde(rename = "ID")]
    Id,
    TimeOfDay,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(rename = "GparamCondition")]
pub struct Condition {
    pub part: RowPart,
    pub comparison: Comparison,
    pub value: String,
    pub value2: String,
}

impl Condition {
    /// A range can be given by its upper end alone.
    fn has_value(&self) -> bool {
        !is_blank(&self.value) || (self.comparison == Comparison::Between && !is_blank(&self.value2))
    }
}

fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// What is found. The levels above only narrow it down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[ts(rename = "GparamLevel")]
pub enum Level {
    File,
    Group,
    Field,
    Value,
}

/// The inputs of a search. The deepest one that is given decides what is found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(rename = "GparamQuery")]
pub struct Query {
    /// Only for a search in all files.
    pub file: String,
    pub group: String,
    pub field: String,
    pub value: Condition,
    /// Whole texts, and numbers as numbers.
    pub exact: bool,
}

impl Query {
    pub fn level(&self) -> Level {
        if self.value.has_value() {
            Level::Value
        } else if !is_blank(&self.field) {
            Level::Field
        } else if !is_blank(&self.group) {
            Level::Group
        } else {
            Level::File
        }
    }

    pub fn has_any(&self) -> bool {
        self.level() > Level::File || !is_blank(&self.file)
    }

    pub(super) fn filter(&self) -> Filter {
        Filter {
            level: self.level(),
            file: TextTest::new(&self.file, self.exact),
            group: TextTest::new(&self.group, self.exact),
            field: TextTest::new(&self.field, self.exact),
            values: self.value.has_value().then(|| ValueTest::new(&self.value, self.exact)).into_iter().collect(),
            rows: None,
        }
    }
}

/// What the view shows of what is searched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(rename = "GparamScope")]
pub enum Scope {
    SelectedValues,
    SelectedField,
    SelectedGroup,
    SelectedFile,
    AllFiles,
}

/// What Mass Edit acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "GparamMassEditTarget")]
pub enum Target {
    Values,
    Fields,
    Groups,
}

impl Target {
    /// Groups can't be found in a field.
    pub fn is_in(self, scope: Scope) -> bool {
        match self {
            Self::Values => true,
            Self::Fields => scope >= Scope::SelectedGroup,
            Self::Groups => scope >= Scope::SelectedFile,
        }
    }
}

/// The inputs of Mass Edit. What the scope already says is left out: the page doesn't show those inputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "GparamMassEditQuery")]
pub struct MassEditQuery {
    pub target: Target,
    pub scope: Scope,
    pub file: String,
    pub group: String,
    pub field: String,
    /// Only for values, which have to meet all of them.
    pub conditions: Vec<Condition>,
    pub exact: bool,
}

impl MassEditQuery {
    pub(super) fn filter(&self, rows: Option<HashSet<u32>>) -> Filter {
        let text = |input: &str, is_asked: bool| TextTest::new(if is_asked { input } else { "" }, self.exact);
        let is_of_values = self.target == Target::Values;
        let conditions = self.conditions.iter().filter(|condition| is_of_values && condition.has_value());
        Filter {
            level: match self.target {
                Target::Values => Level::Value,
                Target::Fields => Level::Field,
                Target::Groups => Level::Group,
            },
            file: text(&self.file, self.scope == Scope::AllFiles),
            group: text(&self.group, self.scope >= Scope::SelectedFile),
            field: text(&self.field, self.scope >= Scope::SelectedGroup && self.target != Target::Groups),
            values: conditions.map(|condition| ValueTest::new(condition, self.exact)).collect(),
            rows,
        }
    }
}

/// A query, read once.
pub(super) struct Filter {
    pub level: Level,
    pub file: TextTest,
    pub group: TextTest,
    pub field: TextTest,
    pub values: Vec<ValueTest>,
    /// The only rows to look at.
    pub rows: Option<HashSet<u32>>,
}

/// An input for text (`GparamQueryMatcher.MatchText`). An empty one matches everything.
pub(super) struct TextTest {
    input: String,
    exact: bool,
}

impl TextTest {
    pub fn new(input: &str, exact: bool) -> Self {
        Self { input: input.trim().to_owned(), exact }
    }

    /// Whether one of the texts matches.
    pub fn matches(&self, texts: &[&str]) -> bool {
        let is_match = |text: &&str| {
            if self.exact {
                eq_ignore_case(text.trim(), &self.input)
            } else {
                contains_ignore_case(text, &self.input)
            }
        };
        self.input.is_empty() || texts.iter().filter(|text| !text.is_empty()).any(is_match)
    }
}

/// An input for values (`GparamQueryMatcher.Compare`).
///
/// Text is matched as text, and numbers as numbers, so that `1` finds 1.0. A vector or colour is a list of numbers: it equals an
/// input with as many numbers when they are all the same, and otherwise it matches one number when any of its parts does.
pub(super) struct ValueTest {
    pub part: RowPart,
    comparison: Comparison,
    text: TextTest,
    numbers: Option<Vec<f64>>,
    low: Option<f64>,
    high: Option<f64>,
}

impl ValueTest {
    pub fn new(condition: &Condition, exact: bool) -> Self {
        let text = TextTest::new(&condition.value, exact);
        let (mut low, mut high) = (parse_number(&text.input), parse_number(&condition.value2));
        if low > high && high.is_some() {
            (low, high) = (high, low);
        }
        let numbers = parse_numbers(&text.input);
        Self { part: condition.part, comparison: condition.comparison, text, numbers, low, high }
    }

    /// `option` is the name that the value has in the enum of its field.
    pub fn matches(&self, value: &str, option: Option<&str>) -> bool {
        let numbers = parse_numbers(value);
        let equals = || {
            let (input, numbers) = (self.numbers.as_deref()?, numbers.as_deref()?);
            Some(if input.len() == numbers.len() {
                input.iter().zip(numbers).all(|(a, b)| is_same(*a, *b))
            } else {
                matches!(input, [input] if numbers.iter().any(|number| is_same(*number, *input)))
            })
        };
        let is_text = || {
            let is_input = |text: &str| eq_ignore_case(text.trim(), &self.text.input);
            is_input(value) || option.is_some_and(is_input)
        };
        let any = |compare: fn(f64, f64) -> bool| match (self.numbers.as_deref(), numbers.as_deref()) {
            (Some([input]), Some(numbers)) => numbers.iter().any(|number| compare(*number, *input)),
            _ => false,
        };
        match self.comparison {
            Comparison::Contains => self
                .text
                .exact
                .then(equals)
                .flatten()
                .unwrap_or_else(|| self.text.matches(&[value, option.unwrap_or_default()])),
            Comparison::Equals => equals().unwrap_or_else(is_text),
            Comparison::NotEquals => !equals().unwrap_or_else(is_text),
            Comparison::Less => any(|a, b| a < b),
            Comparison::LessOrEqual => any(|a, b| a <= b),
            Comparison::Greater => any(|a, b| a > b),
            Comparison::GreaterOrEqual => any(|a, b| a >= b),
            Comparison::Between => {
                let is_in = |number: &f64| {
                    self.low.is_none_or(|low| *number >= low) && self.high.is_none_or(|high| *number <= high)
                };
                let has_end = self.low.is_some() || self.high.is_some();
                has_end && numbers.is_some_and(|numbers| numbers.iter().any(is_in))
            }
        }
    }
}
