use crate::convert::Convert;
use crate::{FieldDesc, FieldError, FieldPath, FieldType, Items, Node, NodeMut, Object, ObjectValue, Result, Step};
use crate::{TypeRef, Value};

/// How deep a comparison looks into nested objects; anything deeper is compared as a whole.
const MAX_DEPTH: usize = 8;

/// The value at a path such as `EntityData.EntityID`, `EntityGroupIDs[3]` or `Position.X`.
pub fn get(object: &dyn Object, path: &str) -> Result<Value> {
    path.parse::<FieldPath>()?.get(object)
}

/// Sets the value at a path, converted to the field's type, and returns the one it replaces. Changes nothing if it
/// fails.
pub fn set(object: &mut dyn Object, path: &str, value: Value) -> Result<Value> {
    path.parse::<FieldPath>()?.set(object, value)
}

/// Adds an item to the list at a path, before the item at the index or at the end. `None` adds a new default item.
pub fn insert(object: &mut dyn Object, path: &str, index: usize, value: Option<Value>) -> Result<()> {
    path.parse::<FieldPath>()?.insert(object, index, value)
}

/// Removes an item from the list at a path.
pub fn remove(object: &mut dyn Object, path: &str, index: usize) -> Result<Value> {
    path.parse::<FieldPath>()?.remove(object, index)
}

impl FieldPath {
    pub fn get(&self, object: &dyn Object) -> Result<Value> {
        let mut node = Node::Object(object);
        for (i, step) in self.steps().iter().enumerate() {
            let rest = &self.steps()[i + 1..];
            let (value, next): (Option<Value>, Node) = match (node, step) {
                (Node::Object(object), Step::Field(name)) => {
                    let index = field_index(&object.object_type(), name)?;
                    match object.node_at(index) {
                        next @ (Node::Object(_) | Node::Items(_)) if !rest.is_empty() => (None, next),
                        _ => (object.get_at(index), Node::Leaf),
                    }
                }
                (Node::Items(items), Step::Index(index)) => {
                    if *index >= items.len() {
                        return Err(FieldError::OutOfRange { index: *index, len: items.len() });
                    }
                    match items.node_item(*index) {
                        next @ (Node::Object(_) | Node::Items(_)) if !rest.is_empty() => (None, next),
                        _ => (items.get_item(*index), Node::Leaf),
                    }
                }
                _ => return Err(self.absent()),
            };
            if let Some(value) = value {
                return follow(value, rest).ok_or_else(|| self.absent())?;
            }
            node = next;
        }
        Err(self.absent())
    }

    /// What is at the end, without a copy of it. `None` where there is no such field or entry, and where only a copy could
    /// tell.
    pub fn node<'a>(&self, object: &'a dyn Object) -> Option<Node<'a>> {
        let mut node = Node::Object(object);
        for step in self.steps() {
            node = match (node, step) {
                (Node::Object(object), Step::Field(name)) => {
                    object.node_at(field_index(&object.object_type(), name).ok()?)
                }
                (Node::Items(items), Step::Index(index)) if *index < items.len() => items.node_item(*index),
                _ => return None,
            };
        }
        Some(node)
    }

    pub fn set(&self, object: &mut dyn Object, value: Value) -> Result<Value> {
        self.edit(object, |target| match target {
            Target::Field(object, index) => {
                let old = object.get_at(index).unwrap_or_default();
                object.set_at(index, value)?;
                Ok(old)
            }
            Target::Item(items, index) => {
                let old = items.get_item(index);
                items.set_item(index, value)?;
                Ok(old.unwrap_or_default())
            }
            Target::Inside(inside, step) => match step {
                Step::Field(name) => match inside {
                    Value::Object(object) => {
                        let index = field_index(&object.ty, name)?;
                        let value = object.ty.fields[index].ty.convert(value)?;
                        Ok(std::mem::replace(&mut object.fields[index], value))
                    }
                    inside => {
                        let old = inside.component(name).ok_or_else(|| self.absent())?;
                        inside.set_component(name, value)?;
                        Ok(old)
                    }
                },
                Step::Index(index) => {
                    let len = inside.len().ok_or_else(|| self.absent())?;
                    let old = inside.item(*index).ok_or(FieldError::OutOfRange { index: *index, len })?;
                    match inside {
                        Value::Bytes(bytes) => bytes[*index] = u8::convert(value)?,
                        Value::Array(items) => items[*index] = value,
                        _ => {}
                    }
                    Ok(old)
                }
            },
        })
    }

    pub fn insert(&self, object: &mut dyn Object, index: usize, value: Option<Value>) -> Result<()> {
        self.edit_items(object, |items, element| {
            let value = match (value, element) {
                (None, Some(element)) => Some(element.default_value()),
                (value, _) => value,
            };
            items.insert_item(index, value).map(|()| Value::Null)
        })?;
        Ok(())
    }

    pub fn remove(&self, object: &mut dyn Object, index: usize) -> Result<Value> {
        self.edit_items(object, |items, _| items.remove_item(index))
    }

    fn edit_items(
        &self,
        object: &mut dyn Object,
        edit: impl FnOnce(&mut dyn Items, Option<&FieldType>) -> Result<Value>,
    ) -> Result<Value> {
        let nested = self.element_type(object);
        self.edit(object, |target| {
            let (node, whole, element) = match target {
                Target::Field(object, index) => {
                    if let NodeMut::Items(items) = object.node_at_mut(index) {
                        return edit(items, None);
                    }
                    let mut value = object.get_at(index).unwrap_or_default();
                    let element = object.object_type().fields[index].ty.element().cloned();
                    let result = edit(value_items(&mut value).ok_or_else(|| self.absent())?, element.as_ref())?;
                    object.set_at(index, value)?;
                    return Ok(result);
                }
                Target::Item(items, index) => (items.node_item_mut(index), None, None),
                Target::Inside(value, step) => (NodeMut::Leaf, Some((value, step)), None::<FieldType>),
            };
            match (node, whole) {
                (NodeMut::Items(items), _) => edit(items, element.as_ref()),
                (_, Some((Value::Object(object), Step::Field(name)))) => {
                    let index = field_index(&object.ty, name)?;
                    let element = object.ty.fields[index].ty.element().cloned();
                    edit(value_items(&mut object.fields[index]).ok_or_else(|| self.absent())?, element.as_ref())
                }
                (_, Some((Value::Array(lists), Step::Index(index)))) => {
                    let len = lists.len();
                    let list = lists.get_mut(*index).ok_or(FieldError::OutOfRange { index: *index, len })?;
                    edit(value_items(list).ok_or_else(|| self.absent())?, nested.as_ref())
                }
                _ => Err(self.absent()),
            }
        })
    }

    /// The type of the items of the list at the path, if the types alone say it.
    fn element_type(&self, object: &dyn Object) -> Option<FieldType> {
        let mut ty = FieldType::Object(object.object_type());
        for step in self.steps() {
            ty = match step {
                Step::Field(name) => match ty.required() {
                    FieldType::Object(desc) => desc.field(name)?.ty.clone(),
                    _ => return None,
                },
                Step::Index(_) => ty.element()?.clone(),
            };
        }
        ty.element().cloned()
    }

    /// Runs an edit on whatever holds the last step.
    fn edit(&self, object: &mut dyn Object, edit: impl FnOnce(Target) -> Result<Value>) -> Result<Value> {
        let mut node = NodeMut::Object(object);
        for (i, step) in self.steps().iter().enumerate() {
            let rest = &self.steps()[i + 1..];
            node = match (node, step) {
                (NodeMut::Object(object), Step::Field(name)) => {
                    let index = field_index(&object.object_type(), name)?;
                    if rest.is_empty() {
                        return edit(Target::Field(object, index));
                    }
                    // Looked at first, as the borrow checker can't give the object back from a leaf
                    if matches!(object.node_at(index), Node::Leaf) {
                        let mut value = object.get_at(index).unwrap_or_default();
                        let result = self.edit_inside(&mut value, rest, edit)?;
                        object.set_at(index, value)?;
                        return Ok(result);
                    }
                    object.node_at_mut(index)
                }
                (NodeMut::Items(items), Step::Index(index)) => {
                    if *index >= items.len() {
                        return Err(FieldError::OutOfRange { index: *index, len: items.len() });
                    }
                    if rest.is_empty() {
                        return edit(Target::Item(items, *index));
                    }
                    if matches!(items.node_item(*index), Node::Leaf) {
                        let mut value = items.get_item(*index).unwrap_or_default();
                        let result = self.edit_inside(&mut value, rest, edit)?;
                        items.set_item(*index, value)?;
                        return Ok(result);
                    }
                    items.node_item_mut(*index)
                }
                _ => return Err(self.absent()),
            };
        }
        Err(self.absent())
    }

    fn edit_inside(
        &self,
        value: &mut Value,
        steps: &[Step],
        edit: impl FnOnce(Target) -> Result<Value>,
    ) -> Result<Value> {
        let Some((last, steps)) = steps.split_last() else { return Err(self.absent()) };
        let mut value = value;
        for step in steps {
            let next = match (value, step) {
                (Value::Object(object), Step::Field(name)) => {
                    let index = field_index(&object.ty, name)?;
                    object.fields.get_mut(index)
                }
                (Value::Array(items), Step::Index(index)) => {
                    let len = items.len();
                    Some(items.get_mut(*index).ok_or(FieldError::OutOfRange { index: *index, len })?)
                }
                _ => None,
            };
            value = next.ok_or_else(|| self.absent())?;
        }
        edit(Target::Inside(value, last))
    }

    fn absent(&self) -> FieldError {
        FieldError::Absent(self.to_string())
    }
}

/// What an edit applies to.
enum Target<'a> {
    Field(&'a mut dyn Object, usize),
    Item(&'a mut dyn Items, usize),
    /// Part of a value that is written back as a whole afterwards.
    Inside(&'a mut Value, &'a Step),
}

fn field_index(ty: &TypeRef, name: &str) -> Result<usize> {
    ty.position(name)
        .ok_or_else(|| FieldError::UnknownField { type_name: ty.name.to_string(), field: name.to_string() })
}

/// Follows the steps into a value. `None` if there is nothing there.
fn follow(mut value: Value, steps: &[Step]) -> Option<Result<Value>> {
    for step in steps {
        value = match (value, step) {
            (Value::Object(mut object), Step::Field(name)) => match field_index(&object.ty, name) {
                Ok(index) => object.fields.swap_remove(index),
                Err(error) => return Some(Err(error)),
            },
            (value, Step::Field(name)) => value.component(name)?,
            (value, Step::Index(index)) => {
                let len = value.len()?;
                match value.item(*index) {
                    Some(item) => item,
                    None => return Some(Err(FieldError::OutOfRange { index: *index, len })),
                }
            }
        };
    }
    Some(Ok(value))
}

fn value_items(value: &mut Value) -> Option<&mut dyn Items> {
    match value {
        Value::Bytes(bytes) => Some(bytes),
        Value::Array(items) => Some(items),
        _ => None,
    }
}

/// Lets the items of an array value be added and removed like those of a list.
impl Items for Vec<Value> {
    fn len(&self) -> usize {
        self.as_slice().len()
    }

    fn get_item(&self, index: usize) -> Option<Value> {
        self.get(index).cloned()
    }

    fn set_item(&mut self, index: usize, value: Value) -> Result<()> {
        let len = self.as_slice().len();
        *self.get_mut(index).ok_or(FieldError::OutOfRange { index, len })? = value;
        Ok(())
    }

    fn insert_item(&mut self, index: usize, value: Option<Value>) -> Result<()> {
        if index > self.as_slice().len() {
            return Err(FieldError::OutOfRange { index, len: self.as_slice().len() });
        }
        self.insert(index, value.unwrap_or_default());
        Ok(())
    }

    fn remove_item(&mut self, index: usize) -> Result<Value> {
        if index >= self.as_slice().len() {
            return Err(FieldError::OutOfRange { index, len: self.as_slice().len() });
        }
        Ok(self.remove(index))
    }
}

impl FieldType {
    /// What a new object or list item of this type starts with.
    pub fn default_value(&self) -> Value {
        match self {
            Self::Bool => Value::Bool(false),
            Self::I8 => Value::I8(0),
            Self::U8 => Value::U8(0),
            Self::I16 => Value::I16(0),
            Self::U16 => Value::U16(0),
            Self::I32 => Value::I32(0),
            Self::U32 => Value::U32(0),
            Self::I64 => Value::I64(0),
            Self::U64 => Value::U64(0),
            Self::F32 => Value::F32(0.0),
            Self::F64 => Value::F64(0.0),
            Self::String => Value::String(String::new()),
            Self::Vector2 => Value::Vector2(Default::default()),
            Self::Vector3 => Value::Vector3(Default::default()),
            Self::Vector4 => Value::Vector4(Default::default()),
            Self::Quaternion => Value::Quaternion(Default::default()),
            Self::Color => Value::Color(Default::default()),
            Self::Enum(ty) => {
                let first = ty.options.first().map_or(0, |option| option.value);
                crate::EnumValue { ty: ty.clone(), value: if ty.accepts(0) { 0 } else { first } }.into()
            }
            Self::Array(element, len) if **element == Self::U8 => Value::Bytes(vec![0; *len]),
            Self::Array(element, len) => Value::Array(vec![element.default_value(); *len]),
            Self::List(element) if **element == Self::U8 => Value::Bytes(Vec::new()),
            Self::List(_) => Value::Array(Vec::new()),
            Self::Object(ty) => ObjectValue::new(ty.clone()).into(),
            Self::AnyOf(_, types) => types.first().map_or(Value::Null, |ty| ObjectValue::new(ty.clone()).into()),
            Self::Optional(_) => Value::Null,
        }
    }
}

/// A copy of an object's fields, hidden ones included.
pub fn snapshot(object: &dyn Object) -> ObjectValue {
    let ty = object.object_type();
    let fields = (0..ty.fields.len()).map(|index| object.get_at(index).unwrap_or_default()).collect();
    ObjectValue { ty, fields }
}

/// Sets every field of an object from a copy of one of the same type. Changes nothing if a value doesn't fit.
pub fn assign(object: &mut dyn Object, value: &ObjectValue) -> Result<()> {
    let ty = object.object_type();
    if value.ty != ty || value.fields.len() != ty.fields.len() {
        return Err(FieldError::mismatch(&ty.name, &value.ty.name));
    }
    let values = ty.fields.iter().zip(&value.fields).map(|(field, value)| field.ty.convert(value.clone()));
    let mut before = Vec::with_capacity(ty.fields.len());
    for (index, value) in values.collect::<Result<Vec<_>>>()?.into_iter().enumerate() {
        let old = object.get_at(index);
        if let Err(error) = object.set_at(index, value) {
            // An object can refuse a value that its field type allows
            for (index, old) in before.into_iter().enumerate() {
                if let Some(old) = old {
                    object.set_at(index, old)?;
                }
            }
            return Err(error);
        }
        before.push(old);
    }
    Ok(())
}

/// Copies every field that both objects have under the same name, for changing an object into one of another type.
/// Fields whose value the other type can't hold keep what they had.
pub fn copy_matching(from: &dyn Object, to: &mut dyn Object) {
    let source = from.object_type();
    let target = to.object_type();
    for (index, field) in source.visible() {
        if let (Some(position), Some(value)) = (target.position(&field.name), from.get_at(index)) {
            // An error means the two types use the name for different things
            let _ = to.set_at(position, value);
        }
    }
}

/// Calls the visitor with every plain value in an object: its path, the field it belongs to and the value. Hidden
/// fields are left out.
pub fn walk(object: &dyn Object, visit: &mut dyn FnMut(&FieldPath, &FieldDesc, Value)) {
    walk_object(object, &mut FieldPath::default(), visit);
}

type Visitor<'a> = dyn FnMut(&FieldPath, &FieldDesc, Value) + 'a;

fn walk_object(object: &dyn Object, path: &mut FieldPath, visit: &mut Visitor) {
    let ty = object.object_type();
    for (index, field) in ty.visible() {
        path.push(Step::Field(field.name.to_string()));
        walk_node(object.node_at(index), &|| object.get_at(index), field, path, visit);
        path.pop();
    }
}

fn walk_node(
    node: Node,
    value: &dyn Fn() -> Option<Value>,
    field: &FieldDesc,
    path: &mut FieldPath,
    visit: &mut Visitor,
) {
    match node {
        Node::Object(object) => walk_object(object, path, visit),
        Node::Items(items) => {
            for index in 0..items.len() {
                path.push(Step::Index(index));
                walk_node(items.node_item(index), &|| items.get_item(index), field, path, visit);
                path.pop();
            }
        }
        Node::Leaf => walk_value(value().unwrap_or_default(), field, path, visit),
    }
}

/// Goes through values that an object only gives as a whole.
fn walk_value(value: Value, field: &FieldDesc, path: &mut FieldPath, visit: &mut Visitor) {
    if let Value::Object(object) = &value {
        return walk_object(&**object, path, visit);
    }
    let Some(len) = value.len() else { return visit(path, field, value) };
    for (index, item) in (0..len).filter_map(|index| Some((index, value.item(index)?))) {
        path.push(Step::Index(index));
        walk_value(item, field, path, visit);
        path.pop();
    }
}

/// A value that differs between two objects.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub path: FieldPath,
    pub left: Value,
    pub right: Value,
}

/// The values that differ, up to `max`. Lists of different lengths, objects of different types and anything absent on
/// one side differ as a whole. Hidden fields are left out.
pub fn diff(left: &dyn Object, right: &dyn Object, max: usize) -> Vec<Difference> {
    let mut diff = Diff { path: FieldPath::default(), found: Vec::new(), max };
    diff.objects(left, right, 0);
    diff.found
}

struct Diff {
    path: FieldPath,
    found: Vec<Difference>,
    max: usize,
}

impl Diff {
    fn objects(&mut self, left: &dyn Object, right: &dyn Object, depth: usize) {
        let ty = left.object_type();
        if ty != right.object_type() {
            self.add(snapshot(left).into(), snapshot(right).into());
            return;
        }
        for (index, field) in ty.visible() {
            if self.found.len() >= self.max {
                return;
            }
            self.path.push(Step::Field(field.name.to_string()));
            let whole = |object: &dyn Object| object.get_at(index).unwrap_or_default();
            self.nodes(left.node_at(index), right.node_at(index), &|| (whole(left), whole(right)), depth);
            self.path.pop();
        }
    }

    fn nodes(&mut self, left: Node, right: Node, whole: &dyn Fn() -> (Value, Value), depth: usize) {
        match (left, right) {
            (Node::Object(left), Node::Object(right))
                if depth < MAX_DEPTH && left.object_type() == right.object_type() =>
            {
                self.objects(left, right, depth + 1);
            }
            (Node::Items(left), Node::Items(right)) if depth < MAX_DEPTH && left.len() == right.len() => {
                for index in 0..left.len() {
                    if self.found.len() >= self.max {
                        return;
                    }
                    self.path.push(Step::Index(index));
                    let item = |items: &dyn Items| items.get_item(index).unwrap_or_default();
                    self.nodes(left.node_item(index), right.node_item(index), &|| (item(left), item(right)), depth + 1);
                    self.path.pop();
                }
            }
            _ => {
                let (left, right) = whole();
                self.values(left, right, depth);
            }
        }
    }

    /// Compares values that the objects only give as a whole.
    fn values(&mut self, left: Value, right: Value, depth: usize) {
        match (&left, &right) {
            (Value::Object(a), Value::Object(b)) if depth < MAX_DEPTH && a.ty == b.ty => {
                self.objects(&**a, &**b, depth + 1);
            }
            _ if depth < MAX_DEPTH && left.len().is_some() && left.len() == right.len() => {
                for index in 0..left.len().unwrap_or_default() {
                    if self.found.len() >= self.max {
                        return;
                    }
                    self.path.push(Step::Index(index));
                    self.values(left.item(index).unwrap_or_default(), right.item(index).unwrap_or_default(), depth + 1);
                    self.path.pop();
                }
            }
            _ => self.add(left, right),
        }
    }

    fn add(&mut self, left: Value, right: Value) {
        if left != right && self.found.len() < self.max {
            self.found.push(Difference { path: self.path.clone(), left, right });
        }
    }
}
