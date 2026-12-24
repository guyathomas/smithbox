use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Result};
use sb_havok::reflection::{Type, TypeRegistry};
use sb_havok::{Array, HavokDocument, Items, ObjectId, Record, Value};

use super::symbols::{Behavior, Symbols};
use crate::doc_model::{gone, pointers, Draft, Place};

/// Copies objects with what is below them (`HavokBehaviorCloner.cs`).
///
/// Within a file, transition effects stay shared: one of Elden Ring's is used in 1,163 places. So does, unless it is asked not
/// to, all that something outside of the copied part leads to as well, because the game's files share many clips and selectors.
/// What is there twice in the copied part is copied once.
pub struct Copier<'a> {
    source: &'a HavokDocument,
    into: Into<'a>,
    always: HashSet<ObjectId>,
    copies: HashMap<ObjectId, ObjectId>,
}

enum Into<'a> {
    SameFile { keep_shared: Option<&'a Symbols> },
    OtherFile { instead: Box<dyn Fn(ObjectId) -> Option<ObjectId> + 'a> },
}

/// What a copy is made of.
struct Part {
    root: Place,
    objects: HashSet<ObjectId>,
}

impl Part {
    /// Doesn't look into transition effects, unless it is one.
    fn new(document: &HavokDocument, root: &Place, record: &Record) -> Self {
        let mut objects = HashSet::from_iter(root.as_object());
        let mut open = pointers(record);
        while let Some(id) = open.pop() {
            let Some(object) = document.objects.get(id).filter(|_| objects.insert(id)) else { continue };
            if !is_effect(object) {
                open.extend(pointers(object));
            }
        }
        Self { root: root.clone(), objects }
    }

    fn has(&self, place: &Place) -> bool {
        self.objects.contains(&place.object)
            || (place.object == self.root.object && place.steps().starts_with(self.root.steps()))
    }
}

fn is_effect(record: &Record) -> bool {
    record.ty().is_a("hkbTransitionEffect")
}

/// A copy with the classes of another game, when that has a registry of its own. A field that a class doesn't have there is left out,
/// and one that it has more gets its default value, as when C# saves an object of one game in the file of another.
pub(crate) fn for_registry(record: &Record, from: &TypeRegistry, to: &'static TypeRegistry) -> Result<Record> {
    if std::ptr::eq(from, to) {
        return Ok(record.clone());
    }
    let identity = &record.ty().data().identity;
    let ty = to.get(identity).ok_or_else(|| AppError::unsupported(format!("The other game has no {identity}")))?;
    with_type(record, ty)
}

fn with_type(record: &Record, ty: Type<'static>) -> Result<Record> {
    let mut copy = Record::new(ty)?;
    for (name, value) in record.fields() {
        if let Some(index) = ty.field_index(name) {
            copy.set(name, value_with_type(value, ty.field_type(&ty.fields()[index]))?)?;
        }
    }
    Ok(copy)
}

fn value_with_type(value: &Value, ty: Type<'static>) -> Result<Value> {
    Ok(match (value, ty.inherited_sub_type()) {
        (Value::Record(record), _) => with_type(record, ty)?.into(),
        (Value::Array(array), Some(element)) => {
            let items = match &array.items {
                Items::Records(records) => {
                    Items::Records(records.iter().map(|record| with_type(record, element)).collect::<Result<_>>()?)
                }
                Items::Values(values) => {
                    Items::Values(values.iter().map(|value| value_with_type(value, element)).collect::<Result<_>>()?)
                }
                items => items.clone(),
            };
            Value::Array(Box::new(Array { items, flags: array.flags }))
        }
        _ => value.clone(),
    })
}

impl<'a> Copier<'a> {
    pub fn new(behavior: Behavior<'a>, keep_shared: bool) -> Self {
        let into = Into::SameFile { keep_shared: keep_shared.then_some(behavior.symbols) };
        Self { source: behavior.document, into, always: HashSet::new(), copies: HashMap::new() }
    }

    /// For copies in another file, which have nothing of this one. Where the function gives an object of the other file, that is
    /// used instead of a copy, and what is below the original isn't looked into. The game of the other file must have the same
    /// version of Havok, but its classes can have other fields.
    pub fn to_other_file(source: &'a HavokDocument, instead: impl Fn(ObjectId) -> Option<ObjectId> + 'a) -> Self {
        let into = Into::OtherFile { instead: Box::new(instead) };
        Self { source, into, always: HashSet::new(), copies: HashMap::new() }
    }

    /// Copies these also when they are shared.
    #[must_use]
    pub fn always(mut self, objects: impl IntoIterator<Item = ObjectId>) -> Self {
        self.always.extend(objects);
        self
    }

    /// Makes a copy, and gives what to put where it should be: a pointer, or a record when the original is stored in
    /// another object. What this copier has copied before is used again.
    pub fn copy(&mut self, draft: &mut Draft, original: &Place) -> Result<Value> {
        let record = original.record(self.source).ok_or_else(gone)?;
        let part = match &self.into {
            Into::SameFile { keep_shared: Some(_) } => Some(Part::new(self.source, original, record)),
            _ => None,
        };
        let (from, to) = (self.source.objects.registry(), draft.document().objects.registry());
        let mut new: Vec<ObjectId> = Vec::new();
        let mut found = match original.as_object() {
            Some(object) => vec![object],
            None => pointers(record),
        };
        let mut instead: HashMap<ObjectId, ObjectId> = HashMap::new();
        while let Some(id) = found.pop() {
            let Some(object) = self.source.objects.get(id).filter(|_| !self.copies.contains_key(&id)) else { continue };
            match &self.into {
                Into::OtherFile { instead: other } => {
                    if let Some(other) = other(id) {
                        instead.insert(id, other);
                        continue;
                    }
                }
                Into::SameFile { keep_shared } => {
                    let is_shared = || {
                        let (Some(symbols), Some(part)) = (keep_shared, &part) else { return false };
                        symbols.parents(&id.into()).any(|parent| !part.has(parent))
                    };
                    let is_root = original.as_object() == Some(id);
                    if !is_root && !self.always.contains(&id) && (is_effect(object) || is_shared()) {
                        continue;
                    }
                }
            }
            self.copies.insert(id, draft.add(for_registry(object, from, to)?));
            new.push(id);
            found.extend(pointers(object));
        }

        let is_same_file = matches!(self.into, Into::SameFile { .. });
        let lead = |pointer: &mut Option<ObjectId>| {
            let Some(id) = *pointer else { return };
            let kept = is_same_file.then_some(id);
            *pointer = self.copies.get(&id).or_else(|| instead.get(&id)).copied().or(kept);
        };
        for id in new {
            if let Some(copy) = draft.new_mut(&self.copies[&id].into()) {
                copy.visit_pointers_mut(&mut |pointer| lead(pointer));
            }
        }
        Ok(match original.as_object() {
            Some(object) => {
                let mut pointer = Some(object);
                lead(&mut pointer);
                Value::Pointer(pointer)
            }
            None => {
                let mut copy = for_registry(record, from, to)?;
                copy.visit_pointers_mut(&mut |pointer| lead(pointer));
                copy.into()
            }
        })
    }

    /// Where the copy of an object, or of what is stored in one, is in the draft. `None` for one that stays shared.
    pub fn copy_of(&self, original: &Place) -> Option<Place> {
        let copy = Place::from(*self.copies.get(&original.object)?);
        Some(original.steps().iter().fold(copy, |place, step| place.then(*step)))
    }

    /// The objects that were copied, with their copies.
    pub fn copies(&self) -> impl ExactSizeIterator<Item = (ObjectId, ObjectId)> + '_ {
        self.copies.iter().map(|(original, copy)| (*original, *copy))
    }
}
