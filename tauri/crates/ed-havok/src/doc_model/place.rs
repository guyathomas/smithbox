use std::borrow::Cow;

use sb_havok::reflection::{ArrayShape, Type, TypeKind};
use sb_havok::{HavokDocument, Items, ObjectGraph, ObjectId, Record, Value};

use super::steps::Taken;

/// Something that has objects: a document, or an edit that is being made, with the objects that it will add.
pub trait Objects {
    fn object(&self, id: ObjectId) -> Option<&Record>;

    /// What a step took out of the document, which has an id like an object. Only the steps themselves know it.
    #[doc(hidden)]
    fn taken(&self, _: ObjectId) -> Option<&Taken> {
        None
    }
}

impl Objects for ObjectGraph {
    fn object(&self, id: ObjectId) -> Option<&Record> {
        self.get(id)
    }
}

impl Objects for HavokDocument {
    fn object(&self, id: ObjectId) -> Option<&Record> {
        self.objects.get(id)
    }
}

/// From a value to one inside of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Step {
    /// The index of a field in [`Type::fields`].
    Field(u16),
    Item(u32),
}

/// Where a value is in a document: an object, and the way from there through its fields and lists.
///
/// C# has a reference to every class instance. Here only what is pointed to is an object with an id. What is stored in another
/// object, such as a transition in a list, is found by its place, which changes when something is added or removed before
/// it. [`Draft`](super::Draft) keeps track of that during an edit.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    pub object: ObjectId,
    pub(super) steps: Vec<Step>,
}

impl From<ObjectId> for Place {
    fn from(object: ObjectId) -> Self {
        Self { object, steps: Vec::new() }
    }
}

/// A value, which most lists don't hold as a [`Value`].
#[derive(Clone, Copy)]
pub(super) enum Found<'a> {
    Record(&'a Record),
    Value(&'a Value),
    Item(&'a Items, usize),
}

impl<'a> Found<'a> {
    /// A copy when it is a record or in a list that isn't of [`Value`]s.
    pub fn value(self) -> Option<Cow<'a, Value>> {
        match self {
            Self::Value(value) => Some(Cow::Borrowed(value)),
            Self::Item(Items::Values(values), index) => values.get(index).map(Cow::Borrowed),
            Self::Record(record) => Some(Cow::Owned(record.clone().into())),
            Self::Item(items, index) => item(items, index).map(Cow::Owned),
        }
    }

    pub fn record(self) -> Option<&'a Record> {
        match self {
            Self::Record(record) => Some(record),
            Self::Value(Value::Record(record)) => Some(record),
            Self::Item(Items::Records(records), index) => records.get(index),
            _ => None,
        }
    }

    fn items(self) -> Option<&'a Items> {
        match self {
            Self::Value(Value::Array(array)) => Some(&array.items),
            Self::Item(Items::Values(values), index) => match values.get(index)? {
                Value::Array(array) => Some(&array.items),
                _ => None,
            },
            _ => None,
        }
    }

    fn pointer(self) -> Option<ObjectId> {
        match self {
            Self::Value(Value::Pointer(pointer)) => *pointer,
            Self::Item(Items::Values(values), index) => match values.get(index)? {
                Value::Pointer(pointer) => *pointer,
                _ => None,
            },
            _ => None,
        }
    }
}

impl Place {
    /// The way from the object. Empty for the object itself.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The object, when this is one and not something in it.
    pub fn as_object(&self) -> Option<ObjectId> {
        self.steps.is_empty().then_some(self.object)
    }

    #[must_use]
    pub fn then(&self, step: Step) -> Self {
        let mut steps = Vec::with_capacity(self.steps.len() + 1);
        steps.extend_from_slice(&self.steps);
        steps.push(step);
        Self { object: self.object, steps }
    }

    /// An element of the list here.
    #[must_use]
    pub fn item(&self, index: usize) -> Self {
        self.then(Step::Item(index as u32))
    }

    /// What this is a field or an element of, and which one.
    pub fn split_last(&self) -> Option<(Self, Step)> {
        let (last, steps) = self.steps.split_last()?;
        Some((Self { object: self.object, steps: steps.to_vec() }, *last))
    }

    pub(super) fn find<'a>(&self, objects: &'a impl Objects) -> Option<Found<'a>> {
        let mut found = match objects.object(self.object) {
            Some(object) => Found::Record(object),
            None => Found::Value(&objects.taken(self.object)?.value),
        };
        for step in &self.steps {
            found = match step {
                Step::Field(index) => Found::Value(field_at(found.record()?, usize::from(*index))?),
                Step::Item(index) => {
                    let (items, index) = (found.items()?, *index as usize);
                    (index < items.len()).then_some(Found::Item(items, index))?
                }
            };
        }
        Some(found)
    }

    pub fn exists(&self, objects: &impl Objects) -> bool {
        self.find(objects).is_some()
    }

    /// The record here: an object, or one stored in another. `None` for a pointer; [`target`](Self::target) follows it.
    pub fn record<'a>(&self, objects: &'a impl Objects) -> Option<&'a Record> {
        self.find(objects)?.record()
    }

    /// The elements of the list here.
    pub fn items<'a>(&self, objects: &'a impl Objects) -> Option<&'a Items> {
        self.find(objects)?.items()
    }

    /// A copy of the value here.
    pub fn value(&self, objects: &impl Objects) -> Option<Value> {
        self.find(objects)?.value().map(Cow::into_owned)
    }

    /// The type of the value here, also behind the end of a list.
    pub fn ty(&self, objects: &impl Objects) -> Option<Type<'static>> {
        let mut ty = match objects.object(self.object) {
            Some(object) => object.ty(),
            None => objects.taken(self.object)?.ty,
        };
        for step in &self.steps {
            ty = match step {
                Step::Field(index) => ty.field_type(ty.fields().get(usize::from(*index))?),
                Step::Item(_) => ty.inherited_sub_type()?,
            };
        }
        Some(ty)
    }

    /// The place of a field of the record here, by its name with or without `m_`.
    pub fn field(&self, objects: &impl Objects, name: &str) -> Option<Self> {
        let index = self.record(objects)?.ty().field_index(name)?;
        Some(self.then(Step::Field(index as u16)))
    }

    /// What C# has a reference to here: the object that the pointer leads to, or the record itself. `None` when it is null.
    pub fn target(&self, objects: &impl Objects) -> Option<Self> {
        let found = self.find(objects)?;
        match found.record() {
            Some(_) => Some(self.clone()),
            None => found.pointer().map(Self::from),
        }
    }

    /// The object or stored record in a field of the record here.
    pub fn target_in(&self, objects: &impl Objects, field: &str) -> Option<Self> {
        self.field(objects, field)?.target(objects)
    }

    /// The objects or stored records in a list of the record here. A null pointer is `None`.
    pub fn targets_in(&self, objects: &impl Objects, field: &str) -> Vec<Option<Self>> {
        let Some(list) = self.field(objects, field) else { return Vec::new() };
        let count = list.items(objects).map_or(0, Items::len);
        (0..count).map(|index| list.item(index).target(objects)).collect()
    }

    /// The way through the fields as text: `m_transitions[3].m_eventId`.
    pub fn path(&self, objects: &impl Objects) -> Option<String> {
        let mut ty = objects.object(self.object)?.ty();
        let mut text = String::new();
        for step in &self.steps {
            ty = match step {
                Step::Field(index) => {
                    let field = ty.fields().get(usize::from(*index))?;
                    text += if text.is_empty() { "m_" } else { ".m_" };
                    text += &field.name;
                    ty.field_type(field)
                }
                Step::Item(index) => {
                    text += &format!("[{index}]");
                    ty.inherited_sub_type()?
                }
            };
        }
        Some(text)
    }

    /// The place that [`path`](Self::path) names. `None` when the object has no such value.
    pub fn parse(objects: &impl Objects, object: ObjectId, path: &str) -> Option<Self> {
        let mut place = Self::from(object);
        for part in path.split('.').filter(|_| !path.is_empty()) {
            let (name, indices) = part.split_at(part.find('[').unwrap_or(part.len()));
            place = place.field(objects, name)?;
            if !indices.is_empty() {
                for index in indices.strip_prefix('[')?.strip_suffix(']')?.split("][") {
                    place = place.then(Step::Item(index.parse().ok()?));
                }
            }
        }
        place.exists(objects).then_some(place)
    }
}

/// A field by its index in [`Type::fields`].
fn field_at(record: &Record, index: usize) -> Option<&Value> {
    let fields = record.ty().fields();
    if !fields.get(index)?.is_serialized() {
        return None;
    }
    let before = fields[..index].iter().filter(|field| field.is_serialized()).count();
    record.fields().nth(before).map(|(_, value)| value)
}

/// Whether a list always has the same number of elements.
pub fn is_fixed(list: Type) -> bool {
    list.kind() == TypeKind::Array && matches!(list.array_shape(), ArrayShape::Fixed(_))
}

/// A copy of an element.
pub fn item(items: &Items, index: usize) -> Option<Value> {
    Some(match items {
        Items::Bool(v) => (*v.get(index)?).into(),
        Items::I8(v) => (*v.get(index)?).into(),
        Items::U8(v) => (*v.get(index)?).into(),
        Items::I16(v) => (*v.get(index)?).into(),
        Items::U16(v) => (*v.get(index)?).into(),
        Items::I32(v) => (*v.get(index)?).into(),
        Items::U32(v) => (*v.get(index)?).into(),
        Items::I64(v) => (*v.get(index)?).into(),
        Items::U64(v) => (*v.get(index)?).into(),
        Items::F32(v) => (*v.get(index)?).into(),
        Items::Vector4(v) => (*v.get(index)?).into(),
        Items::Records(v) => v.get(index)?.clone().into(),
        Items::Values(v) => v.get(index)?.clone(),
    })
}
