//! What is asked for, and how it is compared (`ModelQuery.cs`, `ModelMassEditFilter.cs`).

use std::collections::HashSet;

use sb_core::matching::{eq_ignore_case, parse_number, TextTest};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::fields::Field;
use super::found::Kind;
use crate::model_core::ModelList;

/// How the input is compared with a value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ModelComparison")]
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

/// A field, and what it has to hold.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(rename = "ModelCondition")]
pub struct Condition {
    /// The path of a field, or part of it. Empty for any field.
    pub field: String,
    pub comparison: Comparison,
    pub value: String,
    pub value2: String,
}

impl Condition {
    /// A range can be given by its upper end alone.
    fn has_value(&self) -> bool {
        !is_blank(&self.value) || (self.comparison == Comparison::Between && !is_blank(&self.value2))
    }

    fn has_any(&self) -> bool {
        self.has_value() || !is_blank(&self.field)
    }
}

fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// Where to look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(rename = "ModelScope")]
pub enum Scope {
    /// Only for Mass Edit. The header is meant when the root of the contents is selected.
    SelectedObjects,
    CurrentModel,
    /// All models in the file of the current one.
    CurrentFile,
    AllModels,
}

/// The inputs of a search.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(rename = "ModelQuery")]
pub struct Query {
    /// The name of a model or its file, or an alias.
    pub model: String,
    /// The name or the kind of an object.
    pub object: String,
    /// A field, a value, or a field with a value.
    pub field: Condition,
    /// Whole texts, and numbers as numbers.
    pub exact: bool,
}

impl Query {
    /// Without any of it the models themselves are found.
    pub fn is_of_objects(&self) -> bool {
        !is_blank(&self.object) || self.field.has_any()
    }

    pub fn has_any(&self) -> bool {
        self.is_of_objects() || !is_blank(&self.model)
    }

    pub(super) fn filter(&self) -> Filter {
        Filter {
            finds_models: !self.is_of_objects(),
            model: TextTest::new(&self.model, self.exact),
            kind: None,
            object: TextTest::new(&self.object, self.exact),
            fields: self
                .field
                .has_any()
                .then(|| FieldTest::new(&self.field, self.exact, self.exact))
                .into_iter()
                .collect(),
            only: None,
        }
    }
}

/// The inputs of Mass Edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ModelMassEditQuery")]
pub struct MassEditQuery {
    pub scope: Scope,
    /// For all models: the only list to look in.
    pub list: Option<ModelList>,
    /// Only for scopes with several models.
    pub model: String,
    /// `None` for any. Then the text can also be the name of a kind.
    pub kind: Option<Kind>,
    pub object: String,
    /// An object has to meet all of them.
    pub conditions: Vec<Condition>,
    pub exact: bool,
}

impl MassEditQuery {
    pub(super) fn filter(&self, only: Option<HashSet<u32>>) -> Filter {
        let model = if self.scope >= Scope::CurrentFile { &*self.model } else { "" };
        let conditions = self.conditions.iter().filter(|condition| condition.has_any());
        Filter {
            finds_models: false,
            model: TextTest::new(model, self.exact),
            kind: self.kind,
            object: TextTest::new(&self.object, self.exact),
            // Whole values are what `Equals` is for
            fields: conditions.map(|condition| FieldTest::new(condition, self.exact, false)).collect(),
            only,
        }
    }
}

/// A query, read once.
pub(super) struct Filter {
    pub finds_models: bool,
    /// For its name, that of its file, and the alias.
    pub model: TextTest,
    kind: Option<Kind>,
    object: TextTest,
    fields: Vec<FieldTest>,
    /// The only objects to look at. The header has the id of its document.
    pub only: Option<HashSet<u32>>,
}

impl Filter {
    /// Whether an object can be it, by what it is. `kind_name` is that in the user's language.
    pub fn matches_object(&self, kind: Kind, kind_name: &str, name: &str) -> bool {
        match self.kind {
            Some(only) => only == kind && self.object.matches(&[name]),
            // A bone is a node, by the name most will look for
            None => self.object.matches(&[kind.name(), kind_name, if kind == Kind::Node { "Bone" } else { "" }, name]),
        }
    }

    /// What of the fields matched, for the list. `None` when one of the tests fails.
    pub fn matching_fields(&self, fields: impl FnOnce() -> Vec<Field>) -> Option<Vec<String>> {
        if self.fields.is_empty() {
            return Some(Vec::new());
        }
        let fields = fields();
        self.fields.iter().map(|test| Some(fields.iter().find(|field| test.matches(field))?.label())).collect()
    }
}

/// A field and a value, which must be in that field.
struct FieldTest {
    field: TextTest,
    value: Option<ValueTest>,
}

impl FieldTest {
    fn new(condition: &Condition, exact: bool, exact_value: bool) -> Self {
        let value = condition.has_value().then(|| ValueTest::new(condition, exact_value));
        Self { field: TextTest::new(&condition.field, exact), value }
    }

    fn matches(&self, field: &Field) -> bool {
        // The last part alone finds `Textures[0].Path` too
        let leaf = field.path.rsplit('.').next().unwrap_or_default();
        self.field.matches(&[&field.path, leaf])
            && self.value.as_ref().is_none_or(|value| value.matches(&field.text, field.name.as_deref()))
    }
}

/// An input for values (`ModelQueryMatcher.Compare`). Numbers are compared as numbers, so that `1` finds 1.0. A vector is a text.
struct ValueTest {
    comparison: Comparison,
    text: TextTest,
    number: Option<f64>,
    low: Option<f64>,
    high: Option<f64>,
}

impl ValueTest {
    fn new(condition: &Condition, exact: bool) -> Self {
        let text = TextTest::new(&condition.value, exact);
        let number = parse_number(text.input());
        let (mut low, mut high) = (number, parse_number(&condition.value2));
        if low > high && high.is_some() {
            (low, high) = (high, low);
        }
        Self { comparison: condition.comparison, text, number, low, high }
    }

    /// `name` is what an enum calls the value.
    fn matches(&self, value: &str, name: Option<&str>) -> bool {
        let number = parse_number(value);
        let numbers = number.zip(self.number);
        let equals = || {
            let is_input = |text: &str| eq_ignore_case(text.trim(), self.text.input());
            numbers.map_or_else(|| is_input(value) || name.is_some_and(is_input), |(value, input)| value == input)
        };
        match (self.comparison, numbers) {
            (Comparison::Contains, Some((value, input))) if self.text.is_exact() => value == input,
            (Comparison::Contains, _) => self.text.matches(&[value, name.unwrap_or_default()]),
            (Comparison::Equals, _) => equals(),
            (Comparison::NotEquals, _) => !equals(),
            (Comparison::Less, Some((value, input))) => value < input,
            (Comparison::LessOrEqual, Some((value, input))) => value <= input,
            (Comparison::Greater, Some((value, input))) => value > input,
            (Comparison::GreaterOrEqual, Some((value, input))) => value >= input,
            (Comparison::Between, _) => {
                let is_in = |number: f64| {
                    self.low.is_none_or(|low| number >= low) && self.high.is_none_or(|high| number <= high)
                };
                (self.low.is_some() || self.high.is_some()) && number.is_some_and(is_in)
            }
            (_, None) => false,
        }
    }
}
