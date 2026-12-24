use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_io::encoding::to_lower_invariant;
use sb_maps::read::{MapEntry, MapFile};
use sb_msb::ParamId;

use super::reference_fields::Scope;
use crate::session::OpenMap;

/// What references can mean: the parts, regions and events by their names, each group in the order they are written: by
/// kind first. The rules are those of `sb_msb`, which looks the names up when the map is saved. `K` is what the entries
/// are known by, such as the id of an object.
#[derive(Debug)]
pub(crate) struct Targets<K> {
    groups: HashMap<Name, Vec<Target<K>>>,
    rules: Rules,
}

/// How a game understands names that several entries have.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rules {
    /// Events can share a name, and have a number in references then. Other lists have no name twice, unless the user
    /// makes one, and only the first can be meant.
    has_numbers: bool,
    /// Dark Souls II: only the exact name counts, and means the last with it.
    means_last: bool,
}

impl Rules {
    pub fn of(file: &MapFile) -> Self {
        use MapFile::{BB, DES, DS1, DS2, DS3, SDT};
        Self {
            has_numbers: matches!(file, DES(_) | DS1(_) | BB(_) | DS3(_) | SDT(_)),
            means_last: matches!(file, DS2(_)),
        }
    }

    /// For entries that aren't in a map, where the game isn't known.
    pub const LOOSE: Self = Self { has_numbers: true, means_last: false };
}

/// The list of an entry, and its name in lower case.
type Name = (ParamId, String);

#[derive(Debug, PartialEq)]
struct Target<K> {
    key: K,
    name: String,
    kind: &'static str,
}

impl Targets<u32> {
    /// They are kept until the map changes.
    pub fn of(map: &OpenMap) -> Arc<Self> {
        map.derived(|map| Self::new(Rules::of(map.rest()), map.entries().map(|(id, _, entry)| (id, entry))))
    }
}

impl<K: Copy + PartialEq> Targets<K> {
    /// The entries come in the order of their lists.
    pub fn new<'a>(rules: Rules, entries: impl Iterator<Item = (K, &'a dyn MapEntry)>) -> Self {
        let mut entries: Vec<_> = entries.collect();
        entries.sort_by_key(|(_, entry)| entry.kind_index());
        let mut groups: HashMap<_, Vec<_>> = HashMap::new();
        for (key, entry) in entries {
            let target = Target { key, name: entry.name().to_owned(), kind: entry.kind().name };
            groups.entry((entry.param(), to_lower_invariant(entry.name()))).or_default().push(target);
        }
        Self { groups, rules }
    }

    /// What a reference means when the map is saved: the first entry with the name, or else the first whose name only
    /// differs by case, or else the one with the number, as in `path {2}`. When the kind that is meant has none, any
    /// other event of that name, as the C# takes it for the target. Such a map can't be saved.
    pub fn find(&self, scope: &Scope, text: &str) -> Option<K> {
        let any = || self.group(scope.list, text).iter().find(|entry| entry.name == text);
        self.find_saved(scope, text).or_else(any).map(|entry| entry.key)
    }

    /// Whether a save finds something for the reference. The map can't be saved otherwise.
    pub fn can_save(&self, scope: &Scope, text: &str) -> bool {
        self.find_saved(scope, text).is_some()
    }

    fn find_saved(&self, scope: &Scope, text: &str) -> Option<&Target<K>> {
        let group = self.group(scope.list, text);
        let is_meant = |entry: &&Target<K>| scope.kind.as_deref().is_none_or(|kind| entry.kind == kind);
        let like = || group.iter().filter(is_meant);
        let numbered = || {
            let has_numbers = self.rules.has_numbers && scope.list == ParamId::Events;
            let (name, number) = split_number(text).filter(|_| has_numbers)?;
            let group = self.group(scope.list, name).iter();
            group.filter(is_meant).filter(|entry| entry.name == name).nth(number)
        };
        if self.rules.means_last {
            like().rfind(|entry| entry.name == text)
        } else {
            like().find(|entry| entry.name == text).or_else(|| like().next()).or_else(numbered)
        }
    }

    /// What a reference to an entry with this name has to say. `None` when nothing would mean it.
    pub fn text_for(&self, scope: &Scope, key: K, name: &str) -> Option<String> {
        let finds = |text: &str| self.find(scope, text) == Some(key);
        if !name.is_empty() && finds(name) {
            return Some(name.to_owned());
        }
        let is_meant = |entry: &&Target<K>| scope.kind.as_deref().is_none_or(|kind| entry.kind == kind);
        let mut same = self.group(scope.list, name).iter().filter(is_meant).filter(|entry| entry.name == name);
        let earlier = same.position(|entry| entry.key == key)?;
        Some(format!("{name} {{{}}}", earlier + 1)).filter(|numbered| finds(numbered))
    }

    /// Whether an entry with this name is of the kind that is meant, so that a reference to it only lacks a text.
    pub fn is_meant(&self, scope: &Scope, key: K, name: &str) -> bool {
        let entry = self.group(scope.list, name).iter().find(|entry| entry.key == key);
        entry.is_some_and(|entry| scope.kind.as_deref().is_none_or(|kind| entry.kind == kind))
    }

    fn group(&self, list: ParamId, name: &str) -> &[Target<K>] {
        self.groups.get(&(list, to_lower_invariant(name))).map_or(&[], Vec::as_slice)
    }

    /// The names that don't mean the same in `after`, but for those of which no entry is there any more.
    pub fn changed_in(&self, after: &Self, is_there: impl Fn(K) -> bool) -> ChangedNames {
        let is_changed = |(name, group): &(&Name, &Vec<Target<K>>)| {
            after.groups.get(*name).is_none_or(|now| now != *group) && group.iter().any(|entry| is_there(entry.key))
        };
        let changed = self.groups.iter().filter(is_changed).map(|(name, _)| name);
        // An entry that is really called `path {2}` comes before the second `path`
        let new = after.groups.keys().filter(|name| !self.groups.contains_key(*name));
        ChangedNames(changed.chain(new).cloned().collect())
    }
}

/// `path {2}` is the second `path`, which is at 1.
fn split_number(text: &str) -> Option<(&str, usize)> {
    let (name, number) = text.strip_suffix('}')?.rsplit_once(" {")?;
    Some((name, number.parse::<usize>().ok()?.checked_sub(1)?))
}

pub(crate) struct ChangedNames(HashSet<Name>);

impl ChangedNames {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether a reference can mean something else now.
    pub fn concern(&self, scope: &Scope, text: &str) -> bool {
        let has = |name: &str| self.0.contains(&(scope.list, to_lower_invariant(name)));
        has(text) || split_number(text).is_some_and(|(name, _)| has(name))
    }
}
