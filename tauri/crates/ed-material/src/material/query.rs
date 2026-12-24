use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::checks::is_blank;
use super::{find_name, same_name, EntryRef, Material, Value};

/// How a value is compared with the one that is searched.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Comparison {
    /// As text.
    #[default]
    Contains,
    /// This and the next ones: as numbers, and one component is enough.
    Equals,
    LessThan,
    GreaterThan,
}

/// A search for materials (`MaterialQuery.cs`). All texts that aren't blank must be found, without regard to case.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct MaterialQuery {
    /// In the short name.
    pub material: String,
    /// In the path of the shader.
    pub shader: String,
    /// In the name of a param, or the type of a sampler or texture.
    pub entry: String,
    /// In the value of that param.
    pub value: String,
    /// In the path of that sampler or texture.
    pub path: String,
    pub comparison: Comparison,
    /// The texts have to be equal.
    pub exact: bool,
}

impl MaterialQuery {
    /// Whether it looks for entries. If not, the materials are what it finds.
    pub fn matches_entries(&self) -> bool {
        ![&self.entry, &self.value, &self.path].into_iter().all(|text| is_blank(text))
    }

    /// Whether it looks for anything.
    pub fn has_any(&self) -> bool {
        self.matches_entries() || !is_blank(&self.material) || !is_blank(&self.shader)
    }

    pub fn matches_material(&self, short_name: &str, material: &Material) -> bool {
        self.matches_text(&self.material, short_name) && self.matches_text(&self.shader, material.shader_path())
    }

    /// A value finds only params, and a path only samplers and textures.
    pub fn matches_entry(&self, entry: EntryRef) -> bool {
        self.matches_text(&self.entry, entry.name())
            && (is_blank(&self.value) || entry.value().is_some_and(|value| self.matches_value(&value)))
            && (is_blank(&self.path) || entry.path().is_some_and(|path| self.matches_text(&self.path, path)))
    }

    pub fn matches_value(&self, value: &Value) -> bool {
        let wanted = parse_number(&self.value);
        let numbers = value.numbers();
        let any =
            |compare: fn(&f64, &f64) -> bool| wanted.is_some_and(|wanted| numbers.iter().any(|n| compare(n, &wanted)));
        match self.comparison {
            Comparison::Contains => match (wanted, &numbers[..]) {
                // So that 1 finds 1.0
                (Some(wanted), [number]) if self.exact => *number == wanted,
                _ => *value != Value::None && self.matches_text(&self.value, &value.text()),
            },
            Comparison::Equals => any(f64::eq),
            Comparison::LessThan => any(f64::lt),
            Comparison::GreaterThan => any(f64::gt),
        }
    }

    fn matches_text(&self, wanted: &str, text: &str) -> bool {
        let wanted = wanted.trim();
        if wanted.is_empty() {
            true
        } else if self.exact {
            same_name(text.trim(), wanted)
        } else {
            find_name(text, wanted).is_some()
        }
    }
}

/// `double.TryParse` with `NumberStyles.Float`: no separators between thousands.
fn parse_number(text: &str) -> Option<f64> {
    let text = text.trim();
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let is_number = unsigned.starts_with(|c: char| c == '.' || c.is_ascii_digit());
    let is_name = ["infinity", "nan"].iter().any(|name| unsigned.eq_ignore_ascii_case(name));
    text.parse().ok().filter(|_| is_number || is_name)
}

/// What is done to the values that a search found (`MaterialValueEdit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ValueOperation {
    Set,
    Add,
    Multiply,
}

impl Value {
    /// Its components. A bool is 0 or 1.
    fn numbers(&self) -> Vec<f64> {
        match self {
            Self::None => Vec::new(),
            Self::Bool(value) => vec![f64::from(*value)],
            Self::Ints(values) => values.iter().map(|value| f64::from(*value)).collect(),
            Self::Floats(values) => values.iter().map(|value| f64::from(*value)).collect(),
        }
    }

    /// The value after an operation, of the same type. `input` is one number for all components or one for each, in the
    /// form of [`Value::text`]. `None` when it doesn't fit; a bool can only be set.
    pub fn apply(&self, operation: ValueOperation, input: &str) -> Option<Self> {
        if let Self::Bool(_) = self {
            let input = input.trim();
            let value = match operation {
                ValueOperation::Set if input == "1" || input.eq_ignore_ascii_case("true") => true,
                ValueOperation::Set if input == "0" || input.eq_ignore_ascii_case("false") => false,
                _ => return None,
            };
            return Some(Self::Bool(value));
        }

        let parts = input.split([',', ' ', ';']).filter(|part| !part.is_empty());
        let operands = parts.map(parse_number).collect::<Option<Vec<_>>>()?;
        let old = self.numbers();
        if old.is_empty() || operands.is_empty() || operands.len() != 1 && operands.len() != old.len() {
            return None;
        }
        let new = old.iter().zip(operands.iter().cycle()).map(|(old, operand)| match operation {
            ValueOperation::Set => *operand,
            ValueOperation::Add => old + operand,
            ValueOperation::Multiply => old * operand,
        });
        Some(match self {
            Self::Ints(_) => Self::Ints(new.map(|value| value.round_ties_even() as i32).collect()),
            _ => Self::Floats(new.map(|value| value as f32).collect()),
        })
    }
}

/// A path with every occurrence of a text replaced, in any case. `None` when it isn't there.
pub fn replace_in_path(path: &str, find: &str, replace: &str) -> Option<String> {
    let mut result = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(found) = find_name(rest, find) {
        result.push_str(&rest[..found.start]);
        result.push_str(replace);
        rest = &rest[found.end..];
    }
    (rest.len() < path.len()).then(|| result + rest)
}
