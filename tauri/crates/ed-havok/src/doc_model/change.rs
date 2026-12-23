use std::cmp::Ordering;
use std::collections::HashMap;

use sb_contract::{AppError, Result};
use sb_havok::reflection::{ArrayShape, Type, TypeKind};
use sb_havok::{Array, HavokDocument, Items, ObjectGraph, ObjectId, Record, Value};

use super::place::{is_fixed, item, Objects, Place, Step};
use super::steps::{Parts, Steps, Taken, Target};

/// The smallest edits, of which all others are made. [`Draft`](super::Draft) makes them and
/// [`HavokAction`](super::HavokAction) does and undoes them.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// A field, or one element of a list.
    Set {
        at: Place,
        value: Value,
    },
    /// Puts an element into a list, which must have at least `index` others.
    Insert {
        list: Place,
        index: usize,
        value: Value,
    },
    Remove {
        list: Place,
        index: usize,
    },
}

/// Objects that can be changed.
pub(super) trait ObjectsMut: Objects {
    fn object_mut(&mut self, id: ObjectId) -> Option<&mut Record>;

    fn taken_mut(&mut self, _: ObjectId) -> Option<&mut Taken> {
        None
    }
}

impl Change {
    /// The object it changes.
    pub fn object(&self) -> ObjectId {
        match self {
            Self::Set { at: place, .. } | Self::Insert { list: place, .. } | Self::Remove { list: place, .. } => {
                place.object
            }
        }
    }

    /// Whether it can add objects to those that the root leads to, or take some away. Otherwise only a number, a text or the
    /// like changes (`ChangesStructure` in `HavokFileAction.cs`).
    fn is_structural(&self) -> bool {
        let Self::Set { value, .. } = self else { return true };
        matches!(value, Value::Pointer(_) | Value::Record(_) | Value::Array(_) | Value::PointedValues(_))
    }

    /// What it does to the places in the document. `None` when they all stay right.
    pub(super) fn as_move(&self) -> Option<Move> {
        match self {
            Self::Set { at, value: Value::Record(_) | Value::Array(_) } => Some(Move::Replaced(at.clone())),
            Self::Set { .. } => None,
            Self::Insert { list, index, .. } => Some(Move::Added(list.item(*index))),
            Self::Remove { list, index } => Some(Move::Removed(list.item(*index))),
        }
    }

    fn object_mut(&mut self) -> &mut ObjectId {
        match self {
            Self::Set { at: place, .. } | Self::Insert { list: place, .. } | Self::Remove { list: place, .. } => {
                &mut place.object
            }
        }
    }
}

/// What a change does to the places in a document, with the element of the list. For `Replaced` it can be a field too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Move {
    Added(Place),
    Removed(Place),
    /// Another record or list. The place itself stays right, but not those in it.
    Replaced(Place),
}

impl Move {
    /// Where a place is afterwards. `None` when what was there is gone.
    fn carry(&self, mut place: Place) -> Option<Place> {
        let (Self::Added(at) | Self::Removed(at) | Self::Replaced(at)) = self;
        if place.object != at.object {
            return Some(place);
        }
        let depth = at.steps.len();
        if let Self::Replaced(_) = self {
            let is_in_it = place.steps.len() > depth && place.steps.starts_with(&at.steps);
            return (!is_in_it).then_some(place);
        }
        let (Step::Item(moved), list) = at.steps.split_last()? else { return Some(place) };
        if !place.steps.starts_with(list) {
            return Some(place);
        }
        if let Some(Step::Item(item)) = place.steps.get_mut(depth - 1) {
            match (self, (*item).cmp(moved)) {
                (_, Ordering::Less) => {}
                (Self::Added(_), _) => *item += 1,
                (_, Ordering::Equal) => return None,
                (_, Ordering::Greater) => *item -= 1,
            }
        }
        Some(place)
    }
}

/// Where a place is after some moves. `None` when what was there is gone.
pub(crate) fn carry<'a>(moves: impl IntoIterator<Item = &'a Move>, place: &Place) -> Option<Place> {
    moves.into_iter().try_fold(place.clone(), |place, step| step.carry(place))
}

/// What an edit does to one document: the objects that it adds, and the changes to those that are there. A
/// [`Draft`](super::Draft) gives it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edits {
    /// The state of the open document that it was made for, when it was made for one.
    pub(super) state: Option<u64>,
    /// How many objects the document had. The new ones get the ids after them.
    pub(super) first: u32,
    pub(super) new: Vec<Record>,
    pub(super) changes: Vec<Change>,
}

impl Edits {
    /// Whether it does nothing. New objects that nothing leads to aren't saved.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// The objects that it adds.
    pub fn new_objects(&self) -> impl ExactSizeIterator<Item = (ObjectId, &Record)> {
        self.new.iter().enumerate().map(|(n, record)| (ObjectId(self.first + n as u32), record))
    }

    /// Adds what the next edit does, which was made for the document as it is after this one (`Sequence` in
    /// `HavokBehaviorOperations.cs`).
    pub fn join(&mut self, next: Self) -> Result<()> {
        if next.first as usize != self.first as usize + self.new.len() {
            return Err(AppError::internal("Edits were joined that don't follow each other"));
        }
        self.new.extend(next.new);
        self.changes.extend(next.changes);
        Ok(())
    }

    /// How it moves or replaces what is in lists and records, by object.
    pub(crate) fn moves(&self) -> HashMap<ObjectId, Vec<Move>> {
        let mut moves: HashMap<_, Vec<_>> = HashMap::new();
        for change in &self.changes {
            moves.entry(change.object()).or_default().extend(change.as_move());
        }
        moves
    }

    /// Where a place of the document from before the edit is after it. `None` when the edit removes what is there.
    pub fn now(&self, place: &Place) -> Option<Place> {
        let moves: Vec<_> = self.changes.iter().filter_map(Change::as_move).collect();
        carry(&moves, place)
    }

    /// Does it to a document that isn't open in an editor: a copy, to see what it leads to or to plan the next edit with.
    pub fn apply_to(&self, document: &mut HavokDocument) -> Result<()> {
        self.check(&document.objects)?;
        let mut new = self.new.clone();
        let graph = &mut document.objects;
        Steps::first(&self.changes, &mut Target { graph, new: &mut new, parts: &mut Parts::default() })?;
        for record in new {
            document.objects.add(record);
        }
        Ok(())
    }

    fn check(&self, graph: &ObjectGraph) -> Result<()> {
        match graph.len() == self.first as usize {
            true => Ok(()),
            false => Err(changed()),
        }
    }

    /// Gets it ready for an open document. `Conflict` when that isn't as it was when the edit was made. It can have more
    /// objects, though, that a step added and that nothing leads to after it was undone.
    pub(super) fn prepare(&mut self, graph: &ObjectGraph, state: u64) -> Result<()> {
        match self.state {
            Some(made_for) if made_for != state => return Err(changed()),
            Some(_) => {}
            None => self.check(graph)?,
        }
        let (old, added) = (self.first, graph.len() as u32 - self.first);
        if added > 0 {
            let renumber = |id: &mut ObjectId| id.0 += if id.0 >= old { added } else { 0 };
            self.new
                .iter_mut()
                .for_each(|record| record.visit_pointers_mut(&mut |id| id.iter_mut().for_each(renumber)));
            for change in &mut self.changes {
                renumber(change.object_mut());
                if let Change::Set { value, .. } | Change::Insert { value, .. } = change {
                    pointers_mut(value, &renumber);
                }
            }
            self.first += added;
        }
        Ok(())
    }

    /// Whether lists of objects stay as they are. Several changes in one step always count as structural, as in
    /// `HavokCompoundAction.cs`.
    pub(super) fn is_value(&self) -> bool {
        matches!(&*self.changes, [change] if !change.is_structural())
    }
}

fn pointers_mut(value: &mut Value, change: &impl Fn(&mut ObjectId)) {
    match value {
        Value::Pointer(id) => id.iter_mut().for_each(change),
        Value::Record(record) => record.visit_pointers_mut(&mut |id| id.iter_mut().for_each(change)),
        Value::Array(array) => match &mut array.items {
            Items::Records(records) => records
                .iter_mut()
                .for_each(|record| record.visit_pointers_mut(&mut |id| id.iter_mut().for_each(change))),
            Items::Values(values) => values.iter_mut().for_each(|value| pointers_mut(value, change)),
            _ => {}
        },
        _ => {}
    }
}

fn changed() -> AppError {
    AppError::conflict("The file was changed in the meantime")
}

pub(crate) fn gone() -> AppError {
    AppError::not_found("The object isn't there any more")
}

/// The type of the elements of a list that can grow and shrink.
fn growing(objects: &impl Objects, list: &Place) -> Result<Type<'static>> {
    let ty = list.ty(objects).ok_or_else(gone)?;
    let element = ty.inherited_sub_type().filter(|_| ty.kind() == TypeKind::Array && !is_fixed(ty));
    element.ok_or_else(|| AppError::internal(format!("{ty} isn't a list that can grow")))
}

/// A record, or another value.
enum Inner<'a> {
    Record(&'a mut Record),
    Value(&'a mut Value),
}

fn walk<'a>(objects: &'a mut impl ObjectsMut, place: &Place) -> Option<Inner<'a>> {
    let mut inner = match objects.object(place.object).is_some() {
        true => Inner::Record(objects.object_mut(place.object)?),
        false => Inner::Value(&mut objects.taken_mut(place.object)?.value),
    };
    for step in &place.steps {
        inner = match (step, inner) {
            (Step::Field(field), Inner::Record(record)) => Inner::Value(field_mut(record, *field)?),
            (Step::Field(field), Inner::Value(Value::Record(record))) => Inner::Value(field_mut(record, *field)?),
            (Step::Item(index), Inner::Value(Value::Array(array))) => match &mut array.items {
                Items::Records(records) => Inner::Record(records.get_mut(*index as usize)?),
                Items::Values(values) => Inner::Value(values.get_mut(*index as usize)?),
                _ => return None,
            },
            _ => return None,
        };
    }
    Some(inner)
}

fn field_mut(record: &mut Record, field: u16) -> Option<&mut Value> {
    let name = &*record.ty().data().fields.get(usize::from(field))?.name;
    record.get_mut(name)
}

pub(super) fn record_mut<'a>(objects: &'a mut impl ObjectsMut, place: &Place) -> Option<&'a mut Record> {
    match walk(objects, place)? {
        Inner::Record(record) => Some(record),
        Inner::Value(Value::Record(record)) => Some(record),
        Inner::Value(_) => None,
    }
}

fn items_mut<'a>(objects: &'a mut impl ObjectsMut, list: &Place) -> Option<&'a mut Items> {
    match walk(objects, list)? {
        Inner::Value(Value::Array(array)) => Some(&mut array.items),
        _ => None,
    }
}

/// Sets a field or an element, and gives the old value.
pub(super) fn set(objects: &mut impl ObjectsMut, at: &Place, value: Value) -> Result<Value> {
    let ty = at.ty(objects).ok_or_else(gone)?;
    check_pointers(objects, ty, &value)?;
    let Some((outer, last)) = at.split_last() else {
        // An element that isn't in its list at the moment
        let taken = objects.taken_mut(at.object).ok_or_else(|| AppError::internal("A whole object can't be set"))?;
        let value = item(&one(value, ty)?, 0).ok_or_else(gone)?;
        return Ok(std::mem::replace(&mut taken.value, value));
    };
    match last {
        Step::Field(field) => {
            let record = record_mut(objects, &outer).ok_or_else(gone)?;
            let name = &*record.ty().data().fields.get(usize::from(field)).ok_or_else(gone)?.name;
            if matches!(value, Value::PointedValues(_)) && ty.kind() == TypeKind::Pointer {
                // From the undo, since nothing else has such a value. `Record::set` doesn't take it.
                return Ok(std::mem::replace(record.get_mut(name).ok_or_else(gone)?, value));
            }
            let old = record.get(name).ok_or_else(gone)?.clone();
            record.set(name, value)?;
            Ok(old)
        }
        Step::Item(index) => {
            let items = items_mut(objects, &outer).ok_or_else(gone)?;
            let index = index as usize;
            let old = item(items, index).ok_or_else(gone)?;
            splice(items, index..index + 1, one(value, ty)?)?;
            Ok(old)
        }
    }
}

pub(super) fn insert(objects: &mut impl ObjectsMut, list: &Place, index: usize, value: Value) -> Result<()> {
    let ty = growing(objects, list)?;
    check_pointers(objects, ty, &value)?;
    let items = items_mut(objects, list).ok_or_else(gone)?;
    if index > items.len() {
        return Err(AppError::internal("Something was added behind the end of a list"));
    }
    splice(items, index..index, one(value, ty)?)
}

pub(super) fn remove(objects: &mut impl ObjectsMut, list: &Place, index: usize) -> Result<Value> {
    let ty = growing(objects, list)?;
    let items = items_mut(objects, list).ok_or_else(gone)?;
    match items {
        // Not a copy, since these can be large
        Items::Records(records) if index < records.len() => Ok(records.remove(index).into()),
        Items::Values(values) if index < values.len() => Ok(values.remove(index)),
        _ => {
            let old = item(items, index).ok_or_else(gone)?;
            splice(items, index..index + 1, Items::empty(ty))?;
            Ok(old)
        }
    }
}

/// C# has a class for each type, so that an object of another class can't get into a field. The pointers in a record are
/// checked too, but only that their objects are there.
fn check_pointers(objects: &impl Objects, ty: Type, value: &Value) -> Result<()> {
    let is_there = |id: ObjectId| match objects.object(id) {
        Some(object) => Ok(object),
        None => Err(AppError::internal("A reference to an object that doesn't exist")),
    };
    match value {
        Value::Pointer(Some(id)) => {
            let object = is_there(*id)?;
            let wanted = ty.inherited_sub_type().filter(|_| ty.kind() == TypeKind::Pointer);
            // The registry doesn't say what a template inherits from
            let wanted = wanted.filter(|wanted| wanted.kind() == TypeKind::Record && !wanted.identity.contains('<'));
            match wanted {
                Some(wanted) if !object.ty().is_a(&wanted.identity) => {
                    Err(AppError::invalid(format!("A {} can't be where a {wanted} is", object.ty())))
                }
                _ => Ok(()),
            }
        }
        Value::Record(record) => pointers(record).into_iter().try_for_each(|id| is_there(id).map(drop)),
        Value::Array(array) => match &array.items {
            Items::Records(records) => records.iter().flat_map(pointers).try_for_each(|id| is_there(id).map(drop)),
            Items::Values(values) => match ty.inherited_sub_type() {
                Some(ty) => values.iter().try_for_each(|value| check_pointers(objects, ty, value)),
                None => Ok(()),
            },
            _ => Ok(()),
        },
        _ => Ok(()),
    }
}

/// The objects that a record and those stored in it point to.
pub(crate) fn pointers(record: &Record) -> Vec<ObjectId> {
    fn of_value(value: &Value, found: &mut Vec<ObjectId>) {
        match value {
            Value::Pointer(Some(id)) => found.push(*id),
            // Records are visited on their own
            Value::Array(array) => {
                if let Items::Values(values) = &array.items {
                    values.iter().for_each(|value| of_value(value, found));
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    record.visit(&mut |record| record.fields().for_each(|(_, value)| of_value(value, &mut found)));
    found
}

fn integer<T: TryFrom<i128>>(value: &Value) -> Option<T> {
    match value {
        Value::Int(value) => T::try_from(i128::from(*value)).ok(),
        Value::UInt(value) => T::try_from(i128::from(*value)).ok(),
        _ => None,
    }
}

/// A list with one element, in the form that lists of the type have.
fn one(value: Value, ty: Type<'static>) -> Result<Items> {
    let usual = std::mem::discriminant(&Value::default_of(ty));
    let items = match (Items::empty(ty), value) {
        (Items::Bool(_), Value::Bool(value)) => Some(Items::Bool(vec![value])),
        (Items::I8(_), value) => integer(&value).map(|value| Items::I8(vec![value])),
        (Items::U8(_), value) => integer(&value).map(|value| Items::U8(vec![value])),
        (Items::I16(_), value) => integer(&value).map(|value| Items::I16(vec![value])),
        (Items::U16(_), value) => integer(&value).map(|value| Items::U16(vec![value])),
        (Items::I32(_), value) => integer(&value).map(|value| Items::I32(vec![value])),
        (Items::U32(_), value) => integer(&value).map(|value| Items::U32(vec![value])),
        (Items::I64(_), value) => integer(&value).map(|value| Items::I64(vec![value])),
        (Items::U64(_), value) => integer(&value).map(|value| Items::U64(vec![value])),
        (Items::F32(_), Value::Float(value)) => Some(Items::F32(vec![value])),
        (Items::F32(_), Value::Double(value)) => Some(Items::F32(vec![value as f32])),
        (Items::Vector4(_), Value::Vector4(value)) => Some(Items::Vector4(vec![value])),
        (Items::Records(_), Value::Record(record)) if is_same(record.ty(), ty) => Some(Items::Records(vec![*record])),
        (Items::Values(_), value) if std::mem::discriminant(&value) == usual => {
            fit(value, ty).map(|value| Items::Values(vec![value]))
        }
        _ => None,
    };
    items.ok_or_else(|| AppError::invalid(format!("A list of {ty} can't have this element")))
}

/// A value that has the form of a type already. When it is a list, its elements must have the right type too.
fn fit(value: Value, ty: Type<'static>) -> Option<Value> {
    let Value::Array(array) = value else { return Some(value) };
    let Array { items, flags } = *array;
    if matches!(ty.array_shape(), ArrayShape::Fixed(count) if count != items.len()) {
        return None;
    }
    let element = ty.inherited_sub_type()?;
    let items = match (items, Items::empty(element)) {
        // Nothing tells what an empty list was meant to hold
        (items, empty) if items.is_empty() => empty,
        (Items::Records(records), Items::Records(_)) => {
            Items::Records(records.iter().all(|record| is_same(record.ty(), element)).then_some(records)?)
        }
        (Items::Values(values), Items::Values(_)) => {
            let usual = std::mem::discriminant(&Value::default_of(element));
            let values = values
                .into_iter()
                .map(|value| (std::mem::discriminant(&value) == usual).then(|| fit(value, element)).flatten());
            Items::Values(values.collect::<Option<_>>()?)
        }
        (items, empty) if std::mem::discriminant(&items) == std::mem::discriminant(&empty) => items,
        _ => return None,
    };
    Some(Value::Array(Box::new(Array { items, flags })))
}

/// Puts elements in the place of others.
fn splice(items: &mut Items, range: std::ops::Range<usize>, new: Items) -> Result<()> {
    macro_rules! each {
        ($($form:ident)*) => {
            match (items, new) {
                $((Items::$form(items), Items::$form(new)) => drop(items.splice(range, new)),)*
                _ => return Err(AppError::internal("A list has elements of another type than its own")),
            }
        };
    }
    each!(Bool I8 U8 I16 U16 I32 U32 I64 U64 F32 Vector4 Records Values);
    Ok(())
}

/// Whether a record can be in a list. A registry can have a type more than once, with other fields.
fn is_same(ty: Type, wanted: Type) -> bool {
    ty == wanted && ty.fields().len() == wanted.fields().len()
}
