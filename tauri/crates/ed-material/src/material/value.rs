use sb_assets::{matbin, mtd};
use sb_params::{format_f32, parse_integer};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::MaterialSource;

/// The type of a param, by the names C# has for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum ValueType {
    /// Only an MTD can have it, and then the param has no value.
    None,
    Bool,
    Int,
    Int2,
    Float,
    Float2,
    Float3,
    Float4,
    /// Only for a MATBIN.
    Float5,
}

/// The value of a param of either kind of material. The number of components decides between `Int` and `Int2`, and between
/// the types of floats.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    None,
    Bool(bool),
    Ints(Vec<i32>),
    Floats(Vec<f32>),
}

/// Every type with its number in the C# enums.
const MTD_TYPES: [(ValueType, i64); 8] = [
    (ValueType::None, 0),
    (ValueType::Bool, 1),
    (ValueType::Int, 2),
    (ValueType::Int2, 3),
    (ValueType::Float, 4),
    (ValueType::Float2, 5),
    (ValueType::Float3, 6),
    (ValueType::Float4, 7),
];
const MATBIN_TYPES: [(ValueType, i64); 9] = [
    (ValueType::Bool, 0),
    (ValueType::Int, 4),
    (ValueType::Int2, 5),
    (ValueType::Float, 8),
    (ValueType::Float2, 9),
    (ValueType::Float3, 10),
    (ValueType::Float4, 11),
    (ValueType::Float5, 12),
    (ValueType::None, 999),
];

impl ValueType {
    fn numbered(source: MaterialSource) -> &'static [(Self, i64)] {
        match source {
            MaterialSource::Mtd => &MTD_TYPES,
            MaterialSource::Matbin => &MATBIN_TYPES,
        }
    }

    /// The types that a param of such a material can be given. An MTD can only come with `None`.
    pub fn choices(source: MaterialSource) -> impl Iterator<Item = Self> {
        Self::numbered(source).iter().map(|(ty, _)| *ty).filter(|ty| *ty != Self::None)
    }

    /// `Enum.TryParse` without regard to case: a name or a number. `None` counts as wrong here, as everywhere it is
    /// called in C#.
    pub fn parse(text: &str, source: MaterialSource) -> Option<Self> {
        let text = text.trim();
        let number = parse_integer::<i64>(text).ok();
        let found = Self::numbered(source)
            .iter()
            .find(|(ty, value)| ty.name().eq_ignore_ascii_case(text) || Some(*value) == number);
        found.map(|(ty, _)| *ty).filter(|ty| *ty != Self::None)
    }

    /// Its number in the enum of C#.
    pub fn number(self, source: MaterialSource) -> i64 {
        Self::numbered(source).iter().find(|(ty, _)| *ty == self).map_or(0, |(_, number)| *number)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Bool => "Bool",
            Self::Int => "Int",
            Self::Int2 => "Int2",
            Self::Float => "Float",
            Self::Float2 => "Float2",
            Self::Float3 => "Float3",
            Self::Float4 => "Float4",
            Self::Float5 => "Float5",
        }
    }

    /// What a param gets with a new type.
    pub fn default_value(self) -> Value {
        match self {
            Self::None => Value::None,
            Self::Bool => Value::Bool(false),
            Self::Int => Value::Ints(vec![0]),
            Self::Int2 => Value::Ints(vec![0; 2]),
            Self::Float => Value::Floats(vec![0.0]),
            Self::Float2 => Value::Floats(vec![0.0; 2]),
            Self::Float3 => Value::Floats(vec![0.0; 3]),
            Self::Float4 => Value::Floats(vec![0.0; 4]),
            Self::Float5 => Value::Floats(vec![0.0; 5]),
        }
    }
}

impl Value {
    /// `None` for a number of components that no type has.
    pub fn value_type(&self) -> Option<ValueType> {
        Some(match self {
            Self::None => ValueType::None,
            Self::Bool(_) => ValueType::Bool,
            Self::Ints(values) => match values.len() {
                1 => ValueType::Int,
                2 => ValueType::Int2,
                _ => return None,
            },
            Self::Floats(values) => match values.len() {
                1 => ValueType::Float,
                2 => ValueType::Float2,
                3 => ValueType::Float3,
                4 => ValueType::Float4,
                5 => ValueType::Float5,
                _ => return None,
            },
        })
    }

    /// The same value, NaN included. Unlike `==` it tells 0 from -0, which are two values in a file.
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Floats(a), Self::Floats(b)) => same_floats(a, b),
            _ => self == other,
        }
    }

    fn list<T>(values: &[T], separator: &str, text: impl Fn(&T) -> String) -> String {
        values.iter().map(text).collect::<Vec<_>>().join(separator)
    }

    /// As text for people, and for a search: `0.5, 1` and `true` (`MaterialQueryMatcher.ValueText`).
    pub fn text(&self) -> String {
        match self {
            Self::None => String::new(),
            Self::Bool(value) => value.to_string(),
            Self::Ints(values) => Self::list(values, ", ", i32::to_string),
            Self::Floats(values) => Self::list(values, ", ", |value| format_f32(*value)),
        }
    }

    /// As text for a comparison: `0.5,1` and `True` (`MaterialEntries.ValueText`).
    pub fn signature(&self) -> String {
        match self {
            Self::Bool(true) => "True".into(),
            Self::Bool(false) => "False".into(),
            Self::None | Self::Ints(_) | Self::Floats(_) => self.text().replace(", ", ","),
        }
    }
}

/// Whether two lists hold the same numbers, NaN included, and 0 told from -0.
pub(super) fn same_floats(a: &[f32], b: &[f32]) -> bool {
    let same = |(a, b): (&f32, &f32)| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan();
    a.len() == b.len() && a.iter().zip(b).all(same)
}

impl From<&mtd::ParamValue> for Value {
    fn from(value: &mtd::ParamValue) -> Self {
        match value {
            mtd::ParamValue::None => Self::None,
            mtd::ParamValue::Bool(value) => Self::Bool(*value),
            mtd::ParamValue::Int(value) => Self::Ints(vec![*value]),
            mtd::ParamValue::Int2(values) => Self::Ints(values.to_vec()),
            mtd::ParamValue::Float(value) => Self::Floats(vec![*value]),
            mtd::ParamValue::Float2(values) => Self::Floats(values.to_vec()),
            mtd::ParamValue::Float3(values) => Self::Floats(values.to_vec()),
            mtd::ParamValue::Float4(values) => Self::Floats(values.to_vec()),
        }
    }
}

impl From<&matbin::ParamValue> for Value {
    fn from(value: &matbin::ParamValue) -> Self {
        match value {
            matbin::ParamValue::Bool(value) => Self::Bool(*value),
            matbin::ParamValue::Int(value) => Self::Ints(vec![*value]),
            matbin::ParamValue::Int2(values) => Self::Ints(values.to_vec()),
            matbin::ParamValue::Float(value) => Self::Floats(vec![*value]),
            matbin::ParamValue::Float2(values) => Self::Floats(values.to_vec()),
            matbin::ParamValue::Float3(values) => Self::Floats(values.to_vec()),
            matbin::ParamValue::Float4(values) => Self::Floats(values.to_vec()),
            matbin::ParamValue::Float5(values) => Self::Floats(values.to_vec()),
        }
    }
}

/// Fails for a type that an MTD can't have.
impl TryFrom<&Value> for mtd::ParamValue {
    type Error = ();

    fn try_from(value: &Value) -> Result<Self, ()> {
        Ok(match value {
            Value::None => Self::None,
            Value::Bool(value) => Self::Bool(*value),
            Value::Ints(values) => match values[..] {
                [value] => Self::Int(value),
                [a, b] => Self::Int2([a, b]),
                _ => return Err(()),
            },
            Value::Floats(values) => match values[..] {
                [value] => Self::Float(value),
                [a, b] => Self::Float2([a, b]),
                [a, b, c] => Self::Float3([a, b, c]),
                [a, b, c, d] => Self::Float4([a, b, c, d]),
                _ => return Err(()),
            },
        })
    }
}

/// Fails for a type that a MATBIN can't have.
impl TryFrom<&Value> for matbin::ParamValue {
    type Error = ();

    fn try_from(value: &Value) -> Result<Self, ()> {
        Ok(match value {
            Value::None => return Err(()),
            Value::Bool(value) => Self::Bool(*value),
            Value::Ints(values) => match values[..] {
                [value] => Self::Int(value),
                [a, b] => Self::Int2([a, b]),
                _ => return Err(()),
            },
            Value::Floats(values) => match values[..] {
                [value] => Self::Float(value),
                [a, b] => Self::Float2([a, b]),
                [a, b, c] => Self::Float3([a, b, c]),
                [a, b, c, d] => Self::Float4([a, b, c, d]),
                [a, b, c, d, e] => Self::Float5([a, b, c, d, e]),
                _ => return Err(()),
            },
        })
    }
}
