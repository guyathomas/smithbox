use sb_core::filter::{Candidate, Filter};

use super::rows::{value_type_name, Shown};
use crate::edit::PropertySearch;
use crate::material::{is_blank, EntryRef};

/// The search above the properties. `val:` before it looks for values; anything else for the names of fields, and for texts,
/// so that a param, sampler or texture is found by its name or path.
pub struct Search {
    filter: Filter,
    is_for_values: bool,
}

impl Search {
    /// Without a search, or with a blank one, everything is found.
    pub fn new(search: Option<&PropertySearch>) -> Option<Self> {
        let PropertySearch { text, exact } = search.filter(|search| !is_blank(&search.text))?;
        let values = text.strip_prefix("val:");
        Some(Self { filter: Filter::parse(values.unwrap_or(text), *exact), is_for_values: values.is_some() })
    }

    fn matches(&self, text: &str) -> bool {
        self.filter.matches(&Candidate::new(text))
    }

    /// Whether a field is found by itself. `value` is none for a list.
    pub fn finds(&self, name: &str, label: &str, value: Option<&Shown>) -> bool {
        if self.is_for_values {
            return value.is_some_and(|value| self.matches(&value_text(value)));
        }
        let text = match value {
            Some(Shown::Text(text)) => Some(*text),
            _ => None,
        };
        self.matches(name) || self.matches(label) || text.is_some_and(|text| self.matches(text))
    }

    /// Whether something in an entry is found.
    pub fn finds_in(&self, entry: EntryRef) -> bool {
        let is_found = |(name, value): (&str, Option<Shown>)| self.finds(name, name, value.as_ref());
        let floats = match entry {
            EntryRef::Texture(texture) if self.is_for_values => &texture.unk_floats[..],
            _ => &[],
        };
        super::rows::entry_fields(entry).into_iter().any(is_found)
            || floats.iter().any(|value| self.matches(&sb_params::format_f32(*value)))
    }
}

/// As C# prints it. The type of a param has its name here.
fn value_text(value: &Shown) -> String {
    match value {
        Shown::Text(text) => (*text).to_owned(),
        Shown::Key(key, ..) => key.to_string(),
        Shown::Type(ty) => ty.name().to_owned(),
        Shown::Vector(x, y) => format!("<{}, {}>", sb_params::format_f32(*x), sb_params::format_f32(*y)),
        Shown::Value(value) => match value_type_name(value) {
            // Only a single one; a list of floats has none
            "Boolean" => value.signature(),
            _ => value.text(),
        },
    }
}
