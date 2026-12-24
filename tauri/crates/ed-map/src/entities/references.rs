//! Who refers to whom. The entries of an MSB refer to each other by name, in the fields with `[MSBReference]`.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_fields::FieldPath;
use sb_msb::MsbParam;

use super::reference_fields::{for_each_name, visit_references, Holds, REFERENCE_FIELDS};
use super::targets::Targets;
use crate::session::{EntityKind, OpenMap};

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
        let exact = Targets::of(map);
        let mut references = Self::default();
        let mut already = HashSet::new();
        for id in map.objects() {
            let Some(object) = map.fields(*id) else { continue };
            let fields = REFERENCE_FIELDS.of(&object.object_type());
            let own = fields.iter().filter_map(|(field, holds)| match holds {
                Holds::Names(scope) => Some((*field, scope)),
                Holds::Objects => None,
            });
            let shared = match map.entity(*id).map(|entity| entity.kind()) {
                Ok(EntityKind::Part) => shared[0],
                Ok(EntityKind::Region) => shared[1],
                Ok(EntityKind::Event) => shared[2],
                _ => 0,
            };
            // Reflection gives the fields of a class before those of what it is based on
            let (first, last): (Vec<_>, Vec<_>) = own.partition(|(field, _)| *field >= shared);
            let mut found: Vec<Reference> = Vec::new();
            for (field, scope) in first.into_iter().chain(last) {
                for_each_name(object, field, &mut |_, name| {
                    let numbered;
                    let targets = match by_name.get(name) {
                        Some(targets) => targets.as_slice(),
                        // Events can share a name, and then have a number in references. The C# finds nothing here
                        None => {
                            numbered = scope.as_ref().and_then(|scope| exact.find(scope, name));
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

/// All fields that refer to one of these objects, in the order of the map (`MsbReferences.FindReferencesTo`), but not
/// those that an object has to itself.
pub fn references_to(map: &OpenMap, targets: &[u32]) -> Vec<Use> {
    let targets: HashSet<_> = targets.iter().collect();
    uses(map, map.objects(), |target| targets.contains(&target))
}

/// All fields of these objects that refer to others (`MsbReferences.FindReferencesFrom`).
pub fn references_from(map: &OpenMap, objects: &[u32]) -> Vec<Use> {
    uses(map, objects, |_| true)
}

fn uses(map: &OpenMap, objects: &[u32], is_wanted: impl Fn(u32) -> bool) -> Vec<Use> {
    let targets = Targets::of(map);
    let mut uses = Vec::new();
    for object in objects {
        let Some(entry) = map.entity(*object).ok().and_then(|entity| entity.entry()) else { continue };
        visit_references(entry, &mut |steps, scope, name| {
            if let Some(target) = targets.find(scope, name).filter(|target| target != object && is_wanted(*target)) {
                uses.push(Use { object: *object, path: steps.to_vec().into(), name: name.to_owned(), target });
            }
        });
    }
    uses
}
