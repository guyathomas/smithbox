use std::collections::{HashMap, HashSet};

use parking_lot::Mutex;
use sb_contract::{Project, VanillaStatus};
use sb_fields::{FieldPath, FieldType, Object, Step, TypeRef, Value};
use sb_io::encoding::to_lower_invariant;
use sb_maps::query_core::{enum_name, parse_number, value_text};
use serde::Serialize;
use ts_rs::TS;

use super::vanilla::vanilla_status;
use crate::entities::{own_field, Places};
use crate::session::{EntityData, EntityKind, OpenMap};

/// The search over the objects of a map (`MapContentTreeSearch`), parsed once.
///
/// `|` stands between searches of which one has to match, and `+` or `;` between terms that all have to. A term is a name
/// or alias, also as `name:`, or `type:Enemy`, `prop:EntityID > 0`, `modified` or `added`. `!` before it turns it round.
#[derive(Debug)]
pub struct MapSearch {
    groups: Vec<Vec<Term>>,
    is_blank: bool,
    is_exact: bool,
}

#[derive(Debug)]
struct Term {
    is_negated: bool,
    test: Test,
}

#[derive(Debug)]
enum Test {
    Status(VanillaStatus),
    Type(String),
    Name(String),
    Property(PropertyTest),
    /// `prop:` without all of what it needs, which nothing matches.
    Incomplete(String),
}

/// Why a term can't match anything, for a warning beside the search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub enum SearchProblem {
    /// This `prop:` has no name, comparator or value.
    Incomplete(String),
    /// Nothing in the map has a property of this name.
    NoProperty(String),
    /// `<` and the like need a number, or three for a position.
    NotANumber { value: String, comparator: String },
}

impl MapSearch {
    /// `is_exact` is for names, aliases and types.
    pub fn new(text: &str, is_exact: bool) -> Self {
        let terms = |group: &str| {
            let terms = group.split(['+', ';']).map(str::trim).filter(|term| !term.is_empty());
            terms.map(Term::parse).collect::<Vec<_>>()
        };
        let groups = text.split('|').map(terms).filter(|group| !group.is_empty()).collect();
        Self { groups, is_blank: text.trim().is_empty(), is_exact }
    }

    fn terms(&self) -> impl Iterator<Item = &Term> {
        self.groups.iter().flatten()
    }

    /// Whether it asks how objects compare with the game's, which has to be [read](super::read_vanilla) first.
    pub fn needs_vanilla(&self) -> bool {
        self.terms().any(|term| matches!(term.test, Test::Status(_)))
    }

    /// The objects that match, in the order of the map. All for an empty search.
    pub fn find(&self, project: &Project, map: &OpenMap) -> Vec<u32> {
        let objects = map.objects().iter().copied();
        if self.is_blank {
            return objects.collect();
        }
        let of = Searched { project, map, places: Places::of(project, map) };
        let matches = |term: &Term, object| term.matches(&of, object, self.is_exact) != term.is_negated;
        objects
            .filter(|object| self.groups.iter().any(|group| group.iter().all(|term| matches(term, *object))))
            .collect()
    }

    /// Why terms can't match anything in this map.
    pub fn problems(&self, project: &Project, map: &OpenMap) -> Vec<SearchProblem> {
        let mut problems = Vec::new();
        let places = Places::of(project, map);
        for term in self.terms() {
            let test = match &term.test {
                Test::Incomplete(text) => {
                    problems.push(SearchProblem::Incomplete(text.clone()));
                    continue;
                }
                Test::Property(test) => test,
                _ => continue,
            };
            let mut seen = HashSet::new();
            let has_property = |object: &u32| match map.fields(*object) {
                Some(fields) => {
                    let ty = fields.object_type();
                    seen.insert(ty.name.to_string()) && test.path_in(&ty).is_some()
                }
                None => test.row_value(&places, map, *object).is_some(),
            };
            if !map.objects().iter().any(has_property) {
                problems.push(SearchProblem::NoProperty(test.name.clone()));
            }
            if test.comparator.is_order() && test.number.is_none() && test.numbers.is_none() {
                let comparator = test.comparator.text().to_owned();
                problems.push(SearchProblem::NotANumber { value: test.value.clone(), comparator });
            }
        }
        problems
    }
}

struct Searched<'a> {
    project: &'a Project,
    map: &'a OpenMap,
    places: Places<'a>,
}

impl Term {
    fn parse(term: &str) -> Self {
        // A lone ! is text
        let negated = term.strip_prefix('!').filter(|rest| !rest.is_empty()).map(str::trim);
        let text = negated.unwrap_or(term);
        let lower = to_lower_invariant(text);
        let test = if lower == "modified" {
            Test::Status(VanillaStatus::Modified)
        } else if lower == "added" {
            Test::Status(VanillaStatus::Added)
        } else if lower.starts_with("prop:") {
            PropertyTest::parse(&text["prop:".len()..])
                .map_or_else(|| Test::Incomplete(text.to_owned()), Test::Property)
        } else if let Some(name) = lower.strip_prefix("type:") {
            Test::Type(name.trim().to_owned())
        } else {
            Test::Name(lower.strip_prefix("name:").unwrap_or(&lower).trim().to_owned())
        };
        Self { is_negated: negated.is_some(), test }
    }

    fn matches(&self, of: &Searched, object: u32, is_exact: bool) -> bool {
        let is_text = |text: &str, wanted: &str| {
            let text = to_lower_invariant(text.trim());
            !text.is_empty() && if is_exact { text == wanted } else { text.contains(wanted) }
        };
        match &self.test {
            Test::Status(status) => vanilla_status(of.project, of.map, object) == *status,
            Test::Type(wanted) => {
                let kind = of.map.entity(object).map(|entity| format!("{:?}", entity.kind()));
                let names = [kind, of.map.type_name(object)];
                wanted.is_empty() || names.into_iter().flatten().any(|name| is_text(&name, wanted))
            }
            Test::Name(wanted) => {
                is_text(&listed_name(of, object), wanted)
                    || of.places.alias(of.project, object).is_some_and(|alias| is_text(&alias, wanted))
            }
            Test::Property(test) => test.matches(of, object),
            Test::Incomplete(_) => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Comparator {
    Equal,
    NotEqual,
    Less,
    Greater,
    LessOrEqual,
    GreaterOrEqual,
}

impl Comparator {
    /// The longer ones first, so that `>=` isn't `>`.
    const ALL: [Self; 6] =
        [Self::GreaterOrEqual, Self::LessOrEqual, Self::NotEqual, Self::Equal, Self::Less, Self::Greater];

    fn text(self) -> &'static str {
        match self {
            Self::Equal => "=",
            Self::NotEqual => "!=",
            Self::Less => "<",
            Self::Greater => ">",
            Self::LessOrEqual => "<=",
            Self::GreaterOrEqual => ">=",
        }
    }

    fn is_order(self) -> bool {
        !matches!(self, Self::Equal | Self::NotEqual)
    }

    fn compares(self, value: f64, with: f64) -> bool {
        match self {
            Self::Equal => value == with,
            Self::NotEqual => value != with,
            Self::Less => value < with,
            Self::Greater => value > with,
            Self::LessOrEqual => value <= with,
            Self::GreaterOrEqual => value >= with,
        }
    }
}

/// `EntityGroupIDs[1] >= 1000`
#[derive(Debug)]
struct PropertyTest {
    /// Can have a way: `EntityData.EntityID`.
    name: String,
    /// The one item of a list that counts.
    slot: Option<usize>,
    comparator: Comparator,
    value: String,
    /// The value as a number. For the order it can have a comma for the point.
    number: Option<f64>,
    /// `x,y,z`
    numbers: Option<[f64; 3]>,
    /// Where the field is, by type.
    paths: Mutex<HashMap<String, Option<FieldPath>>>,
}

impl PropertyTest {
    /// What stands after `prop:`. `None` if a part of it is missing.
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let end = text.find(|c: char| c.is_whitespace() || "=<>!".contains(c)).filter(|end| *end > 0)?;
        let (name, rest) = text.split_at(end);
        let rest = rest.trim_start();
        let (comparator, value) = Comparator::ALL.into_iter().find_map(|comparator| {
            let value = rest.strip_prefix(comparator.text())?.trim();
            (!value.is_empty()).then_some((comparator, value))
        })?;
        let (name, slot) = split_slot(name);
        let number =
            plain_number(value).or_else(|| plain_number(&value.replace(',', ".")).filter(|_| comparator.is_order()));
        let numbers: Option<Vec<_>> = value.split(',').map(plain_number).collect();
        let numbers = numbers.and_then(|numbers| numbers.try_into().ok());
        let paths = Mutex::default();
        Some(Self { name, slot, comparator, value: value.to_owned(), number, numbers, paths })
    }

    /// Where a type has the property: itself first, and then the nearest of what is inside it. With points in it the way
    /// is followed as it is written. Neither looks into lists.
    fn path_in(&self, ty: &TypeRef) -> Option<FieldPath> {
        let mut paths = self.paths.lock();
        if let Some(known) = paths.get(ty.name.as_ref()) {
            return known.clone();
        }
        let path = if self.name.contains('.') { self.written_path(ty) } else { ty.find(&self.name) };
        paths.insert(ty.name.to_string(), path.clone());
        path
    }

    fn written_path(&self, ty: &TypeRef) -> Option<FieldPath> {
        let mut path = FieldPath::default();
        let mut inside = Some(ty.clone());
        for name in self.name.split('.') {
            let ty = inside.take()?;
            let field = &ty.fields[own_field(&ty, name)?];
            path = path.child(Step::Field(field.name.to_string()));
            if let FieldType::Object(ty) = field.ty.required() {
                inside = Some(ty.clone());
            }
        }
        Some(path)
    }

    /// Dark Souls II: the column of a row.
    fn row_value(&self, places: &Places, map: &OpenMap, object: u32) -> Option<Value> {
        matches!(map.entity(object).ok()?.data(), EntityData::Rows { .. })
            .then(|| places.property(object, &self.name))?
    }

    fn matches(&self, of: &Searched, object: u32) -> bool {
        let value = match of.map.fields(object) {
            Some(fields) => self.path_in(&fields.object_type()).and_then(|path| path.get(fields as &dyn Object).ok()),
            None => self.row_value(&of.places, of.map, object),
        };
        let value = match (self.slot, value) {
            (Some(slot), value) => value.and_then(|value| value.item(slot)),
            (None, value) => value,
        };
        let Some(value) = value.filter(|value| *value != Value::Null) else { return false };
        let Some(count) = value.len() else { return self.is_match(&value) };
        // Any item counts, but none may be equal for !=
        let mut items = (0..count).filter_map(|index| value.item(index)).filter(|item| *item != Value::Null);
        match self.comparator {
            Comparator::NotEqual => items.all(|item| self.is_match(&item)),
            _ => items.any(|item| self.is_match(&item)),
        }
    }

    fn is_match(&self, value: &Value) -> bool {
        match (self.comparator, value) {
            (Comparator::Equal, value) => self.is_equal(value),
            (Comparator::NotEqual, value) => !self.is_equal(value),
            // Each of the three
            (comparator, Value::Vector3(v)) => self.numbers.is_some_and(|[x, y, z]| {
                [(v.x, x), (v.y, y), (v.z, z)].iter().all(|(value, with)| comparator.compares((*value).into(), *with))
            }),
            (comparator, value) => {
                self.number.zip(number_of(value)).is_some_and(|(with, value)| comparator.compares(value, with))
            }
        }
    }

    /// On or off is also 1 or 0, and an enum its name or number. Any other text is compared ignoring case.
    fn is_equal(&self, value: &Value) -> bool {
        let is_text = |text: &str| to_lower_invariant(text) == to_lower_invariant(&self.value);
        match value {
            Value::Bool(value) => match self.value.as_str() {
                "1" => *value,
                "0" => !value,
                text => text.parse() == Ok(*value) || is_text(if *value { "true" } else { "false" }),
            },
            Value::Enum(value) => {
                is_text(&enum_name(value)) || self.value.parse::<i64>().is_ok_and(|number| number == value.value)
            }
            // A decimal such as 0.1 is another number with fewer digits
            Value::F32(value) => self.number.is_some_and(|with| f64::from(*value) == with || *value == with as f32),
            Value::Vector3(v) => {
                let own = [v.x, v.y, v.z];
                let numbers = self.numbers.map(|numbers| numbers.map(|number| number as f32));
                numbers.map_or_else(|| is_text(&format!("<{}>", value_text(value))), |numbers| numbers == own)
            }
            value => match number_of(value) {
                Some(own) => self.number == Some(own),
                None => is_text(&value_text(value)),
            },
        }
    }
}

/// `EntityGroupIDs[1]` is `EntityGroupIDs` and 1. What isn't a number stands for the first item.
fn split_slot(name: &str) -> (String, Option<usize>) {
    let inside = || {
        let (before, rest) = name.split_once('[')?;
        let (slot, after) = rest.split_once(']')?;
        // No list has an item before the first
        let slot = slot.trim().parse::<i64>().unwrap_or(0);
        Some((format!("{before}{after}"), Some(usize::try_from(slot).unwrap_or(usize::MAX))))
    };
    inside().unwrap_or_else(|| (name.to_owned(), None))
}

/// `true` isn't one.
fn plain_number(text: &str) -> Option<f64> {
    parse_number(text).filter(|_| !text.trim().to_ascii_lowercase().ends_with('e'))
}

fn number_of(value: &Value) -> Option<f64> {
    match value {
        Value::F32(value) => Some(f64::from(*value)),
        Value::F64(value) => Some(*value),
        Value::Bool(_) | Value::Enum(_) => None,
        value => value.as_integer().map(|value| value as f64),
    }
}

/// The name in the file. An entry of a light atlas is called as its part.
fn listed_name(of: &Searched, object: u32) -> String {
    let is_atlas = of.map.entity(object).is_ok_and(|entity| entity.kind() == EntityKind::LightAtlas);
    match of.places.property(object, "PartName").filter(|_| is_atlas) {
        Some(Value::String(name)) => name,
        _ => of.places.name(object).into_owned(),
    }
}
