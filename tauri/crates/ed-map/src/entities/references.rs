//! Who refers to whom. The entries of an MSB refer to each other by name, in the fields with `[MSBReference]`.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::{AppError, Result};
use sb_fields::{FieldDesc, FieldPath, FieldType, Items, Node, Object, Step, TypeDesc, Value};
use sb_io::encoding::to_lower_invariant;
use sb_maps::read::{MapEntry, MapFile};
use sb_msb::{MsbParam, ParamId};

use super::per_type::PerType;
use crate::session::{EntityKind, NewValue, OpenMap};

/// Who refers to whom in one version of a map (`Entity.BuildReferenceMaps`), to show and to go to.
///
/// Every object with the name counts, also one that the field can't mean, such as a region for a field that wants a
/// part. Fields inside of others, such as those of composite shapes, aren't looked at. [`references_to`] is exact.
#[derive(Debug, Default)]
pub struct References {
    from: HashMap<u32, Vec<Reference>>,
    to: HashMap<u32, Vec<u32>>,
}

/// A name in the fields of an object, and the others that have it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub name: String,
    /// In the order of the map. They are there once more for each further field with the same name.
    pub targets: Vec<u32>,
}

impl References {
    /// They are kept until the map changes.
    pub fn of(map: &OpenMap) -> Arc<Self> {
        map.derived(Self::new)
    }

    fn new(map: &OpenMap) -> Self {
        let mut by_name: HashMap<Cow<str>, Vec<u32>> = HashMap::with_capacity(map.objects().len());
        for id in map.objects() {
            let name = map.name_of(*id);
            if !name.is_empty() {
                by_name.entry(name).or_default().push(*id);
            }
        }
        let rest = map.rest();
        let shared = [rest.parts(), rest.regions(), rest.events()].map(shared_fields);
        let names = Names::of(map);
        let mut references = Self::default();
        let mut already = HashSet::new();
        for id in map.objects() {
            let Some(object) = map.fields(*id) else { continue };
            let plan = PLANS.of(&object.object_type());
            let shared = match map.entity(*id).map(|entity| entity.kind()) {
                Ok(EntityKind::Part) => shared[0],
                Ok(EntityKind::Region) => shared[1],
                Ok(EntityKind::Event) => shared[2],
                _ => 0,
            };
            // Reflection gives the fields of a class before those of what it is based on
            let (first, last): (Vec<_>, Vec<_>) = plan.own.iter().partition(|(field, _)| *field >= shared);
            let mut found: Vec<Reference> = Vec::new();
            for (field, scope) in first.into_iter().chain(last) {
                for_each_name(object, *field, &mut |_, name| {
                    let numbered;
                    let targets = match by_name.get(name) {
                        Some(targets) => targets.as_slice(),
                        // Events can share a name, and then have a number in references. The C# finds nothing here
                        None => {
                            numbered = scope.as_ref().and_then(|scope| names.find(scope, name));
                            numbered.as_slice()
                        }
                    };
                    let others = targets.iter().copied().filter(|target| target != id);
                    for target in others.clone().filter(|target| already.insert((*target, *id))) {
                        references.to.entry(target).or_default().push(*id);
                    }
                    match found.iter_mut().find(|reference| reference.name == name) {
                        Some(reference) => reference.targets.extend(others),
                        None => found.push(Reference { name: name.to_owned(), targets: others.collect() }),
                    }
                });
            }
            found.retain(|reference| !reference.targets.is_empty());
            if !found.is_empty() {
                references.from.insert(*id, found);
            }
        }
        references
    }

    /// The names that an object has in its fields, with who has those names. The fields that everything in its list has
    /// come last. Names that nobody has aren't here.
    pub fn from(&self, object: u32) -> &[Reference] {
        self.from.get(&object).map_or(&[], Vec::as_slice)
    }

    /// The objects with the name of this one in a field, each once, in the order of the map.
    pub fn to(&self, object: u32) -> &[u32] {
        self.to.get(&object).map_or(&[], Vec::as_slice)
    }
}

/// How many fields all types of a list have. They come first in each.
fn shared_fields(list: &dyn MsbParam) -> usize {
    let mut types = (0..list.kinds().len()).filter_map(|kind| list.describe_kind(kind));
    let Some(first) = types.next() else { return 0 };
    types.fold(first.fields.len(), |count, ty| {
        let same = first.fields.iter().zip(&ty.fields).take(count).take_while(|(a, b)| a.name == b.name);
        same.count()
    })
}

/// A field that refers to an object, as the game and the saved file understand it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    /// The object with the field.
    pub object: u32,
    /// The field, such as `PartNames[2]` or `Shape.Children[0].RegionName`.
    pub path: FieldPath,
    /// What it says: the name of the target, in any case, or `path {2}` for the second event with the name `path`.
    pub name: String,
    pub target: u32,
}

/// All fields that refer to one of these objects, in the order of the map (`MsbReferences.FindReferencesTo`).
pub fn references_to(map: &OpenMap, targets: &[u32]) -> Vec<Use> {
    let targets: HashSet<_> = targets.iter().collect();
    uses(map, map.objects(), &|target| targets.contains(&target))
}

/// All fields of these objects that refer to something (`MsbReferences.FindReferencesFrom`).
pub fn references_from(map: &OpenMap, objects: &[u32]) -> Vec<Use> {
    uses(map, objects, &|_| true)
}

fn uses(map: &OpenMap, objects: &[u32], is_wanted: &dyn Fn(u32) -> bool) -> Vec<Use> {
    let names = Names::of(map);
    let mut uses = Vec::new();
    for object in objects {
        let Some(fields) = map.fields(*object) else { continue };
        visit(fields, &mut Vec::new(), &mut |steps, scope, name| {
            if let Some(target) = names.find(scope, name).filter(|target| target != object && is_wanted(*target)) {
                uses.push(Use { object: *object, path: steps.to_vec().into(), name: name.to_owned(), target });
            }
        });
    }
    uses
}

/// What fields have to say so that they refer to the same objects as now after objects got new names: those that refer
/// to a renamed one, and those to events that get another number by it. Changes nothing itself.
///
/// Refuses names with which an object couldn't be referred to any more.
pub fn follow_names(map: &OpenMap, renamed: &HashMap<u32, String>) -> Result<Vec<NewValue>> {
    let before = Names::of(map);
    let after = Names::new(map, renamed);
    let mut values = Vec::new();
    let mut lost = None;
    for object in map.objects() {
        let Some(fields) = map.fields(*object) else { continue };
        visit(fields, &mut Vec::new(), &mut |steps, scope, name| {
            let Some(target) = before.find(scope, name) else { return };
            let new_name = renamed.get(&target);
            if new_name.is_none() && after.find(scope, name) == Some(target) {
                return;
            }
            let target_name = new_name.map_or_else(|| map.name_of(target), Cow::from);
            match after.reference_to(scope, target, &target_name) {
                Some(new) if new == name => {}
                Some(new) => {
                    values.push(NewValue { object: *object, path: steps.to_vec().into(), value: new.into() });
                }
                None => lost = lost.take().or_else(|| Some((*object, target_name.into_owned()))),
            }
        });
    }
    let Some((object, name)) = lost else { return Ok(values) };
    let referrer = map.name_of(object);
    Err(AppError::refused(format!("\"{referrer}\" couldn't find the object that it refers to by the name \"{name}\"")))
}

/// Which list a field refers to, and for events also which kind: they are numbered among those of their kind. The kind
/// of a part or region says nothing, as the `CollisionName` of an object in Dark Souls can be that of a map piece.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Scope {
    list: ParamId,
    kind: Option<String>,
}

impl Scope {
    /// `None` for a field that refers to nothing, or to a model. Models aren't objects, and are saved by name alone.
    fn of(field: &FieldDesc) -> Option<Self> {
        let ty = field.attribute("MSBReference")?.arg("ReferenceType")?;
        let mut classes = ty.split('+').skip(1);
        let (list, kind) = match classes.next() {
            Some("Part") => (ParamId::Parts, None),
            Some("Region") => (ParamId::Regions, None),
            Some("Event") => (ParamId::Events, classes.next().map(str::to_owned)),
            None if ty.ends_with(".IMsbRegion") => (ParamId::Regions, None),
            _ => return None,
        };
        Some(Self { list, kind })
    }
}

/// Where a type has references.
#[derive(Debug, Default)]
struct Plan {
    /// The fields of its own that hold names, by index. Those for models have no scope.
    own: Vec<(usize, Option<Scope>)>,
    /// The fields with objects inside that may have some.
    inside: Vec<usize>,
}

static PLANS: PerType<Arc<Plan>> = PerType::new(|ty| Arc::new(Plan::new(ty)));

impl Plan {
    fn new(ty: &TypeDesc) -> Self {
        let mut plan = Self::default();
        for (index, field) in ty.visible() {
            if field.attribute("MSBReference").is_some() {
                plan.own.push((index, Scope::of(field)));
            } else if has_references(&field.ty) {
                plan.inside.push(index);
            }
        }
        plan
    }

    fn is_empty(&self) -> bool {
        self.own.is_empty() && self.inside.is_empty()
    }
}

fn has_references(ty: &FieldType) -> bool {
    match ty {
        FieldType::Object(ty) => !PLANS.of(ty).is_empty(),
        FieldType::AnyOf(_, types) => types.iter().any(|ty| !PLANS.of(ty).is_empty()),
        FieldType::Optional(ty) | FieldType::List(ty) | FieldType::Array(ty, _) => has_references(ty),
        _ => false,
    }
}

/// Calls `visit` with the names in a field, each with its index if there can be several. Empty ones refer to nothing.
fn for_each_name(object: &dyn Object, field: usize, visit: &mut dyn FnMut(Option<usize>, &str)) {
    let mut name = |index, value: &Value| {
        if let Some(name) = value.as_str().filter(|name| !name.is_empty()) {
            visit(index, name);
        }
    };
    match object.get_at(field) {
        Some(Value::Array(values)) => values.iter().enumerate().for_each(|(index, value)| name(Some(index), value)),
        Some(value) => name(None, &value),
        None => {}
    }
}

type Visit<'a> = dyn FnMut(&[Step], &Scope, &str) + 'a;

/// Calls `visit` with every name in the object that refers to a part, region or event.
fn visit(object: &dyn Object, steps: &mut Vec<Step>, visitor: &mut Visit) {
    let ty = object.object_type();
    let plan = PLANS.of(&ty);
    let step = |field: usize| ty.fields.get(field).map(|field| Step::Field(field.name.to_string()));
    for (field, scope) in &plan.own {
        let (Some(scope), Some(step)) = (scope, step(*field)) else { continue };
        steps.push(step);
        for_each_name(object, *field, &mut |index, name| {
            steps.extend(index.map(Step::Index));
            visitor(steps, scope, name);
            steps.truncate(steps.len() - usize::from(index.is_some()));
        });
        steps.pop();
    }
    for field in &plan.inside {
        let Some(step) = step(*field) else { continue };
        steps.push(step);
        match object.node_at(*field) {
            Node::Object(inner) => visit(inner, steps, visitor),
            Node::Items(items) => visit_items(items, steps, visitor),
            Node::Leaf => {}
        }
        steps.pop();
    }
}

fn visit_items(items: &dyn Items, steps: &mut Vec<Step>, visitor: &mut Visit) {
    for index in 0..items.len() {
        if let Node::Object(inner) = items.node_item(index) {
            steps.push(Step::Index(index));
            visit(inner, steps, visitor);
            steps.pop();
        }
    }
}

/// The parts, regions and events of a map by their names in lower case, each group in the order they are written: by
/// kind first. The rules are those of `sb_msb`, which looks the names up when the map is saved.
#[derive(Debug, Default)]
struct Names {
    groups: HashMap<(ParamId, String), Vec<Named>>,
    /// Whether events can share a name, and have a number in references then. Other lists have no name twice, unless
    /// the user makes one, and only the first can be meant.
    has_numbers: bool,
    /// Dark Souls II: only the exact name counts, and means the last with it.
    means_last: bool,
}

#[derive(Debug, Clone)]
struct Named {
    id: u32,
    name: String,
    kind: &'static str,
}

impl Names {
    fn of(map: &OpenMap) -> Arc<Self> {
        map.derived(|map| Self::new(map, &HashMap::new()))
    }

    /// `renamed` has the names to use instead of those that objects have.
    fn new(map: &OpenMap, renamed: &HashMap<u32, String>) -> Self {
        use MapFile::{BB, DES, DS1, DS2, DS3, SDT};
        let file = map.rest().as_ref();
        let mut names = Self {
            groups: HashMap::new(),
            has_numbers: matches!(file, DES(_) | DS1(_) | BB(_) | DS3(_) | SDT(_)),
            means_last: matches!(file, DS2(_)),
        };
        let mut entries: Vec<_> = map.entries().collect();
        entries.sort_by_key(|(.., entry)| entry.kind_index());
        for (id, _, entry) in entries {
            let name = renamed.get(&id).map_or(entry.name(), String::as_str);
            let named = Named { id, name: name.to_owned(), kind: entry.kind().name };
            names.groups.entry((MapEntry::param(entry), to_lower_invariant(name))).or_default().push(named);
        }
        names
    }

    /// The object that a reference finds when the map is saved: the first with the name, or else the first whose name
    /// only differs by case, or else the one with the number.
    fn find(&self, scope: &Scope, name: &str) -> Option<u32> {
        let like = || self.like(scope, name);
        if self.means_last {
            return like().filter(|named| named.name == name).last().map(|named| named.id);
        }
        let found = like().find(|named| named.name == name).or_else(|| like().next());
        found.map(|named| named.id).or_else(|| {
            let (name, number) = name.strip_suffix('}')?.rsplit_once(" {")?;
            let mut called = self.like(scope, name).filter(|named| named.name == name);
            let earlier = number.parse::<usize>().ok()?.checked_sub(1)?;
            called.nth(earlier).filter(|_| self.has_numbers && scope.list == ParamId::Events).map(|named| named.id)
        })
    }

    /// What finds an object with this name. `None` when nothing does.
    fn reference_to(&self, scope: &Scope, target: u32, name: &str) -> Option<String> {
        let finds = |reference: &str| self.find(scope, reference) == Some(target);
        if !name.is_empty() && finds(name) {
            return Some(name.to_owned());
        }
        let earlier = self.like(scope, name).filter(|named| named.name == name).position(|named| named.id == target)?;
        Some(format!("{name} {{{}}}", earlier + 1)).filter(|numbered| finds(numbered))
    }

    /// The objects that a field can mean, with a name in any case.
    fn like<'a>(&'a self, scope: &'a Scope, name: &str) -> impl Iterator<Item = &'a Named> {
        let group = self.groups.get(&(scope.list, to_lower_invariant(name))).into_iter().flatten();
        group.filter(|named| scope.kind.as_deref().is_none_or(|kind| named.kind == kind))
    }
}
