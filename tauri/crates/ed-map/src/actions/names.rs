use std::collections::{HashMap, HashSet};

use sb_fields::Value;
use sb_io::encoding::to_lower_invariant;
use sb_maps::read::MapFile;

use crate::session::{EntityKind, OpenMap};

/// The longest number at the end of a name that is counted up. A longer one is part of the name.
const MAX_DIGITS: usize = 9;

/// Names that are taken, to find free ones for others (`MsbNaming.MakeUnique`).
///
/// A reference means one list, so a name only has to be unique among the parts, the regions or the events.
#[derive(Debug, Clone, Default)]
pub struct UsedNames {
    names: HashSet<String>,
    /// For each text before a number, with the count of its digits: a number that is taken, and one after it that may
    /// be free. Without it, a thousand copies of an object would look at each other's names again and again.
    next: HashMap<(String, usize), HashMap<u32, u32>>,
}

impl UsedNames {
    /// The names of all objects of a map, as a copy gets one that nothing in it has.
    pub fn of_map(map: &OpenMap) -> Self {
        map.objects().iter().map(|id| map.name_of(*id).into_owned()).collect()
    }

    /// The names in a list of a map, without those of some objects.
    pub fn of_kind(map: &OpenMap, kind: EntityKind, except: &HashSet<u32>) -> Self {
        let others = map.of_kind(kind).filter(|(id, _)| !except.contains(id));
        others.map(|(id, _)| map.name_of(id).into_owned()).collect()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    /// The name itself when it is free, or else the next free one: `c1000_9000` goes on with `c1000_9001`, and a name
    /// without a number with `name_0001`. It is taken then. An object without a name stays so.
    pub fn unique(&mut self, name: &str) -> String {
        if name.is_empty() || self.names.insert(name.to_owned()) {
            return name.to_owned();
        }
        self.next_free(name)
    }

    /// The same for a copy: a name without a number gets one even if it is free.
    pub fn for_copy(&mut self, name: &str) -> String {
        if name.is_empty() {
            return String::new();
        }
        self.next_free(name)
    }

    fn next_free(&mut self, name: &str) -> String {
        match split_digits(name) {
            Some((base, digits, number)) => self.count_up(base, digits, number),
            None => self.count_up(&format!("{name}_"), 4, 1),
        }
    }

    fn count_up(&mut self, base: &str, digits: usize, first: u32) -> String {
        let next = self.next.entry((base.to_owned(), digits)).or_default();
        let mut number = first;
        let mut passed = Vec::new();
        let name = loop {
            if let Some(later) = next.get(&number) {
                passed.push(number);
                number = *later;
                continue;
            }
            let name = format!("{base}{number:0digits$}");
            if self.names.insert(name.clone()) {
                break name;
            }
            passed.push(number);
            number += 1;
        };
        // The number itself was just taken
        for passed in passed.into_iter().chain([number]) {
            next.insert(passed, number + 1);
        }
        name
    }
}

impl Extend<String> for UsedNames {
    fn extend<I: IntoIterator<Item = String>>(&mut self, names: I) {
        self.names.extend(names);
    }
}

impl FromIterator<String> for UsedNames {
    fn from_iter<I: IntoIterator<Item = String>>(names: I) -> Self {
        Self { names: names.into_iter().collect(), next: HashMap::new() }
    }
}

/// The number at the end of `name_0012`, with the text before it and the count of its digits.
fn split_digits(name: &str) -> Option<(&str, usize, u32)> {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = name.get(base.len()..)?;
    let is_counted = base.ends_with('_') && (1..=MAX_DIGITS).contains(&digits.len());
    Some((base, digits.len(), digits.parse().ok().filter(|_| is_counted)?))
}

/// The model of a part. `None` without one, and for what is no part.
pub(super) fn model_of(map: &OpenMap, object: u32) -> Option<String> {
    if map.entity(object).ok()?.kind() != EntityKind::Part {
        return None;
    }
    match map.value(object, "ModelName").ok()? {
        Value::String(model) if !model.is_empty() => Some(model),
        _ => None,
    }
}

/// The other objects that have a name already, in the list of an object. None for an empty name.
pub fn name_clashes(map: &OpenMap, object: u32, name: &str) -> Vec<u32> {
    let Some(kind) = map.entity(object).ok().map(|entity| entity.kind()).filter(|_| !name.is_empty()) else {
        return Vec::new();
    };
    let others = map.of_kind(kind).filter(|(id, _)| *id != object && map.name_of(*id) == name);
    others.map(|(id, _)| id).collect()
}

/// Names for parts after their models, and the number that the game wants with them (`InstanceIdTracker`).
#[derive(Debug, Clone)]
pub struct PartNumbers {
    rule: Rule,
    /// By model in lower case.
    instance_ids: HashMap<String, HashSet<i64>>,
    type_indices: HashSet<i64>,
    /// Those before are taken, in names or as an instance ID.
    next: HashMap<String, i64>,
    next_type_index: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// Elden Ring and Nightreign: the number in the name is the instance ID. Those from 9000 are for added parts.
    InstanceId,
    /// Armored Core VI: a free type index comes with the name.
    TypeIndex,
    OnlyName,
}

/// A name with what goes into the part beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartNumber {
    pub name: String,
    /// `InstanceID` or `TypeIndex`.
    pub field: Option<(&'static str, i64)>,
}

impl PartNumbers {
    /// Those that the parts of a map have, without some that get new ones.
    pub fn of(map: &OpenMap, except: &HashSet<u32>) -> Self {
        let rule = match map.rest().as_ref() {
            MapFile::ER(_) | MapFile::NR(_) => Rule::InstanceId,
            MapFile::AC6(_) => Rule::TypeIndex,
            _ => Rule::OnlyName,
        };
        let mut instance_ids: HashMap<_, HashSet<_>> = HashMap::new();
        let mut type_indices = HashSet::new();
        for (id, _) in map.of_kind(EntityKind::Part).filter(|(id, _)| !except.contains(id)) {
            let number =
                |field| map.value(id, field).ok().and_then(|value| value.as_integer()).map(|value| value as i64);
            match rule {
                Rule::InstanceId => {
                    let model = map.value(id, "ModelName").ok();
                    let model = to_lower_invariant(model.as_ref().and_then(|model| model.as_str()).unwrap_or_default());
                    instance_ids.entry(model).or_default().extend(number("InstanceID"));
                }
                Rule::TypeIndex => type_indices.extend(number("TypeIndex")),
                Rule::OnlyName => break,
            }
        }
        Self { rule, instance_ids, type_indices, next: HashMap::new(), next_type_index: 0 }
    }

    /// The next free name, `AEG099_060_9000`. It is taken then, as is its number.
    pub fn reserve(&mut self, model: &str, names: &mut UsedNames) -> PartNumber {
        let used = self.instance_ids.entry(to_lower_invariant(model)).or_default();
        let first = if self.rule == Rule::InstanceId { 9000 } else { 0 };
        let number = self.next.entry(model.to_owned()).or_insert(first);
        let name = loop {
            let name = format!("{model}_{number:04}");
            if !used.contains(number) && !names.contains(&name) {
                break name;
            }
            *number += 1;
        };
        names.extend([name.clone()]);
        let field = match self.rule {
            Rule::InstanceId => {
                used.insert(*number);
                Some(("InstanceID", *number))
            }
            Rule::TypeIndex => {
                while !self.type_indices.insert(self.next_type_index) {
                    self.next_type_index += 1;
                }
                Some(("TypeIndex", self.next_type_index))
            }
            Rule::OnlyName => None,
        };
        PartNumber { name, field }
    }
}
