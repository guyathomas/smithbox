//! Havok objects as data: each holds its registry type and a value per field, instead of being a class of its own.
//!
//! Objects that are pointed to live in an [`ObjectGraph`] and refer to each other by [`ObjectId`], so shared and
//! circular references survive. Records stored in place (struct members, array elements) are part of their owner.

use crate::reflection::{ArrayShape, IntStorage, Type, TypeKind, TypeRegistry};
use sb_io::{Error, Quaternion, Result, Vector4};
use std::sync::Arc;

/// An object of an [`ObjectGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId(pub u32);

/// A field's value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    /// A signed integer or enum of any width.
    Int(i64),
    /// An unsigned integer or enum of any width.
    UInt(u64),
    /// Also half floats, which are the top 16 bits of a float.
    Float(f32),
    Double(f64),
    /// Strings that share one allocation are written once by the tagfile dialects that store equal strings apart, so a
    /// file whose strings were shared keeps sharing exactly those.
    String(Option<Arc<str>>),
    Pointer(Option<ObjectId>),
    /// What a pointer to something other than an object points at (AC6's ACL-compressed animations have one to an
    /// array). Files that hold any can be read, but not written: the C# library can't either.
    PointedValues(Box<Items>),
    Vector4(Vector4),
    Quaternion(Quaternion),
    /// Rows. The fourth column is padding, but is kept.
    Matrix3(Box<[Vector4; 3]>),
    Matrix4(Box<[Vector4; 4]>),
    Record(Box<Record>),
    Array(Box<Array>),
    /// Holds nothing: the property bag's only field isn't serialized.
    PropertyBag,
    /// The bytes of a member that isn't serialized, or none when they are all zero. Files hold some anyway (DeS keeps
    /// a subpart's material stride in one), and packfiles write them back.
    Unserialized(Box<[u8]>),
}

/// An array of any kind: hkArray and its relatives, and T\[N\].
#[derive(Debug, Clone, PartialEq)]
pub struct Array {
    pub items: Items,
    /// The capacity and flags word an hkArray had in a packfile. Written back while the capacity still is the count
    /// (Havok 5.5 sets 0x40000000 on some).
    pub flags: Option<u32>,
}

/// Array elements, packed for the types large arrays have.
#[derive(Debug, Clone, PartialEq)]
pub enum Items {
    Bool(Vec<bool>),
    I8(Vec<i8>),
    U8(Vec<u8>),
    I16(Vec<i16>),
    U16(Vec<u16>),
    I32(Vec<i32>),
    U32(Vec<u32>),
    I64(Vec<i64>),
    U64(Vec<u64>),
    F32(Vec<f32>),
    Vector4(Vec<Vector4>),
    Records(Vec<Record>),
    /// Every other type: pointers, strings, matrices, arrays.
    Values(Vec<Value>),
}

/// Runs an expression with the vector of whichever variant it is.
macro_rules! for_items {
    ($items:expr, $vec:ident => $body:expr) => {
        match $items {
            Items::Bool($vec) => $body,
            Items::I8($vec) => $body,
            Items::U8($vec) => $body,
            Items::I16($vec) => $body,
            Items::U16($vec) => $body,
            Items::I32($vec) => $body,
            Items::U32($vec) => $body,
            Items::I64($vec) => $body,
            Items::U64($vec) => $body,
            Items::F32($vec) => $body,
            Items::Vector4($vec) => $body,
            Items::Records($vec) => $body,
            Items::Values($vec) => $body,
        }
    };
}

/// A type array elements can be used as.
pub trait Element: Sized {
    fn slice(items: &Items) -> Option<&[Self]>;
    fn vec(items: &mut Items) -> Option<&mut Vec<Self>>;
    fn wrap(values: Vec<Self>) -> Items;
}

macro_rules! element {
    ($($type:ty => $variant:ident),*) => {
        $(impl Element for $type {
            fn slice(items: &Items) -> Option<&[Self]> {
                match items {
                    Items::$variant(values) => Some(values),
                    _ => None,
                }
            }

            fn vec(items: &mut Items) -> Option<&mut Vec<Self>> {
                match items {
                    Items::$variant(values) => Some(values),
                    _ => None,
                }
            }

            fn wrap(values: Vec<Self>) -> Items {
                Items::$variant(values)
            }
        })*
    };
}

element!(bool => Bool, i8 => I8, u8 => U8, i16 => I16, u16 => U16, i32 => I32, u32 => U32, i64 => I64, u64 => U64,
    f32 => F32, Vector4 => Vector4, Record => Records, Value => Values);

impl Items {
    /// No elements, in the form the element type has.
    pub fn empty(element: Type) -> Self {
        match element.kind() {
            TypeKind::Bool => Self::Bool(Vec::new()),
            TypeKind::Int => match element.int_storage() {
                IntStorage::I8 => Self::I8(Vec::new()),
                IntStorage::U8 => Self::U8(Vec::new()),
                IntStorage::I16 => Self::I16(Vec::new()),
                IntStorage::U16 => Self::U16(Vec::new()),
                IntStorage::I32 => Self::I32(Vec::new()),
                IntStorage::U32 => Self::U32(Vec::new()),
                IntStorage::I64 => Self::I64(Vec::new()),
                IntStorage::U64 => Self::U64(Vec::new()),
            },
            TypeKind::Float if !element.is_double() => Self::F32(Vec::new()),
            TypeKind::Record => Self::Records(Vec::new()),
            TypeKind::Array if element.array_shape() == ArrayShape::Vector4 => Self::Vector4(Vec::new()),
            _ => Self::Values(Vec::new()),
        }
    }

    /// A number of default elements.
    fn defaults(element: Type<'static>, count: usize) -> Self {
        let mut items = Self::empty(element);
        match &mut items {
            Self::Records(records) => records.resize_with(count, || Record::of(element)),
            Self::Values(values) => values.resize_with(count, || Value::default_of(element)),
            Self::Bool(values) => values.resize(count, false),
            Self::I8(values) => values.resize(count, 0),
            Self::U8(values) => values.resize(count, 0),
            Self::I16(values) => values.resize(count, 0),
            Self::U16(values) => values.resize(count, 0),
            Self::I32(values) => values.resize(count, 0),
            Self::U32(values) => values.resize(count, 0),
            Self::I64(values) => values.resize(count, 0),
            Self::U64(values) => values.resize(count, 0),
            Self::F32(values) => values.resize(count, 0.0),
            Self::Vector4(values) => values.resize(count, Vector4::default()),
        }
        items
    }

    pub fn len(&self) -> usize {
        for_items!(self, values => values.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether both hold elements of the same form.
    fn same_form(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }

    pub(crate) fn coerce(mut self, element: Type<'static>) -> Result<Self, String> {
        let empty = Self::empty(element);
        if !self.same_form(&empty) {
            // Nothing tells what an empty list was meant to hold
            return if self.is_empty() { Ok(empty) } else { Err(format!("elements of another type than {element}")) };
        }
        match &mut self {
            Self::Records(records) => records.iter_mut().try_for_each(|r| r.retype(element))?,
            Self::Values(values) => {
                for value in values {
                    *value = std::mem::take(value).coerce(element)?;
                }
            }
            _ => {}
        }
        Ok(self)
    }
}

impl Array {
    pub fn new(items: Items) -> Self {
        Self { items, flags: None }
    }
}

impl Default for Value {
    fn default() -> Self {
        Self::Pointer(None)
    }
}

impl Value {
    /// The value a field has in a new object: zeroes, null pointers and strings, empty arrays, and new records.
    pub fn default_of(ty: Type<'static>) -> Self {
        let zero = Vector4::default();
        match ty.kind() {
            TypeKind::Bool => Self::Bool(false),
            TypeKind::Int if ty.format & 0x200 != 0 => Self::Int(0),
            TypeKind::Int => Self::UInt(0),
            TypeKind::Float if ty.is_double() => Self::Double(0.0),
            TypeKind::Float => Self::Float(0.0),
            TypeKind::String => Self::String(None),
            TypeKind::Pointer => Self::Pointer(None),
            TypeKind::Record => Self::Record(Box::new(Record::of(ty))),
            TypeKind::Array => match ty.array_shape() {
                ArrayShape::Vector4 => Self::Vector4(zero),
                ArrayShape::Quaternion => Self::Quaternion(Quaternion::default()),
                ArrayShape::Matrix3 => Self::Matrix3(Box::new([zero; 3])),
                ArrayShape::Matrix4 => Self::Matrix4(Box::new([zero; 4])),
                ArrayShape::Any => Self::Pointer(None),
                ArrayShape::PropertyBag => Self::PropertyBag,
                shape => {
                    let count = if let ArrayShape::Fixed(count) = shape { count } else { 0 };
                    let items =
                        ty.inherited_sub_type().map_or(Items::Values(Vec::new()), |e| Items::defaults(e, count));
                    Self::Array(Box::new(Array::new(items)))
                }
            },
            // No engine reads or writes these
            TypeKind::Void | TypeKind::Opaque | TypeKind::Unknown => Self::Unserialized(Box::default()),
        }
    }

    /// The value as a field of the type holds it, or what is wrong with it.
    fn coerce(self, ty: Type<'static>) -> Result<Self, String> {
        let shape = if ty.kind() == TypeKind::Array { ty.array_shape() } else { ArrayShape::Unsupported };
        match (ty.kind(), self) {
            (TypeKind::Bool, value @ Self::Bool(_))
            | (TypeKind::String, value @ Self::String(_))
            | (TypeKind::Pointer, value @ Self::Pointer(_)) => Ok(value),
            (TypeKind::Int, Self::Int(value)) => int_value(ty, value.into()),
            (TypeKind::Int, Self::UInt(value)) => int_value(ty, value.into()),
            (TypeKind::Float, Self::Float(value)) if ty.is_double() => Ok(Self::Double(value.into())),
            (TypeKind::Float, Self::Double(value)) if !ty.is_double() => Ok(Self::Float(value as f32)),
            (TypeKind::Float, value @ (Self::Float(_) | Self::Double(_))) => Ok(value),
            (TypeKind::Record, Self::Record(mut record)) => {
                record.retype(ty)?;
                Ok(Self::Record(record))
            }
            (TypeKind::Array, value) => match (shape, value) {
                (ArrayShape::Vector4, value @ Self::Vector4(_))
                | (ArrayShape::Quaternion, value @ Self::Quaternion(_))
                | (ArrayShape::Matrix3, value @ Self::Matrix3(_))
                | (ArrayShape::Matrix4, value @ Self::Matrix4(_))
                | (ArrayShape::Any, value @ Self::Pointer(_))
                | (ArrayShape::PropertyBag, value @ Self::PropertyBag) => Ok(value),
                (_, Self::Array(array)) => {
                    let Array { items, flags } = *array;
                    if let ArrayShape::Fixed(count) = shape {
                        if items.len() != count {
                            return Err(format!("{} elements, but it holds {count}", items.len()));
                        }
                    }
                    let items = match ty.inherited_sub_type() {
                        Some(element) => items.coerce(element)?,
                        None if items.is_empty() => items,
                        None => return Err("elements, but it has no element type".to_owned()),
                    };
                    Ok(Self::Array(Box::new(Array { items, flags })))
                }
                (_, value) => Err(value.describe().to_owned()),
            },
            (_, value) => Err(value.describe().to_owned()),
        }
    }

    pub(crate) fn describe(&self) -> &'static str {
        match self {
            Self::Bool(_) => "a boolean",
            Self::Int(_) | Self::UInt(_) => "an integer",
            Self::Float(_) | Self::Double(_) => "a float",
            Self::String(_) => "a string",
            Self::Pointer(_) => "a pointer",
            Self::PointedValues(_) => "a pointer to values that aren't objects",
            Self::Vector4(_) => "a vector",
            Self::Quaternion(_) => "a quaternion",
            Self::Matrix3(_) | Self::Matrix4(_) => "a matrix",
            Self::Record(_) => "a record",
            Self::Array(_) => "an array",
            Self::PropertyBag => "a property bag",
            Self::Unserialized(_) => "nothing that is serialized",
        }
    }
}

fn int_value(ty: Type, value: i128) -> Result<Value, String> {
    let bits = ty.int_storage().size() as u32 * 8;
    let signed = ty.format & 0x200 != 0;
    let (min, max) =
        if signed { (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1) } else { (0, (1i128 << bits) - 1) };
    if value < min || value > max {
        return Err(format!("{value}, which is not between {min} and {max}"));
    }
    Ok(if signed { Value::Int(value as i64) } else { Value::UInt(value as u64) })
}

macro_rules! value_from {
    ($($type:ty => |$v:ident| $value:expr),* $(,)?) => {
        $(impl From<$type> for Value {
            fn from($v: $type) -> Self {
                $value
            }
        })*
    };
}

value_from! {
    bool => |v| Self::Bool(v),
    i8 => |v| Self::Int(v.into()),
    i16 => |v| Self::Int(v.into()),
    i32 => |v| Self::Int(v.into()),
    i64 => |v| Self::Int(v),
    u8 => |v| Self::UInt(v.into()),
    u16 => |v| Self::UInt(v.into()),
    u32 => |v| Self::UInt(v.into()),
    u64 => |v| Self::UInt(v),
    f32 => |v| Self::Float(v),
    f64 => |v| Self::Double(v),
    &str => |v| Self::String(Some(v.into())),
    String => |v| Self::String(Some(v.into())),
    Arc<str> => |v| Self::String(Some(v)),
    Option<&str> => |v| Self::String(v.map(Into::into)),
    ObjectId => |v| Self::Pointer(Some(v)),
    Option<ObjectId> => |v| Self::Pointer(v),
    Vector4 => |v| Self::Vector4(v),
    Quaternion => |v| Self::Quaternion(v),
    [Vector4; 3] => |v| Self::Matrix3(Box::new(v)),
    [Vector4; 4] => |v| Self::Matrix4(Box::new(v)),
    Record => |v| Self::Record(Box::new(v)),
}

impl<T: Element> From<Vec<T>> for Value {
    fn from(values: Vec<T>) -> Self {
        Self::Array(Box::new(Array::new(T::wrap(values))))
    }
}

/// The fields of an object, or of a struct stored in place.
#[derive(Clone, PartialEq)]
pub struct Record {
    ty: Type<'static>,
    /// One per field of the type, inherited ones first.
    values: Box<[Value]>,
}

impl std::fmt::Debug for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} ", self.ty)?;
        f.debug_map().entries(self.fields()).finish()
    }
}

macro_rules! getters {
    ($($(#[$doc:meta])* $name:ident -> $type:ty, $wanted:literal: $($pattern:pat => $value:expr),+;)*) => {
        $($(#[$doc])*
        pub fn $name(&self, field: &str) -> Result<$type> {
            match self.value(field)? {
                $($pattern => Ok($value),)+
                other => Err(self.wrong_type(field, other.describe(), $wanted)),
            }
        })*
    };
}

impl Record {
    /// A record with default values.
    pub fn new(ty: Type<'static>) -> Result<Self> {
        if ty.kind() != TypeKind::Record {
            return Err(Error::invalid_operation(format!("{ty} is not a class.")));
        }
        Ok(Self::of(ty))
    }

    fn of(ty: Type<'static>) -> Self {
        let default = |field: &crate::reflection::Member| {
            if field.is_serialized() {
                Value::default_of(ty.field_type(field))
            } else {
                Value::Unserialized(Box::default())
            }
        };
        Self { ty, values: ty.fields().iter().map(default).collect() }
    }

    /// The values must be one per field, of the fields' types.
    pub(crate) fn from_values(ty: Type<'static>, values: Vec<Value>) -> Self {
        debug_assert_eq!(ty.fields().len(), values.len());
        Self { ty, values: values.into() }
    }

    pub fn ty(&self) -> Type<'static> {
        self.ty
    }

    pub(crate) fn values(&self) -> &[Value] {
        &self.values
    }

    /// The serialized fields with their names, inherited ones first.
    pub fn fields(&self) -> impl Iterator<Item = (&'static str, &Value)> {
        let fields = self.ty.fields().iter().zip(&self.values);
        fields.filter(|(field, _)| field.is_serialized()).map(|(field, value)| (&*field.name, value))
    }

    /// Makes the record one of an equal type: the same type, or a copy of it with the same number of fields.
    pub(crate) fn retype(&mut self, ty: Type<'static>) -> Result<(), String> {
        if self.ty != ty {
            return Err(format!("a {}", self.ty));
        }
        if self.values.len() != ty.fields().len() {
            return Err(format!("a different copy of {ty}"));
        }
        self.ty = ty;
        Ok(())
    }

    /// The value of a field, by its Havok name (`namedVariants`) or its C# one (`m_namedVariants`).
    pub fn get(&self, field: &str) -> Option<&Value> {
        self.ty.field_index(field).map(|i| &self.values[i])
    }

    /// The value of a field, to change in place. [`Record::set`] is safer: writing fails if the value ends up being of
    /// another type than the field.
    pub fn get_mut(&mut self, field: &str) -> Option<&mut Value> {
        self.ty.field_index(field).map(|i| &mut self.values[i])
    }

    /// Sets a field. Fails if it doesn't exist or can't hold the value. Integers may be of any type that fits.
    pub fn set(&mut self, field: &str, value: impl Into<Value>) -> Result<()> {
        let index = self.ty.field_index(field).ok_or_else(|| self.no_field(field))?;
        let ty = self.ty.field_type(&self.ty.fields()[index]);
        self.values[index] = value.into().coerce(ty).map_err(|got| {
            Error::invalid_operation(format!("{}.{field} is a {ty} and can't be set to {got}.", self.ty))
        })?;
        Ok(())
    }

    /// The bytes a file had for a member that isn't serialized, by its Havok name: none when all were zero. `None` if
    /// there is no such member.
    pub fn unserialized(&self, member: &str) -> Option<&[u8]> {
        match &self.values[self.unserialized_index(member)?] {
            Value::Unserialized(bytes) => Some(bytes),
            _ => None,
        }
    }

    /// Sets the bytes of a member that isn't serialized. Packfiles keep them, as they do the ones they were read with.
    pub fn set_unserialized(&mut self, member: &str, bytes: &[u8]) -> Result<()> {
        let index = self.unserialized_index(member).ok_or_else(|| self.no_field(member))?;
        let size = self.ty.field_type(&self.ty.fields()[index]).byte_size();
        if !bytes.is_empty() && bytes.len() != size {
            return Err(self.wrong_type(member, &format!("{size} bytes"), &bytes.len().to_string()));
        }
        self.values[index] =
            Value::Unserialized(if bytes.iter().any(|&b| b != 0) { bytes.into() } else { Box::default() });
        Ok(())
    }

    fn unserialized_index(&self, member: &str) -> Option<usize> {
        self.ty.fields().iter().rposition(|f| !f.is_serialized() && &*f.name == member)
    }

    fn value(&self, field: &str) -> Result<&Value> {
        self.get(field).ok_or_else(|| self.no_field(field))
    }

    fn no_field(&self, field: &str) -> Error {
        Error::invalid_operation(format!("{} has no field \"{field}\".", self.ty))
    }

    fn wrong_type(&self, field: &str, got: &str, wanted: &str) -> Error {
        Error::invalid_operation(format!("{}.{field} is {got}, not {wanted}.", self.ty))
    }

    getters! {
        bool -> bool, "a boolean": Value::Bool(v) => *v;
        f32 -> f32, "a float": Value::Float(v) => *v, Value::Double(v) => *v as f32;
        f64 -> f64, "a float": Value::Float(v) => (*v).into(), Value::Double(v) => *v;
        str -> Option<&str>, "a string": Value::String(v) => v.as_deref();
        pointer -> Option<ObjectId>, "a pointer": Value::Pointer(v) => *v;
        vector4 -> Vector4, "a vector": Value::Vector4(v) => *v;
        quaternion -> Quaternion, "a quaternion": Value::Quaternion(v) => *v;
        matrix3 -> &[Vector4; 3], "a 3x3 matrix": Value::Matrix3(v) => v;
        matrix4 -> &[Vector4; 4], "a 4x4 matrix": Value::Matrix4(v) => v;
        record -> &Record, "a record": Value::Record(v) => v;
        items -> &Items, "an array": Value::Array(v) => &v.items;
    }

    /// An integer or enum field, as any integer type it fits in.
    pub fn int<T: TryFrom<i128>>(&self, field: &str) -> Result<T> {
        let value: i128 = match self.value(field)? {
            Value::Int(v) => (*v).into(),
            Value::UInt(v) => (*v).into(),
            other => return Err(self.wrong_type(field, other.describe(), "an integer")),
        };
        T::try_from(value).map_err(|_| self.wrong_type(field, &value.to_string(), "in the range asked for"))
    }

    pub fn record_mut(&mut self, field: &str) -> Result<&mut Record> {
        let index = self.ty.field_index(field).ok_or_else(|| self.no_field(field))?;
        if !matches!(self.values[index], Value::Record(_)) {
            return Err(self.wrong_type(field, self.values[index].describe(), "a record"));
        }
        match &mut self.values[index] {
            Value::Record(record) => Ok(record),
            _ => unreachable!("checked above"),
        }
    }

    /// The elements of an array field.
    pub fn list<T: Element>(&self, field: &str) -> Result<&[T]> {
        T::slice(self.items(field)?).ok_or_else(|| self.wrong_type(field, "an array", "one of that element type"))
    }

    /// The elements of an array field, to change in place. Writing fails if a fixed array's length has changed, or if
    /// an element is of another type than the array's.
    pub fn list_mut<T: Element>(&mut self, field: &str) -> Result<&mut Vec<T>> {
        self.list::<T>(field)?;
        match self.get_mut(field) {
            Some(Value::Array(array)) => Ok(T::vec(&mut array.items).expect("checked above")),
            _ => unreachable!("checked above"),
        }
    }

    /// Calls a function with this record and every record stored in it.
    pub fn visit<'a>(&'a self, visitor: &mut impl FnMut(&'a Record)) {
        fn visit_value<'a>(value: &'a Value, visitor: &mut impl FnMut(&'a Record)) {
            match value {
                Value::Record(record) => record.visit(visitor),
                Value::Array(array) => match &array.items {
                    Items::Records(records) => records.iter().for_each(|r| r.visit(visitor)),
                    Items::Values(values) => values.iter().for_each(|v| visit_value(v, visitor)),
                    _ => {}
                },
                _ => {}
            }
        }
        visitor(self);
        self.values.iter().for_each(|v| visit_value(v, visitor));
    }

    /// Calls a function with every pointer of this record and of the records stored in it.
    pub fn visit_pointers_mut(&mut self, visitor: &mut impl FnMut(&mut Option<ObjectId>)) {
        fn visit_value(value: &mut Value, visitor: &mut impl FnMut(&mut Option<ObjectId>)) {
            match value {
                Value::Pointer(pointer) => visitor(pointer),
                Value::Record(record) => record.visit_pointers_mut(visitor),
                Value::Array(array) => match &mut array.items {
                    Items::Records(records) => records.iter_mut().for_each(|r| r.visit_pointers_mut(visitor)),
                    Items::Values(values) => values.iter_mut().for_each(|v| visit_value(v, visitor)),
                    _ => {}
                },
                _ => {}
            }
        }
        self.values.iter_mut().for_each(|v| visit_value(v, visitor));
    }
}

/// The objects of a file, or of one being made.
#[derive(Debug, Clone)]
pub struct ObjectGraph {
    registry: &'static TypeRegistry,
    objects: Vec<Record>,
}

impl ObjectGraph {
    pub fn new(registry: &'static TypeRegistry) -> Self {
        Self { registry, objects: Vec::new() }
    }

    pub(crate) fn from_objects(registry: &'static TypeRegistry, objects: Vec<Record>) -> Self {
        Self { registry, objects }
    }

    pub fn registry(&self) -> &'static TypeRegistry {
        self.registry
    }

    /// A record with default values, for a field or list or to [`add`](Self::add). Takes the type's identity
    /// (`hkRootLevelContainer::NamedVariant`).
    pub fn new_record(&self, identity: &str) -> Result<Record> {
        let ty = self.registry.get(identity).ok_or_else(|| {
            Error::invalid_operation(format!(
                "The type {identity} is not in the {} registry.",
                self.registry.sdk_version()
            ))
        })?;
        Record::new(ty)
    }

    pub fn add(&mut self, record: Record) -> ObjectId {
        self.objects.push(record);
        ObjectId(self.objects.len() as u32 - 1)
    }

    /// Adds an object with default values.
    pub fn create(&mut self, identity: &str) -> Result<ObjectId> {
        let record = self.new_record(identity)?;
        Ok(self.add(record))
    }

    pub fn get(&self, id: ObjectId) -> Option<&Record> {
        self.objects.get(id.0 as usize)
    }

    pub fn get_mut(&mut self, id: ObjectId) -> Option<&mut Record> {
        self.objects.get_mut(id.0 as usize)
    }

    pub fn len(&self) -> usize {
        self.objects.len()
    }

    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// Every object. Those nothing refers to any more are kept here, but not written.
    pub fn iter(&self) -> impl Iterator<Item = (ObjectId, &Record)> {
        self.objects.iter().zip(0..).map(|(record, id)| (ObjectId(id), record))
    }

    /// The objects of a class or of one that inherits from it.
    pub fn objects_of<'a>(&'a self, identity: &'a str) -> impl Iterator<Item = (ObjectId, &'a Record)> {
        self.iter().filter(move |(_, record)| record.ty().is_a(identity))
    }
}

/// Panics if there is no such object, as a slice does. Use [`ObjectGraph::get`] for ids that may be stale.
impl std::ops::Index<ObjectId> for ObjectGraph {
    type Output = Record;

    fn index(&self, id: ObjectId) -> &Record {
        &self.objects[id.0 as usize]
    }
}

impl std::ops::IndexMut<ObjectId> for ObjectGraph {
    fn index_mut(&mut self, id: ObjectId) -> &mut Record {
        &mut self.objects[id.0 as usize]
    }
}
