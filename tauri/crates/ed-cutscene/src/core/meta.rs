//! What the parameters are called and do, from the program's `Assets/CUTSCENE/MQB Meta.json`.
//!
//! It goes by their names, which are the same in all games, while a type of resources can be another one in another game.
//! Names with a number in them, and such as `beginToneMapBank`, share a pattern.

use std::collections::HashMap;
use std::path::Path;

use fancy_regex::{Captures, Regex, RegexBuilder};
use sb_contract::Result;
use sb_settings::json;
use serde::Deserialize;

#[derive(Debug, Default)]
pub struct Meta {
    /// By the name in lower case.
    fields: HashMap<String, Description>,
    patterns: Vec<(Regex, Description)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Description {
    /// Can be empty.
    pub name: String,
    pub description: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct MetaJson {
    fields: Vec<EntryJson>,
    patterns: Vec<EntryJson>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct EntryJson {
    field: String,
    pattern: String,
    name: String,
    description: String,
}

impl Meta {
    /// Nothing without the file. `on_skip` gets each pattern that isn't a valid regular expression.
    pub fn load(path: &Path, on_skip: impl FnMut(&str)) -> Result<Self> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        Self::parse(&json::decode(&std::fs::read(path)?), on_skip)
    }

    pub fn parse(text: &str, mut on_skip: impl FnMut(&str)) -> Result<Self> {
        let json: Option<MetaJson> = json::from_str(text)?;
        let MetaJson { fields, patterns } = json.unwrap_or_default();
        let mut meta = Self::default();
        for entry in fields.into_iter().filter(|entry| !entry.field.is_empty()) {
            let description = Description { name: entry.name, description: entry.description };
            meta.fields.entry(entry.field.to_ascii_lowercase()).or_insert(description);
        }
        for entry in patterns.into_iter().filter(|entry| !entry.pattern.is_empty()) {
            let description = Description { name: entry.name, description: entry.description };
            match RegexBuilder::new(&entry.pattern).case_insensitive(true).build() {
                Ok(regex) => meta.patterns.push((regex, description)),
                Err(_) => on_skip(&entry.pattern),
            }
        }
        Ok(meta)
    }

    /// Of a parameter, in any case.
    pub fn find(&self, parameter: &str) -> Option<Description> {
        if let Some(known) = self.fields.get(&parameter.to_ascii_lowercase()) {
            return Some(known.clone());
        }
        self.patterns.iter().find_map(|(regex, found)| {
            let captures = regex.captures(parameter).ok()??;
            Some(Description { name: fill(&found.name, &captures), description: fill(&found.description, &captures) })
        })
    }
}

/// Puts the groups of a match in the places of `{1}`, `{2}` and so on.
fn fill(text: &str, captures: &Captures<str>) -> String {
    let mut filled = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        filled.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find('}').unwrap_or(0);
        let group = rest.get(1..end).and_then(|number| number.parse().ok()).filter(|group| *group < captures.len());
        match group {
            Some(group) => {
                filled.push_str(&spaced(captures.get(group).map_or("", |group| group.as_str())));
                rest = &rest[end + 1..];
            }
            None => {
                filled.push('{');
                rest = &rest[1..];
            }
        }
    }
    filled + rest
}

/// `Light Set All` for `LightSetAll`, and `HD Rumble` for `HDRumble`.
fn spaced(words: &str) -> String {
    let letters: Vec<char> = words.chars().collect();
    let mut spaced = String::with_capacity(words.len() + 4);
    for (index, letter) in letters.iter().enumerate() {
        let before = index.checked_sub(1).map(|before| letters[before]);
        let is_word = letter.is_ascii_uppercase()
            && before.is_some_and(|before| {
                let ends_capitals =
                    before.is_ascii_uppercase() && letters.get(index + 1).is_some_and(char::is_ascii_lowercase);
                before.is_ascii_lowercase() || ends_capitals
            });
        if is_word {
            spaced.push(' ');
        }
        spaced.push(*letter);
    }
    spaced
}
