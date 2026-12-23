use sb_contract::{AppError, Result};
use sb_havok::reflection::{Type, TypeKind};
use sb_havok::{HavokDocument, Items, ObjectGraph, ObjectId, Record, Value};

use super::place::{is_fixed, item, Objects, Place, Step};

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
}

/// The objects of a document with those that an edit is about to add. Only the former can be changed.
struct Growing<'a> {
    graph: &'a mut ObjectGraph,
    new: &'a [Record],
}

impl Objects for Growing<'_> {
    fn object(&self, id: ObjectId) -> Option<&Record> {
        match (id.0 as usize).checked_sub(self.graph.len()) {
            Some(index) => self.new.get(index),
            None => self.graph.get(id),
        }
    }
}

impl ObjectsMut for Growing<'_> {
    fn object_mut(&mut self, id: ObjectId) -> Option<&mut Record> {
        self.graph.get_mut(id)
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

    /// Makes the change, and gives the one that takes it back. After an error nothing has changed.
    fn make(&self, objects: &mut impl ObjectsMut) -> Result<Self> {
        match self {
            Self::Set { at, value } => {
                let old = set(objects, at, value.clone())?;
                Ok(Self::Set { at: at.clone(), value: old })
            }
            Self::Insert { list, index, value } => {
                insert(objects, list, *index, value.clone())?;
                Ok(Self::Remove { list: list.clone(), index: *index })
            }
            Self::Remove { list, index } => {
                let value = remove(objects, list, *index)?;
                Ok(Self::Insert { list: list.clone(), index: *index, value })
            }
        }
    }
}

/// What an edit does to one document: the objects that it adds, and the changes to those that are there. A
/// [`Draft`](super::Draft) gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Edits {
    /// How many objects the document must have, because the new ones get the ids after them.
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

    /// Does it to a document that isn't open in an editor: a copy, to see what it leads to or to plan the next edit with.
    pub fn apply_to(&self, document: &mut HavokDocument) -> Result<()> {
        self.check(&document.objects)?;
        run(&mut document.objects, &self.new, &self.changes)?;
        for record in &self.new {
            document.objects.add(record.clone());
        }
        Ok(())
    }

    pub(super) fn check(&self, graph: &ObjectGraph) -> Result<()> {
        match graph.len() == self.first as usize {
            true => Ok(()),
            false => Err(AppError::conflict("The file was changed in the meantime")),
        }
    }

    /// Whether lists of objects stay as they are. Several changes in one step always count as structural, as in
    /// `HavokCompoundAction.cs`.
    pub(super) fn is_value(&self) -> bool {
        matches!(&*self.changes, [change] if !change.is_structural())
    }
}

/// Makes changes one after another, and gives those that take them back, in the order to do that in. When one fails, those
/// before it are taken back. `new` are the objects that will be added.
pub(super) fn run(graph: &mut ObjectGraph, new: &[Record], changes: &[Change]) -> Result<Vec<Change>> {
    let mut objects = Growing { graph, new };
    let mut back = Vec::with_capacity(changes.len());
    for change in changes {
        match change.make(&mut objects) {
            Ok(inverse) => back.push(inverse),
            Err(error) => {
                for inverse in back.iter().rev() {
                    inverse.make(&mut objects)?;
                }
                return Err(error);
            }
        }
    }
    back.reverse();
    Ok(back)
}

pub(super) fn gone() -> AppError {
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
    let mut inner = Inner::Record(objects.object_mut(place.object)?);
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
    let (outer, last) = at.split_last().ok_or_else(|| AppError::internal("A whole object can't be set"))?;
    match last {
        Step::Field(field) => {
            let record = record_mut(objects, &outer).ok_or_else(gone)?;
            let name = &*record.ty().data().fields.get(usize::from(field)).ok_or_else(gone)?.name;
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
pub(super) fn pointers(record: &Record) -> Vec<ObjectId> {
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
        (Items::Values(_), value) if std::mem::discriminant(&value) == usual => Some(Items::Values(vec![value])),
        _ => None,
    };
    items.ok_or_else(|| AppError::invalid(format!("A list of {ty} can't have this element")))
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
