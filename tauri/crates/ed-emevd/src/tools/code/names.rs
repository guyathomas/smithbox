//! What a script calls the instructions of a game and the values of its lists (`EmevdCodeNames`): `SKIP IF Event Flag` is
//! `SkipIfEventFlag`. A name that two of them would have is given to neither. Any instruction can be written `i2003_66` as well.

use std::collections::HashMap;

use sb_scripts::emevd::{EmevdCatalog, InstrDef};

use crate::emevd_core::Slot;

#[derive(Debug, Default)]
pub struct CodeNames {
    of: HashMap<(i32, i32), String>,
    instructions: HashMap<String, (i32, i32)>,
    lists: HashMap<String, ListNames>,
}

#[derive(Debug, Default)]
struct ListNames {
    of: HashMap<i64, String>,
    values: HashMap<String, i64>,
}

impl CodeNames {
    pub fn new(catalog: &EmevdCatalog) -> Self {
        let mut taken: HashMap<String, Vec<(i32, i32)>> = HashMap::new();
        for def in catalog.classes.values().flat_map(|class| class.instructions.values()) {
            if let Some(name) = def.name.as_deref().and_then(identifier).filter(|name| !is_reserved(name)) {
                taken.entry(name).or_default().push((def.bank, def.id));
            }
        }
        let mut names = Self::default();
        for (name, of) in taken {
            if let [key] = of[..] {
                names.of.insert(key, name.clone());
                names.instructions.insert(name, key);
            }
        }
        for (key, list) in &catalog.enums {
            let found: Vec<_> =
                list.values.keys().filter_map(|value| Some((*value, identifier(list.value_name(*value)?)?))).collect();
            let mut counts: HashMap<&str, usize> = HashMap::new();
            found.iter().for_each(|(_, name)| *counts.entry(name).or_default() += 1);
            let is_own = |name: &str| counts[name] == 1 && !is_reserved(name) && slot(name).is_none();
            let own: Vec<_> = found.iter().filter(|(_, name)| is_own(name)).collect();
            let names_of = ListNames {
                of: own.iter().map(|(value, name)| (*value, name.clone())).collect(),
                values: own.iter().map(|(value, name)| (name.clone(), *value)).collect(),
            };
            names.lists.insert(key.clone(), names_of);
        }
        names
    }

    pub fn name(&self, bank: i32, id: i32) -> String {
        self.own_name(bank, id).map_or_else(|| format!("i{bank}_{id}"), str::to_owned)
    }

    /// `None` when it can only be written by its numbers.
    pub fn own_name(&self, bank: i32, id: i32) -> Option<&str> {
        self.of.get(&(bank, id)).map(String::as_str)
    }

    /// The bank and ID of the instruction with a name, also when no layout has it.
    pub fn instruction(&self, name: &str) -> Option<(i32, i32)> {
        self.instructions.get(name).copied().or_else(|| by_numbers(name))
    }

    pub fn def<'a>(&self, catalog: &'a EmevdCatalog, name: &str) -> Option<&'a InstrDef> {
        let (bank, id) = self.instruction(name)?;
        catalog.find(bank, id)
    }

    pub fn value_name(&self, list: Option<&str>, value: i64) -> Option<&str> {
        self.lists.get(list?)?.of.get(&value).map(String::as_str)
    }

    pub fn value(&self, list: Option<&str>, name: &str) -> Option<i64> {
        self.lists.get(list?)?.values.get(name).copied()
    }

    /// Every name of a value, with its list.
    pub fn values(&self) -> impl Iterator<Item = (&str, &str)> {
        self.lists.iter().flat_map(|(list, names)| names.values.keys().map(move |name| (name.as_str(), list.as_str())))
    }
}

/// The words of the script itself.
fn is_reserved(word: &str) -> bool {
    matches!(word, "event" | "else" | "switch" | "default" | "case" | "pass" | "break" | "layer" | "raw")
        || by_numbers(word).is_some()
}

/// A number of nothing but digits (C# `NumberStyles.None`).
pub(super) fn digits<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.parse().ok().filter(|_| text.bytes().all(|byte| byte.is_ascii_digit()))
}

/// `i2003_66`
fn by_numbers(word: &str) -> Option<(i32, i32)> {
    let (bank, id) = word.strip_prefix('i')?.split_once('_')?;
    Some((digits(bank)?, digits(id)?))
}

/// `X0_4`: 4 bytes of the event's parameters, from the first one on.
pub fn slot(word: &str) -> Option<Slot> {
    let (source, size) = word.strip_prefix('X')?.split_once('_')?;
    Some(Slot { source: digits(source)?, size: digits(size).filter(|size| *size > 0)? })
}

/// The words of a name without what is between them. One in capitals (`SKIP`) is written as a word. `None` when nothing is left that a
/// name can be, or when it has letters beyond ASCII, as one that isn't translated.
fn identifier(text: &str) -> Option<String> {
    if text.chars().any(|letter| !letter.is_ascii() && letter.is_alphabetic()) {
        return None;
    }
    let mut name = String::with_capacity(text.len());
    for word in text.split(|letter: char| !letter.is_ascii_alphanumeric()).filter(|word| !word.is_empty()) {
        let letters = word.bytes().filter(u8::is_ascii_alphabetic).count();
        let is_loud = letters > 1 && !word.bytes().any(|letter| letter.is_ascii_lowercase());
        let (first, rest) = word.split_at(1);
        name += &first.to_ascii_uppercase();
        name += &if is_loud { rest.to_ascii_lowercase() } else { rest.to_owned() };
    }
    Some(name).filter(|name| name.starts_with(|letter: char| letter.is_ascii_alphabetic()))
}
