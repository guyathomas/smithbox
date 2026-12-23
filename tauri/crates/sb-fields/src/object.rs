use crate::{FieldError, Result, TypeRef, Value};

/// An object whose fields can be reached by their index in its type's `fields`.
///
/// Only `node_at` and `node_at_mut` are optional: without them, nested values are read and replaced as a whole.
///
/// Something several objects share, or that leads back to the object, as pointers between Havok objects do, must be a
/// plain value such as its index. Searches and copies follow everything else to its end.
pub trait Object {
    fn object_type(&self) -> TypeRef;

    /// `None` if there is no such field.
    fn get_at(&self, index: usize) -> Option<Value>;

    /// Converts the value to the field's type. Changes nothing if that fails.
    fn set_at(&mut self, index: usize, value: Value) -> Result<()>;

    /// What is inside a field, to reach it without copying.
    fn node_at(&self, _index: usize) -> Node<'_> {
        Node::Leaf
    }

    fn node_at_mut(&mut self, _index: usize) -> NodeMut<'_> {
        NodeMut::Leaf
    }
}

/// An object type known when compiling.
pub trait Described: Object {
    fn describe() -> TypeRef;
}

/// The items of an array or list.
pub trait Items {
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn get_item(&self, index: usize) -> Option<Value>;

    fn set_item(&mut self, index: usize, value: Value) -> Result<()>;

    fn node_item(&self, _index: usize) -> Node<'_> {
        Node::Leaf
    }

    fn node_item_mut(&mut self, _index: usize) -> NodeMut<'_> {
        NodeMut::Leaf
    }

    /// Adds an item before the index, or at the end if the index is the length. `None` adds a new default item.
    fn insert_item(&mut self, _index: usize, _value: Option<Value>) -> Result<()> {
        Err(FieldError::FixedLength)
    }

    fn remove_item(&mut self, _index: usize) -> Result<Value> {
        Err(FieldError::FixedLength)
    }
}

/// What a field holds inside.
pub enum Node<'a> {
    /// A plain value, or null.
    Leaf,
    Object(&'a dyn Object),
    Items(&'a dyn Items),
}

pub enum NodeMut<'a> {
    Leaf,
    Object(&'a mut dyn Object),
    Items(&'a mut dyn Items),
}
