use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use sb_contract::{DocId, Result};
use sb_fields::{FieldPath, FieldType, Items, Node, Object, Step, TypeRef, Value};
use sb_io::encoding::to_lower_invariant;
use sb_maps::read::MapEntry;

use super::step::Change;
use crate::session::{EntityKind, MapSession, OpenMap};

/// How deep a type can have others inside it.
const MAX_DEPTH: usize = 4;

/// A name that an object holds and that means another object of its map (`ReferenceSlot`).
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    /// The object that has the field.
    pub referrer: u32,
    /// The field, or the item of a list: `PartNames[2]`.
    pub path: FieldPath,
    /// What it holds: the name of the target, or for events that share one, a name with a number.
    pub text: String,
    pub target: u32,
}

/// The references of a map that mean one of these objects, but not those that an object has to itself.
pub fn references_to(map: &OpenMap, targets: &[u32]) -> Vec<Reference> {
    let targets: HashSet<_> = targets.iter().copied().collect();
    let mut found = references_among(map, &Names::of(map), map.objects());
    found.retain(|reference| targets.contains(&reference.target) && reference.target != reference.referrer);
    found
}

/// The references that these objects have to others of their map.
pub fn references_from(map: &OpenMap, referrers: &[u32]) -> Vec<Reference> {
    let mut found = references_among(map, &Names::of(map), referrers);
    found.retain(|reference| reference.target != reference.referrer);
    found
}

/// Every reference of these objects that means something.
pub(super) fn references_among(map: &OpenMap, names: &Names<u32>, referrers: &[u32]) -> Vec<Reference> {
    let (mut fields, mut found) = (ReferenceFields::default(), Vec::new());
    for referrer in referrers {
        let Some(entry) = map.entity(*referrer).ok().and_then(|entity| entity.entry()) else { continue };
        fields.visit(entry, &mut |path, scope, text| {
            if let Some(target) = names.find(scope, text) {
                found.push(Reference { referrer: *referrer, path: path(), text: text.to_owned(), target });
            }
        });
    }
    found
}

/// The entries that a reference can mean. The type in its attribute only says which list, as for the program that
/// writes the file: a `CollisionName` of Dark Souls names a map piece. For events it does matter, because they can
/// share names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Scope {
    list: EntityKind,
    class: Option<String>,
}

impl Scope {
    /// `None` for a reference to a model, which isn't an object.
    fn of(reference_type: &str) -> Option<Self> {
        let mut classes = reference_type.split('+').skip(1);
        let (list, class) = match classes.next() {
            Some("Part") => (EntityKind::Part, None),
            Some("Region") => (EntityKind::Region, None),
            Some("Event") => (EntityKind::Event, classes.next().map(str::to_owned)),
            None if reference_type.ends_with(".IMsbRegion") => (EntityKind::Region, None),
            _ => return None,
        };
        Some(Self { list, class })
    }
}

/// The fields of each type that hold references, found once.
#[derive(Default)]
pub(super) struct ReferenceFields(HashMap<Cow<'static, str>, Rc<[ReferenceField]>>);

struct ReferenceField {
    index: usize,
    name: Cow<'static, str>,
    /// `None` when there are some inside it.
    scope: Option<Scope>,
}

/// Gets the path only when it asks for it, as most names are of no interest.
type Found<'a> = dyn FnMut(&dyn Fn() -> FieldPath, &Scope, &str) + 'a;

impl ReferenceFields {
    /// Every reference of an entry that isn't empty, in the order of its fields.
    ///
    /// Also those in structs, which only composite shapes have. The C# overlooks them.
    pub fn visit(&mut self, entry: &dyn Object, found: &mut Found) {
        self.visit_object(entry, &mut Vec::new(), found);
    }

    fn visit_object(&mut self, object: &dyn Object, path: &mut Vec<Step>, found: &mut Found) {
        for field in self.of(&object.object_type()).iter() {
            path.push(Step::Field(field.name.to_string()));
            match (&field.scope, object.node_at(field.index)) {
                (Some(scope), _) => match object.get_at(field.index) {
                    Some(Value::Array(items)) => {
                        for (index, item) in items.iter().enumerate() {
                            path.push(Step::Index(index));
                            visit_name(item, path, scope, found);
                            path.pop();
                        }
                    }
                    Some(value) => visit_name(&value, path, scope, found),
                    None => {}
                },
                (None, Node::Object(inside)) => self.visit_object(inside, path, found),
                (None, Node::Items(items)) => self.visit_items(items, path, found),
                (None, Node::Leaf) => {}
            }
            path.pop();
        }
    }

    fn visit_items(&mut self, items: &dyn Items, path: &mut Vec<Step>, found: &mut Found) {
        for index in 0..items.len() {
            if let Node::Object(item) = items.node_item(index) {
                path.push(Step::Index(index));
                self.visit_object(item, path, found);
                path.pop();
            }
        }
    }

    fn of(&mut self, ty: &TypeRef) -> Rc<[ReferenceField]> {
        if let Some(fields) = self.0.get(&ty.name) {
            return fields.clone();
        }
        let fields: Rc<[_]> = fields_of(ty, MAX_DEPTH).into();
        self.0.insert(ty.name.clone(), fields.clone());
        fields
    }
}

fn visit_name(value: &Value, path: &[Step], scope: &Scope, found: &mut Found) {
    if let Some(text) = value.as_str().filter(|text| !text.is_empty()) {
        found(&|| path.to_vec().into(), scope, text);
    }
}

fn fields_of(ty: &TypeRef, depth: usize) -> Vec<ReferenceField> {
    let field = |(index, field): (usize, &sb_fields::FieldDesc)| {
        let scope = match field.attribute("MSBReference") {
            Some(attribute) => Some(Scope::of(attribute.arg("ReferenceType")?)?),
            None if has_references(&field.ty, depth) => None,
            None => return None,
        };
        Some(ReferenceField { index, name: field.name.clone(), scope })
    };
    ty.visible().filter_map(field).collect()
}

fn has_references(ty: &FieldType, depth: usize) -> bool {
    let is_with = |ty: &TypeRef| depth > 0 && !fields_of(ty, depth - 1).is_empty();
    match ty.required() {
        FieldType::Object(ty) => is_with(ty),
        FieldType::AnyOf(_, types) => types.iter().any(is_with),
        FieldType::Array(item, _) | FieldType::List(item) => has_references(item, depth),
        _ => false,
    }
}

/// The names of entries, to find what a reference means.
#[derive(Debug, Default)]
pub(super) struct Names<K> {
    /// The entries of a list in their order, by their name in lower case.
    lists: HashMap<EntityKind, HashMap<String, Vec<Named<K>>>>,
}

#[derive(Debug, PartialEq)]
struct Named<K> {
    key: K,
    name: String,
    class: &'static str,
}

impl Names<u32> {
    pub fn of(map: &OpenMap) -> Self {
        Self::new(map.entries())
    }
}

impl<K: Copy + PartialEq> Names<K> {
    pub fn new<'a>(entries: impl Iterator<Item = (K, EntityKind, &'a dyn MapEntry)>) -> Self {
        let mut lists: HashMap<_, HashMap<_, Vec<_>>> = HashMap::new();
        for (key, kind, entry) in entries {
            if matches!(kind, EntityKind::Part | EntityKind::Region | EntityKind::Event) {
                let named = Named { key, name: entry.name().to_owned(), class: entry.kind().name };
                let list = lists.entry(kind).or_default();
                list.entry(to_lower_invariant(entry.name())).or_default().push(named);
            }
        }
        Self { lists }
    }

    /// What a reference means, as the file is written: the first entry with the name, or else the first whose name only
    /// differs by case, or else the one with the number, as in `path {2}`. When the type that is meant has none, any
    /// other event of that name, as the C# takes it for the target.
    pub fn find(&self, scope: &Scope, text: &str) -> Option<K> {
        let group = |name: &str| self.group(scope.list, &to_lower_invariant(name));
        let is_meant = |entry: &&Named<K>| scope.class.as_deref().is_none_or(|class| entry.class == class);
        let like = || group(text).iter().filter(is_meant);
        let numbered = || {
            let (name, number) = split_number(text)?;
            group(name).iter().filter(is_meant).filter(|entry| entry.name == name).nth(number)
        };
        let any = || group(text).iter().find(|entry| entry.name == text);
        let found = like().find(|entry| entry.name == text).or_else(|| like().next()).or_else(numbered).or_else(any);
        found.map(|entry| entry.key)
    }

    /// What a reference to an entry with this name has to hold.
    pub fn text_for(&self, scope: &Scope, key: K, name: &str) -> Option<String> {
        let group = self.group(scope.list, &to_lower_invariant(name));
        let is_meant = |entry: &&Named<K>| scope.class.as_deref().is_none_or(|class| entry.class == class);
        let mut same = group.iter().filter(is_meant).filter(|entry| entry.name == name);
        let text = match same.position(|entry| entry.key == key) {
            Some(earlier) if earlier > 0 => format!("{name} {{{}}}", earlier + 1),
            _ => name.to_owned(),
        };
        (self.find(scope, &text) == Some(key)).then_some(text)
    }

    fn group(&self, list: EntityKind, name: &str) -> &[Named<K>] {
        self.lists.get(&list).and_then(|list| list.get(name)).map_or(&[], Vec::as_slice)
    }
}

/// `path {2}` is the second `path`, which is at 1.
fn split_number(text: &str) -> Option<(&str, usize)> {
    let (name, number) = text.strip_suffix('}')?.rsplit_once(" {")?;
    Some((name, number.parse::<usize>().ok()?.checked_sub(1)?))
}

/// What the references mean before an edit, to correct those that would mean something else afterwards.
pub(super) struct Meanings {
    maps: Vec<(DocId, Names<u32>)>,
    /// Where the objects were.
    homes: HashMap<u32, DocId>,
}

impl Meanings {
    /// For the maps where these changes add, remove, rename, sort or replace objects.
    pub fn of(session: &MapSession, changes: &[Change]) -> Result<Self> {
        let mut docs = Vec::new();
        for change in changes {
            match change {
                Change::Insert { map, .. } | Change::Remove { map, .. } | Change::Order { map, .. } => {
                    docs.push(*map);
                }
                Change::Set { object, .. } | Change::Replace { object, .. } => {
                    docs.push(session.map_of(*object)?.id());
                }
                _ => {}
            }
        }
        docs.sort_unstable();
        docs.dedup();
        let (mut maps, mut homes) = (Vec::new(), HashMap::new());
        for doc in docs {
            let map = session.map(doc)?;
            homes.extend(map.entries().map(|(id, ..)| (id, doc)));
            maps.push((doc, Names::of(map)));
        }
        Ok(Self { maps, homes })
    }

    /// The new texts for references that don't mean what they did. Those to an object that isn't in the map any more,
    /// or is one of `except`, stay as they are.
    pub fn lost(&self, session: &MapSession, except: &HashSet<u32>) -> Vec<Change> {
        let mut changes = Vec::new();
        let mut fields = ReferenceFields::default();
        for (doc, before) in &self.maps {
            let Ok(map) = session.map(*doc) else { continue };
            let after = Names::of(map);
            let changed = changed_names(map, before, &after);
            let has_moved = |id: &u32| self.homes.get(id).is_some_and(|home| home != doc);
            if changed.is_empty() && !map.objects().iter().any(has_moved) {
                continue;
            }
            for (referrer, _, entry) in map.entries() {
                let was_elsewhere = self.homes.get(&referrer).filter(|home| *home != doc);
                // The references of a new object are taken as those of the map it is in
                let before = was_elsewhere.and_then(|home| self.names_of(*home)).unwrap_or(before);
                let is_new = !self.homes.contains_key(&referrer);
                fields.visit(entry, &mut |path, scope, text| {
                    if was_elsewhere.is_none() && !changed.has(scope.list, text) {
                        return;
                    }
                    let Some(target) = before.find(scope, text).filter(|target| !except.contains(target)) else {
                        return;
                    };
                    let now = after.find(scope, text);
                    // A copy that already names another copy
                    let is_settled = is_new && now.is_some_and(|now| !self.homes.contains_key(&now));
                    if now == Some(target) || is_settled || map.entity(target).is_err() {
                        return;
                    }
                    if let Some(text) = after.text_for(scope, target, &map.name_of(target)) {
                        changes.push(Change::Set { object: referrer, path: path(), value: Value::String(text) });
                    }
                });
            }
        }
        changes
    }

    fn names_of(&self, map: DocId) -> Option<&Names<u32>> {
        self.maps.iter().find(|(doc, _)| *doc == map).map(|(_, names)| names)
    }
}

/// The names of objects that are still in the map and that now mean something else.
fn changed_names(map: &OpenMap, before: &Names<u32>, after: &Names<u32>) -> ChangedNames {
    let mut changed = HashMap::new();
    for (list, names) in &before.lists {
        let is_changed = |(name, group): &(&String, &Vec<Named<u32>>)| {
            after.group(*list, name) != group.as_slice() && group.iter().any(|entry| map.entity(entry.key).is_ok())
        };
        let names: HashSet<_> = names.iter().filter(is_changed).map(|(name, _)| name.clone()).collect();
        if !names.is_empty() {
            changed.insert(*list, names);
        }
    }
    ChangedNames(changed)
}

/// In lower case, by list.
struct ChangedNames(HashMap<EntityKind, HashSet<String>>);

impl ChangedNames {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn has(&self, list: EntityKind, text: &str) -> bool {
        let Some(names) = self.0.get(&list) else { return false };
        let has = |name: &str| names.contains(&to_lower_invariant(name));
        has(text) || split_number(text).is_some_and(|(name, _)| has(name))
    }
}
