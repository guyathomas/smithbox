//! Entry names. A file may have blank and duplicate names, and refers to entries by index; in memory names are unique
//! and refer to entries themselves.

use sb_io::{encoding::to_lower_invariant, Error, Result};
use std::collections::HashMap;

/// The lists of a file that something can refer to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParamId {
    Models,
    Events,
    Regions,
    Routes,
    Layers,
    Parts,
    PartsPoses,
    BoneNames,
    MapStudioTree,
}

impl ParamId {
    pub(crate) const COUNT: usize = Self::MapStudioTree as usize + 1;
}

/// Makes names unique by adding ` {2}` to a second one, ` {3}` to a third and so on, and ` {1}` to the first blank one.
/// Goes over the list again if that made new duplicates.
pub fn disambiguate(names: &mut [String]) {
    loop {
        let mut counts = HashMap::from([(String::new(), 0)]);
        let mut ambiguous = false;
        for name in names.iter_mut() {
            if let Some(count) = counts.get_mut(name.as_str()) {
                *count += 1;
                name.push_str(&format!(" {{{count}}}"));
                ambiguous = true;
            } else {
                counts.insert(name.clone(), 1);
            }
        }
        if !ambiguous {
            return;
        }
    }
}

/// The name as it is in the file: without any ` {2}`, wherever in the name it is, whoever added it.
pub fn reambiguate(name: &str) -> String {
    let mut result = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(start) = rest.find(" {") {
        let after = &rest[start + 2..];
        let digits = after.find(|c: char| !is_digit(c)).unwrap_or(after.len());
        if digits > 0 && after[digits..].starts_with('}') {
            result.push_str(&rest[..start]);
            rest = &after[digits + 1..];
        } else {
            result.push_str(&rest[..start + 1]);
            rest = &rest[start + 1..];
        }
    }
    result + rest
}

/// .NET's `\d`: every decimal digit of the basic plane. Each script has its ten in a row, of which these are the first.
fn is_digit(c: char) -> bool {
    const ZEROES: [u32; 37] = [
        0x30, 0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xDE6, 0xE50, 0xED0,
        0xF20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620,
        0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10,
    ];
    ZEROES.iter().any(|&zero| (zero..zero + 10).contains(&(c as u32)))
}

/// The names of a param while reading, in the order of the file.
#[derive(Debug, Default)]
pub(crate) struct NameList {
    entries: Vec<(String, &'static str)>,
    by_kind: HashMap<&'static str, Vec<usize>>,
}

impl NameList {
    pub fn new(entries: Vec<(String, &'static str)>) -> Self {
        Self { entries, by_kind: HashMap::new() }
    }

    /// The name an index stands for, or the index among entries of one kind.
    pub fn find(&mut self, kind: Option<&'static str>, index: i32) -> Result<Option<String>> {
        if index == -1 {
            return Ok(None);
        }
        let index =
            usize::try_from(index).map_err(|_| Error::invalid_data(format!("{index} is not the index of an entry")))?;
        let index = match kind {
            None => Some(index),
            Some(kind) => {
                let entries = &self.entries;
                let of_kind = self.by_kind.entry(kind).or_insert_with(|| {
                    entries.iter().enumerate().filter(|(_, (_, k))| *k == kind).map(|(index, _)| index).collect()
                });
                of_kind.get(index).copied()
            }
        };
        // An index past the end is as good as none
        Ok(index.and_then(|index| self.entries.get(index)).map(|(name, _)| name.clone()))
    }
}

/// Finds the index of a name while writing.
#[derive(Debug, Default)]
pub(crate) struct NameIndex<'a> {
    entries: Vec<(&'a str, &'static str)>,
    all: Option<Lookup<'a>>,
    by_kind: HashMap<&'static str, Lookup<'a>>,
}

#[derive(Debug, Default)]
struct Lookup<'a> {
    names: Vec<&'a str>,
    exact: HashMap<&'a str, i32>,
    lower: Option<HashMap<String, i32>>,
}

/// How to look a name up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rule {
    /// The first entry with the name, or else the first whose name only differs by case.
    Exact,
    /// The first entry whose name is the same but for case, even if a later one has the exact name.
    AnyCase,
    /// The last entry with the exact name.
    Last,
}

impl<'a> NameIndex<'a> {
    pub fn new(entries: Vec<(&'a str, &'static str)>) -> Self {
        Self { entries, all: None, by_kind: HashMap::new() }
    }

    pub fn find(&mut self, kind: Option<&'static str>, name: &str, rule: Rule) -> Option<i32> {
        let entries = &self.entries;
        let lookup = match kind {
            None => self.all.get_or_insert_with(|| Lookup::new(entries.iter().map(|(name, _)| *name), rule)),
            Some(kind) => self.by_kind.entry(kind).or_insert_with(|| {
                Lookup::new(entries.iter().filter(|(_, k)| *k == kind).map(|(name, _)| *name), rule)
            }),
        };
        lookup.find(name, rule)
    }
}

impl<'a> Lookup<'a> {
    fn new(names: impl Iterator<Item = &'a str>, rule: Rule) -> Self {
        let names: Vec<_> = names.collect();
        let mut exact = HashMap::with_capacity(names.len());
        for (index, name) in names.iter().enumerate() {
            if rule == Rule::Last {
                exact.insert(*name, index as i32);
            } else {
                exact.entry(*name).or_insert(index as i32);
            }
        }
        Self { names, exact, lower: None }
    }

    fn find(&mut self, name: &str, rule: Rule) -> Option<i32> {
        let exact = self.exact.get(name).copied();
        if rule == Rule::Last || (rule == Rule::Exact && exact.is_some()) {
            return exact;
        }
        let names = &self.names;
        let lower = self.lower.get_or_insert_with(|| {
            let mut lower = HashMap::with_capacity(names.len());
            for (index, name) in names.iter().enumerate() {
                lower.entry(to_lower_invariant(name)).or_insert(index as i32);
            }
            lower
        });
        lower.get(&to_lower_invariant(name)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_names_unique() {
        let run = |names: &[&str]| {
            let mut names: Vec<_> = names.iter().map(|name| name.to_string()).collect();
            disambiguate(&mut names);
            names
        };
        assert_eq!(run(&["a", "a", "b", "a"]), ["a", "a {2}", "b", "a {3}"]);
        assert_eq!(run(&["", ""]), [" {1}", " {2}"]);
        assert_eq!(run(&["a", "a {2}", "a"]), ["a", "a {2}", "a {2} {2}"]);
    }

    #[test]
    fn restores_names() {
        for (name, expected) in [
            ("a {2}", "a"),
            (" {1}", ""),
            ("a {2} {2}", "a"),
            ("a {2}b {x} {3", "ab {x} {3"),
            ("a{2}", "a{2}"),
            ("  {1}", " "),
            (" { {12}", " {"),
            ("x {٣}", "x"),
            ("a {}", "a {}"),
        ] {
            assert_eq!(reambiguate(name), expected, "{name}");
        }
    }

    #[test]
    fn looks_names_up() {
        let mut index = NameIndex::new(vec![("a", "X"), ("A", "Y"), ("b", "Y"), ("A", "X")]);
        assert_eq!(index.find(None, "A", Rule::Exact), Some(1));
        assert_eq!(index.find(None, "B", Rule::Exact), Some(2));
        assert_eq!(index.find(None, "c", Rule::Exact), None);
        assert_eq!(index.find(Some("Y"), "b", Rule::Exact), Some(1));
        assert_eq!(index.find(Some("X"), "A", Rule::AnyCase), Some(0));
        let mut last = NameIndex::new(vec![("a", ""), ("a", "")]);
        assert_eq!((last.find(None, "a", Rule::Last), last.find(None, "A", Rule::Last)), (Some(1), None));
    }
}
