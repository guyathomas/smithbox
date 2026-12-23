use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_io::encoding::to_lower_invariant;
use sb_maps::read::MapEntry;
use sb_msb::ParamId;

use super::reference_fields::Scope;
use crate::session::OpenMap;

/// What references can mean: the parts, regions and events by their names. `K` is what the entries are known by, such
/// as the id of an object.
#[derive(Debug)]
pub(crate) struct Targets<K>(HashMap<Name, Vec<Target<K>>>);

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
        map.derived(|map| Self::new(map.entries().map(|(id, _, entry)| (id, entry))))
    }
}

impl<K: Copy + PartialEq> Targets<K> {
    /// The entries come in the order of their lists.
    pub fn new<'a>(entries: impl Iterator<Item = (K, &'a dyn MapEntry)>) -> Self {
        let mut targets: HashMap<_, Vec<_>> = HashMap::new();
        for (key, entry) in entries {
            let target = Target { key, name: entry.name().to_owned(), kind: entry.kind().name };
            targets.entry((entry.param(), to_lower_invariant(entry.name()))).or_default().push(target);
        }
        Self(targets)
    }

    /// What a reference means when the map is saved: the first entry with the name, or else the first whose name only
    /// differs by case, or else the one with the number, as in `path {2}`. When the kind that is meant has none, any
    /// other event of that name, as the C# takes it for the target.
    pub fn find(&self, scope: &Scope, text: &str) -> Option<K> {
        let group = self.group(scope.list, text);
        let is_meant = |entry: &&Target<K>| scope.kind.as_deref().is_none_or(|kind| entry.kind == kind);
        let like = || group.iter().filter(is_meant);
        let numbered = || {
            let (name, number) = split_number(text)?;
            let group = self.group(scope.list, name).iter();
            group.filter(is_meant).filter(|entry| entry.name == name).nth(number)
        };
        let any = || group.iter().find(|entry| entry.name == text);
        let found = like().find(|entry| entry.name == text).or_else(|| like().next()).or_else(numbered).or_else(any);
        found.map(|entry| entry.key)
    }

    /// What a reference to an entry with this name has to say. `None` when nothing would mean it.
    pub fn text_for(&self, scope: &Scope, key: K, name: &str) -> Option<String> {
        let is_meant = |entry: &&Target<K>| scope.kind.as_deref().is_none_or(|kind| entry.kind == kind);
        let mut same = self.group(scope.list, name).iter().filter(is_meant).filter(|entry| entry.name == name);
        let text = match same.position(|entry| entry.key == key) {
            Some(earlier) if earlier > 0 => format!("{name} {{{}}}", earlier + 1),
            _ => name.to_owned(),
        };
        (self.find(scope, &text) == Some(key)).then_some(text)
    }

    fn group(&self, list: ParamId, name: &str) -> &[Target<K>] {
        self.0.get(&(list, to_lower_invariant(name))).map_or(&[], Vec::as_slice)
    }

    /// The names that don't mean the same in `after`, but for those of which no entry is there any more.
    pub fn changed_in(&self, after: &Self, is_there: impl Fn(K) -> bool) -> ChangedNames {
        let is_changed = |(name, group): &(&Name, &Vec<Target<K>>)| {
            after.0.get(*name).is_none_or(|now| now != *group) && group.iter().any(|entry| is_there(entry.key))
        };
        ChangedNames(self.0.iter().filter(is_changed).map(|(name, _)| name.clone()).collect())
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
