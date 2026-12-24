use std::fmt;
use std::sync::LazyLock;

use fancy_regex::{Captures, Regex};
use sb_contract::Result;
use sb_settings::json;
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, Visitor};

use super::templates::{BehaviorTemplate, TemplateGroup, TemplateNumber};

/// Reads a file as `System.Text.Json` does with the options of the app: with comments, and with commas behind the last element.
pub(super) fn read(text: &str) -> Result<BehaviorTemplate> {
    static COMMENTS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""(?:[^"\\]|\\.)*"|(//[^\r\n]*|/\*[\s\S]*?\*/)"#).expect("a pattern"));
    // Not a comma behind the opening bracket, which is wrong
    static COMMAS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""(?:[^"\\]|\\.)*"|[\[{]\s*,|,(\s*[\]}])|[-+.0-9eE]+"#).expect("a pattern"));
    let text = COMMENTS.replace_all(text, |found: &Captures<str>| match found.get(1) {
        Some(_) => " ".to_owned(),
        None => found[0].to_owned(),
    });
    let text = COMMAS.replace_all(&text, |found: &Captures<str>| match (found.get(1), &found[0]) {
        (Some(end), _) => end.as_str().to_owned(),
        // Serde takes that for a fraction
        (None, "-0") => "0".to_owned(),
        (None, all) => all.to_owned(),
    });
    let template: Option<Object<BehaviorTemplate>> = json::from_str(&text)?;
    // The app says of a null that it has no name
    Ok(template.map_or_else(BehaviorTemplate::default, |template| template.0))
}

/// What a file has an object for. The keys can be in any case, and of those with one name the last one counts.
trait Members: Default {
    /// Reads the value of a key, which is in lower case.
    fn read<'de, A: MapAccess<'de>>(&mut self, key: &str, values: &mut A) -> Result<(), A::Error>;
}

struct Object<T>(T);

impl<'de, T: Members> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_map(Self(T::default()))
    }
}

impl<'de, T: Members> Visitor<'de> for Object<T> {
    type Value = Self;

    fn expecting(&self, to: &mut fmt::Formatter) -> fmt::Result {
        to.write_str("an object")
    }

    fn visit_map<A: MapAccess<'de>>(mut self, mut members: A) -> Result<Self, A::Error> {
        while let Some(key) = members.next_key::<String>()? {
            self.0.read(&key.to_ascii_lowercase(), &mut members)?;
        }
        Ok(self)
    }
}

/// The next value, or another one for a null.
fn or<'de, T: Deserialize<'de>, A: MapAccess<'de>>(null: T, values: &mut A) -> Result<T, A::Error> {
    Ok(values.next_value::<Option<T>>()?.unwrap_or(null))
}

/// The next list, which is empty for a null.
fn list<'de, T: Deserialize<'de>, U, A: MapAccess<'de>>(of: fn(T) -> U, values: &mut A) -> Result<Vec<U>, A::Error> {
    Ok(or(Vec::new(), values)?.into_iter().map(of).collect())
}

impl Members for TemplateNumber {
    fn read<'de, A: MapAccess<'de>>(&mut self, key: &str, values: &mut A) -> Result<(), A::Error> {
        match key {
            "default" => self.default = values.next_value()?,
            "min" => self.min = values.next_value()?,
            "max" => self.max = values.next_value()?,
            "required" => self.required = values.next_value()?,
            _ => drop(values.next_value::<IgnoredAny>()?),
        }
        Ok(())
    }
}

impl Members for TemplateGroup {
    fn read<'de, A: MapAccess<'de>>(&mut self, key: &str, values: &mut A) -> Result<(), A::Error> {
        match key {
            "name" => self.name = or(String::new(), values)?,
            "description" => self.description = or(String::new(), values)?,
            "default" => self.default = values.next_value()?,
            "ids" => self.ids = or(Vec::new(), values)?,
            _ => drop(values.next_value::<IgnoredAny>()?),
        }
        Ok(())
    }
}

impl Members for BehaviorTemplate {
    fn read<'de, A: MapAccess<'de>>(&mut self, key: &str, values: &mut A) -> Result<(), A::Error> {
        let null = Self::default();
        match key {
            "name" => self.name = or(null.name, values)?,
            "description" => self.description = or(null.description, values)?,
            // Not that of a file without one
            "kind" => self.kind = or(String::new(), values)?,
            "file" => self.file = or(null.file, values)?,
            "category" => self.category = or(Object(null.category), values)?.0,
            "notes" => self.notes = or(null.notes, values)?,
            // A null is no type, but the list isn't empty then
            "offsettypes" => self.offset_types = list(Option::unwrap_or_default, values)?,
            "reference" => self.reference = or(Object(null.reference), values)?.0,
            "groups" => self.groups = list(|group: Object<_>| group.0, values)?,
            "statemachine" => self.state_machine = or(null.state_machine, values)?,
            "templatematch" => self.template_match = or(null.template_match, values)?,
            "id" => self.id = or(Object(null.id), values)?.0,
            "count" => self.count = or(Object(null.count), values)?.0,
            "step" => self.step = or(Object(null.step), values)?.0,
            "snippet" => self.snippet = or(null.snippet, values)?,
            _ => drop(values.next_value::<IgnoredAny>()?),
        }
        Ok(())
    }
}
