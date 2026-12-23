use crate::convert::Convert;
use crate::{FieldError, FieldType, Items, Node, NodeMut, Result, Value};
use sb_io::{Color, Quaternion, Vector2, Vector3, Vector4};

/// A Rust type that can be a field.
pub trait Field {
    fn field_type() -> FieldType
    where
        Self: Sized;

    fn get(&self) -> Value;

    /// Converts the value first. Changes nothing if that fails.
    fn set(&mut self, value: Value) -> Result<()>;

    fn node(&self) -> Node<'_> {
        Node::Leaf
    }

    fn node_mut(&mut self) -> NodeMut<'_> {
        NodeMut::Leaf
    }

    /// The value of an array of these.
    #[doc(hidden)]
    fn collect(items: &[Self]) -> Value
    where
        Self: Sized,
    {
        Value::Array(items.iter().map(Field::get).collect())
    }
}

macro_rules! plain_field {
    ($($type:ty $(, $collect:item)?;)*) => {
        $(impl Field for $type {
            fn field_type() -> FieldType {
                <$type as Convert>::TYPE
            }

            fn get(&self) -> Value {
                self.clone().into()
            }

            fn set(&mut self, value: Value) -> Result<()> {
                *self = Self::convert(value)?;
                Ok(())
            }

            $($collect)?
        })*
    };
}

plain_field! {
    bool; i8; i16; u16; i32; u32; i64; u64; f32; f64; String; Vector2; Vector3; Vector4; Quaternion; Color;
    u8, fn collect(items: &[u8]) -> Value { Value::Bytes(items.to_vec()) };
}

impl<T: Field + Default> Field for Option<T> {
    fn field_type() -> FieldType {
        FieldType::Optional(Box::new(T::field_type()))
    }

    fn get(&self) -> Value {
        self.as_ref().map_or(Value::Null, Field::get)
    }

    fn set(&mut self, value: Value) -> Result<()> {
        *self = match value {
            Value::Null => None,
            value => Some(from_value(value)?),
        };
        Ok(())
    }

    fn node(&self) -> Node<'_> {
        self.as_ref().map_or(Node::Leaf, Field::node)
    }

    fn node_mut(&mut self) -> NodeMut<'_> {
        self.as_mut().map_or(NodeMut::Leaf, Field::node_mut)
    }
}

impl<T: Field> Field for Box<T> {
    fn field_type() -> FieldType {
        T::field_type()
    }

    fn get(&self) -> Value {
        (**self).get()
    }

    fn set(&mut self, value: Value) -> Result<()> {
        (**self).set(value)
    }

    fn node(&self) -> Node<'_> {
        (**self).node()
    }

    fn node_mut(&mut self) -> NodeMut<'_> {
        (**self).node_mut()
    }
}

fn from_value<T: Field + Default>(value: Value) -> Result<T> {
    let mut item = T::default();
    item.set(value)?;
    Ok(item)
}

fn items_from<T: Field + Default>(value: Value) -> Result<Vec<T>> {
    match value {
        Value::Bytes(bytes) => bytes.into_iter().map(|byte| from_value(Value::U8(byte))).collect(),
        Value::Array(items) => items.into_iter().map(from_value).collect(),
        value => Err(FieldError::mismatch(Vec::<T>::field_type(), value)),
    }
}

impl<T: Field + Default, const N: usize> Field for [T; N] {
    fn field_type() -> FieldType {
        FieldType::Array(Box::new(T::field_type()), N)
    }

    fn get(&self) -> Value {
        T::collect(self)
    }

    fn set(&mut self, value: Value) -> Result<()> {
        if value.len() != Some(N) {
            return Err(FieldError::mismatch(Self::field_type(), value));
        }
        for (slot, item) in self.iter_mut().zip(items_from(value)?) {
            *slot = item;
        }
        Ok(())
    }

    fn node(&self) -> Node<'_> {
        Node::Items(self)
    }

    fn node_mut(&mut self) -> NodeMut<'_> {
        NodeMut::Items(self)
    }
}

impl<T: Field + Default> Field for Vec<T> {
    fn field_type() -> FieldType {
        FieldType::List(Box::new(T::field_type()))
    }

    fn get(&self) -> Value {
        T::collect(self)
    }

    fn set(&mut self, value: Value) -> Result<()> {
        *self = items_from(value)?;
        Ok(())
    }

    fn node(&self) -> Node<'_> {
        Node::Items(self)
    }

    fn node_mut(&mut self) -> NodeMut<'_> {
        NodeMut::Items(self)
    }
}

macro_rules! slice_items {
    () => {
        fn len(&self) -> usize {
            self.as_slice().len()
        }

        fn get_item(&self, index: usize) -> Option<Value> {
            self.as_slice().get(index).map(Field::get)
        }

        fn set_item(&mut self, index: usize, value: Value) -> Result<()> {
            let len = Items::len(self);
            self.get_mut(index).ok_or(FieldError::OutOfRange { index, len })?.set(value)
        }

        fn node_item(&self, index: usize) -> Node<'_> {
            self.as_slice().get(index).map_or(Node::Leaf, Field::node)
        }

        fn node_item_mut(&mut self, index: usize) -> NodeMut<'_> {
            self.get_mut(index).map_or(NodeMut::Leaf, Field::node_mut)
        }
    };
}

impl<T: Field + Default, const N: usize> Items for [T; N] {
    slice_items!();
}

impl<T: Field + Default> Items for Vec<T> {
    slice_items!();

    fn insert_item(&mut self, index: usize, value: Option<Value>) -> Result<()> {
        if index > self.as_slice().len() {
            return Err(FieldError::OutOfRange { index, len: self.as_slice().len() });
        }
        let item = value.map_or_else(|| Ok(T::default()), from_value)?;
        self.insert(index, item);
        Ok(())
    }

    fn remove_item(&mut self, index: usize) -> Result<Value> {
        if index >= self.as_slice().len() {
            return Err(FieldError::OutOfRange { index, len: self.as_slice().len() });
        }
        Ok(self.remove(index).get())
    }
}

/// For the macros: a descriptor whose default is the value the field has in a new object.
#[doc(hidden)]
pub fn field_desc_of<T: Field>(
    new: &T,
    name: &'static str,
    access: crate::Access,
    attributes: Vec<crate::Attribute>,
) -> crate::FieldDesc {
    crate::FieldDesc { name: name.into(), ty: T::field_type(), default: new.get(), attributes, access }
}
