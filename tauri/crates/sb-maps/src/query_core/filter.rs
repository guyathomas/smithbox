use std::collections::HashSet;
use std::ops::ControlFlow;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::compare::{Comparison, TextTest, ValueTest};
use super::entry::{Category, Entry};
use super::fields::{EntryFields, FieldRef};

/// What a search finds: entries, or fields of entries (`MsbQueryLevel`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryLevel {
    Entry,
    Field,
}

/// What a search asks of the maps, entries and fields it goes through (`IMsbQueryFilter`). [`Query`] and
/// [`MassEditFilter`] make one from the user's inputs.
pub trait QueryFilter: Send + Sync {
    fn level(&self) -> QueryLevel;

    fn match_map(&self, name: &str, alias: &str) -> bool;

    /// Whether an entry can match by what it is, before its fields are looked at.
    fn match_entry(&self, entry: &Entry) -> bool;

    /// Tests on the path and the display name of fields. They are answered once for each distinct field, and not for
    /// each entry, so do here what can be told from the names alone. [`FieldRef::passes`] has the answers.
    fn name_tests(&self) -> Vec<TextTest> {
        Vec::new()
    }

    /// Whether [`match_fields`](Self::match_fields) has anything to ask, as going through the fields takes time.
    fn needs_fields(&self) -> bool {
        false
    }

    /// Whether the matched entries keep all of their fields ([`QueryMatch::fields`](super::QueryMatch::fields)).
    fn keep_fields(&self) -> bool {
        false
    }

    /// For [`QueryLevel::Entry`]: whether the fields of an entry match, and the text to show for it, which can be
    /// empty.
    fn match_fields(&self, _entry: &Entry, _fields: &mut EntryFields) -> Option<String> {
        Some(String::new())
    }

    /// For [`QueryLevel::Field`]: whether a field is a match.
    fn match_field(&self, _entry: &Entry, _field: &FieldRef) -> bool {
        true
    }
}

/// Which of a map's lists to go through (`MsbQueryCategory`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(rename = "MapQueryCategory")]
pub enum QueryCategory {
    #[default]
    All,
    Parts,
    Regions,
    Events,
}

impl QueryCategory {
    pub fn has(self, category: Category) -> bool {
        match self {
            Self::All => true,
            Self::Parts => category == Category::Part,
            Self::Regions => category == Category::Region,
            Self::Events => category == Category::Event,
        }
    }
}

/// The inputs of the map search (`MsbQuery`). With a field or a value it finds the fields that match, and otherwise
/// entries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(rename = "MapQuery")]
pub struct Query {
    pub map: String,
    pub category: QueryCategory,
    /// The kind of entry, such as `Enemy`.
    #[serde(rename = "type")]
    pub kind: String,
    /// The name of the entry, or the alias of its model.
    pub name: String,
    pub field: String,
    pub value: String,
    pub comparison: Comparison,
    /// The other end for [`Comparison::Between`].
    pub value2: String,
    /// Names have to be the same as the input instead of containing it.
    pub exact: bool,
    /// Leaves out the parts that the game doesn't load, such as `DummyEnemy`.
    pub ignore_dummies: bool,
}

impl Query {
    pub fn level(&self) -> QueryLevel {
        if self.field.trim().is_empty() && !self.comparison.has_input(&self.value, &self.value2) {
            QueryLevel::Entry
        } else {
            QueryLevel::Field
        }
    }

    /// Whether anything is asked for. Without it, a search finds every entry.
    pub fn has_any(&self) -> bool {
        let texts = [&self.map, &self.kind, &self.name];
        self.level() == QueryLevel::Field
            || self.category != QueryCategory::All
            || texts.iter().any(|text| !text.trim().is_empty())
    }

    pub fn filter(&self) -> Box<dyn QueryFilter> {
        let has_value = self.comparison.has_input(&self.value, &self.value2);
        Box::new(SearchFilter {
            level: self.level(),
            map: TextTest::new(&self.map, self.exact),
            entry: EntryTest::new(self.category, &self.kind, &self.name, self.exact, self.ignore_dummies),
            field: TextTest::new(&self.field, self.exact),
            value: has_value.then(|| ValueTest::new(self.comparison, &self.value, &self.value2, self.exact)),
        })
    }
}

struct SearchFilter {
    level: QueryLevel,
    map: TextTest,
    entry: EntryTest,
    field: TextTest,
    value: Option<ValueTest>,
}

impl QueryFilter for SearchFilter {
    fn level(&self) -> QueryLevel {
        self.level
    }

    fn match_map(&self, name: &str, alias: &str) -> bool {
        self.map.matches(name, alias)
    }

    fn match_entry(&self, entry: &Entry) -> bool {
        self.entry.matches(entry)
    }

    fn name_tests(&self) -> Vec<TextTest> {
        vec![self.field.clone()]
    }

    fn match_field(&self, _entry: &Entry, field: &FieldRef) -> bool {
        field.passes(0) && self.value.as_ref().is_none_or(|test| test.matches(&field.value()))
    }
}

/// What an entry is asked for by its list, type and name (`MsbQueryMatcher.MatchEntry`).
struct EntryTest {
    category: QueryCategory,
    kind: TextTest,
    name: TextTest,
    ignore_dummies: bool,
}

impl EntryTest {
    fn new(category: QueryCategory, kind: &str, name: &str, exact: bool, ignore_dummies: bool) -> Self {
        Self { category, kind: TextTest::new(kind, exact), name: TextTest::new(name, exact), ignore_dummies }
    }

    fn matches(&self, entry: &Entry) -> bool {
        let is_dummy = || entry.category == Category::Part && entry.type_name.starts_with("Dummy");
        self.category.has(entry.category)
            && !(self.ignore_dummies && is_dummy())
            && self.kind.matches(entry.type_name, "")
            && self.name.matches(entry.name, entry.alias)
    }
}

/// A condition on the fields of an entry: one of those with the name has to compare with the value
/// (`MsbMassEditCondition`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(rename = "MapCondition")]
pub struct Condition {
    pub field: String,
    pub comparison: Comparison,
    pub value: String,
    pub value2: String,
}

impl Condition {
    pub fn is_empty(&self) -> bool {
        [&self.field, &self.value, &self.value2].iter().all(|text| text.trim().is_empty())
    }
}

/// What a mass edit is to find (`MsbMassEditFilter`): entries that meet all conditions. The matches keep their fields
/// for [`plan`](super::plan()).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(rename = "MapMassEditFilter")]
pub struct MassEditFilter {
    pub map: String,
    pub category: QueryCategory,
    /// The kind of entry, such as `Enemy`.
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub conditions: Vec<Condition>,
    pub exact: bool,
    pub ignore_dummies: bool,
}

impl MassEditFilter {
    /// With `only`, no other entries of open maps can match than those with these ids: the selected ones.
    pub fn filter(&self, only: Option<HashSet<u32>>) -> Box<dyn QueryFilter> {
        let value = |condition: &Condition| {
            let Condition { comparison, value, value2, .. } = condition;
            comparison.has_input(value, value2).then(|| ValueTest::new(*comparison, value, value2, self.exact))
        };
        Box::new(FindFilter {
            map: TextTest::new(&self.map, self.exact),
            entry: EntryTest::new(self.category, &self.kind, &self.name, self.exact, self.ignore_dummies),
            fields: self.conditions.iter().map(|condition| TextTest::new(&condition.field, self.exact)).collect(),
            values: self.conditions.iter().map(value).collect(),
            only,
        })
    }
}

struct FindFilter {
    map: TextTest,
    entry: EntryTest,
    /// Of each condition.
    fields: Vec<TextTest>,
    values: Vec<Option<ValueTest>>,
    only: Option<HashSet<u32>>,
}

impl QueryFilter for FindFilter {
    fn level(&self) -> QueryLevel {
        QueryLevel::Entry
    }

    fn match_map(&self, name: &str, alias: &str) -> bool {
        self.map.matches(name, alias)
    }

    fn match_entry(&self, entry: &Entry) -> bool {
        let is_asked = |only: &HashSet<u32>| entry.id.is_some_and(|id| only.contains(&id));
        self.only.as_ref().is_none_or(is_asked) && self.entry.matches(entry)
    }

    fn name_tests(&self) -> Vec<TextTest> {
        self.fields.clone()
    }

    fn needs_fields(&self) -> bool {
        !self.values.is_empty()
    }

    fn keep_fields(&self) -> bool {
        true
    }

    /// Shows the first field that meets each condition.
    fn match_fields(&self, _entry: &Entry, fields: &mut EntryFields) -> Option<String> {
        let mut met: Vec<Option<String>> = vec![None; self.values.len()];
        fields.visit(&mut |field| {
            let mut value = None;
            for (index, (test, met)) in self.values.iter().zip(&mut met).enumerate() {
                if met.is_some() || !field.passes(index) {
                    continue;
                }
                let value = value.get_or_insert_with(|| field.to_owned());
                if test.as_ref().is_none_or(|test| test.matches(&value.value)) {
                    *met = Some(value.label());
                }
            }
            if met.iter().all(Option::is_some) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        Some(met.into_iter().collect::<Option<Vec<_>>>()?.join("  "))
    }
}
