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
    tell_apart: bool,
    by_kind: HashMap<&'static str, Vec<usize>>,
}

impl NameList {
    pub fn new(entries: Vec<(String, &'static str)>) -> Self {
        Self { entries, tell_apart: false, by_kind: HashMap::new() }
    }

    /// For a param with duplicate names. References to one kind then say which entry they mean, as in `a {2}`, unless it
    /// is the first with the name. C# always refers to the first, and not at all to one without a name.
    pub fn tell_apart(&mut self) {
        self.tell_apart = true;
    }

    /// The name an index stands for, or the index among entries of one kind.
    pub fn find(&mut self, kind: Option<&'static str>, index: i32) -> Result<Option<String>> {
        if index == -1 {
            return Ok(None);
        }
        let index =
            usize::try_from(index).map_err(|_| Error::invalid_data(format!("{index} is not the index of an entry")))?;
        // An index past the end is as good as none
        let Some(kind) = kind else { return Ok(self.entries.get(index).map(|(name, _)| name.clone())) };
        let entries = &self.entries;
        let of_kind = self.by_kind.entry(kind).or_insert_with(|| {
            entries.iter().enumerate().filter(|(_, (_, k))| *k == kind).map(|(index, _)| index).collect()
        });
        let Some(name) = of_kind.get(index).map(|&index| &entries[index].0) else { return Ok(None) };
        if self.tell_apart {
            let earlier = of_kind[..index].iter().filter(|&&other| entries[other].0 == *name).count();
            if earlier > 0 || name.is_empty() {
                let numbered = format!("{name} {{{}}}", earlier + 1);
                let lower = to_lower_invariant(&numbered);
                // Not if an entry really has that name
                if !of_kind.iter().any(|&other| to_lower_invariant(&entries[other].0) == lower) {
                    return Ok(Some(numbered));
                }
            }
        }
        Ok(Some(name.clone()))
    }
}

/// Finds the index of a name while writing.
#[derive(Debug, Default)]
pub(crate) struct NameIndex<'a> {
    entries: Vec<(&'a str, &'static str)>,
    told_apart: bool,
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
    /// The last entry with the exact name.
    Last,
}

impl<'a> NameIndex<'a> {
    pub fn new(entries: Vec<(&'a str, &'static str)>) -> Self {
        Self { entries, told_apart: false, all: None, by_kind: HashMap::new() }
    }

    /// References can have the numbers that `NameList::tell_apart` gives.
    pub fn tell_apart(&mut self) {
        self.told_apart = true;
    }

    pub fn find(&mut self, kind: Option<&'static str>, name: &str, rule: Rule) -> Option<i32> {
        let entries = &self.entries;
        let lookup = match kind {
            None => self.all.get_or_insert_with(|| Lookup::new(entries.iter().map(|(name, _)| *name), rule)),
            Some(kind) => self.by_kind.entry(kind).or_insert_with(|| {
                Lookup::new(entries.iter().filter(|(_, k)| *k == kind).map(|(name, _)| *name), rule)
            }),
        };
        lookup.find(name, rule).or_else(|| if self.told_apart { lookup.find_numbered(name) } else { None })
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

    /// The entry that a name such as `a {2}` means, if several are called `a`.
    fn find_numbered(&self, name: &str) -> Option<i32> {
        let (name, number) = name.strip_suffix('}')?.rsplit_once(" {")?;
        let number: usize = number.parse().ok()?;
        let mut same = self.names.iter().enumerate().filter(|(_, other)| **other == name);
        same.nth(number.checked_sub(1)?).map(|(index, _)| index as i32)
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
    fn tells_duplicates_apart() {
        let entries = ["a", "", "b", "a", "a", "a {2}", "", "A"].map(|name| (name, "X"));
        let mut list = NameList::new(entries.map(|(name, kind)| (name.to_string(), kind)).into());
        let names = |list: &mut NameList| (0..8).map(|i| list.find(Some("X"), i).unwrap().unwrap()).collect::<Vec<_>>();
        assert_eq!(names(&mut list), entries.map(|(name, _)| name));
        list.tell_apart();
        let names = names(&mut list);
        // The second "a" has to stay as in C#, because of the one that is really called "a {2}"
        assert_eq!(names, ["a", " {1}", "b", "a", "a {3}", "a {2}", " {2}", "A"]);
        let mut index = NameIndex::new(entries.into());
        index.tell_apart();
        let found = names.iter().map(|name| index.find(Some("X"), name, Rule::Exact).unwrap());
        assert_eq!(found.collect::<Vec<_>>(), [0, 1, 2, 0, 4, 5, 6, 7]);
    }

    #[test]
    fn looks_names_up() {
        let mut index = NameIndex::new(vec![("a", "X"), ("A", "Y"), ("b", "Y"), ("A", "X")]);
        assert_eq!(index.find(None, "A", Rule::Exact), Some(1));
        assert_eq!(index.find(None, "B", Rule::Exact), Some(2));
        assert_eq!(index.find(None, "c", Rule::Exact), None);
        assert_eq!(index.find(Some("Y"), "b", Rule::Exact), Some(1));
        index.tell_apart();
        assert_eq!(index.find(Some("Y"), "A {1}", Rule::Exact), Some(0));
        assert_eq!(index.find(Some("Y"), "A {2}", Rule::Exact), None);
        let mut last = NameIndex::new(vec![("a", ""), ("a", "")]);
        assert_eq!((last.find(None, "a", Rule::Last), last.find(None, "A", Rule::Last)), (Some(1), None));
    }
}
