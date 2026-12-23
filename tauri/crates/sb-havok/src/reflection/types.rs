//! Havok's type information. Types refer to each other by index in a [`TypeTable`]; a [`Type`] is a cheap handle that
//! follows those references.

use sb_io::{Error, Result};
use std::collections::HashMap;
use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

/// Optional components that are serialized along with a type.
pub mod optional {
    pub const FORMAT: i32 = 1 << 0;
    pub const SUB_TYPE: i32 = 1 << 1;
    pub const VERSION: i32 = 1 << 2;
    pub const SIZE_ALIGN: i32 = 1 << 3;
    pub const FLAGS: i32 = 1 << 4;
    pub const MEMBERS: i32 = 1 << 5;
    pub const INTERFACES: i32 = 1 << 6;
    pub const ATTRIBUTES: i32 = 1 << 7;
}

/// Extra information about a type.
pub mod type_flags {
    pub const NON_SERIALIZABLE: i32 = 1 << 0;
    pub const ABSTRACT: i32 = 1 << 1;
    pub const PROPERTY: i32 = 1 << 3;
    pub const INTERFACE: i32 = 1 << 4;
}

/// Extra information about a member.
pub mod member_flags {
    pub const NON_SERIALIZABLE: i32 = 1;
    pub const PROTECTED: i32 = 1 << 1;
    pub const PRIVATE: i32 = 1 << 2;
    pub const HIDDEN: i32 = 1 << 3;
    pub const PROPERTY: i32 = 1 << 4;
    pub const FIELD: i32 = 1 << 5;
    pub const CUSTOM_SETTER: i32 = 1 << 6;
}

/// The category of a type's format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeKind {
    Void,
    Opaque,
    Bool,
    String,
    Int,
    Float,
    Pointer,
    Record,
    Array,
    /// Not a kind Havok has; only a damaged file holds one.
    Unknown,
}

/// The integer a type is stored as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IntStorage {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
}

impl IntStorage {
    pub fn size(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 => 4,
            Self::I64 | Self::U64 => 8,
        }
    }
}

/// How the elements of an array type are stored, which its name and format decide together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArrayShape {
    /// hkArray: a pointer, a count, and a capacity with flags.
    Array,
    /// hkSimpleArray: a pointer and a count. Only in packfiles.
    SimpleArray,
    /// hkRelArray: a 16-bit count and offset (packfiles), or a 32-bit item index (tagfiles).
    RelArray,
    /// hkRelArray32, new in 2019.
    RelArray32,
    /// A number of elements stored in place: T\[N\], and the integer vectors and double matrices.
    Fixed(usize),
    Vector4,
    Quaternion,
    /// Three rows of four floats.
    Matrix3,
    /// Four rows of four floats.
    Matrix4,
    /// hkReflect::Any: a pointer to an object of any type.
    Any,
    /// Its only field isn't serialized, so it holds nothing.
    PropertyBag,
    /// A container no engine reads (hkArrayView, hkVariantArray...). No game file holds one.
    Unsupported,
}

/// A template argument of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateParameter {
    pub name: Arc<str>,
    pub value: TemplateValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateValue {
    /// The index of a type in the same table.
    Type(u32),
    Value(i32),
}

/// An interface a type implements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interface {
    /// The index of the type in the same table.
    pub ty: u32,
    pub offset: i64,
}

/// A field or property of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: Arc<str>,
    /// See [`member_flags`].
    pub flags: i32,
    pub offset: i32,
    /// The index of the type in the same table.
    pub ty: u32,
}

impl Member {
    pub fn is_serialized(&self) -> bool {
        self.flags & member_flags::NON_SERIALIZABLE == 0
    }
}

/// A named value of an enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preset {
    pub name: Arc<str>,
    pub value: i64,
}

#[derive(Debug, Clone, Default)]
pub struct TypeData {
    /// Without template arguments.
    pub name: Arc<str>,
    /// With template arguments, e.g. `hkArray<hkReal, hkContainerHeapAllocator>`. Tells types apart.
    pub identity: Arc<str>,
    pub size: i32,
    pub alignment: i32,
    pub format: i32,
    /// See [`type_flags`].
    pub flags: i32,
    /// Which components are serialized with the type. See [`optional`].
    pub optionals: i32,
    pub version: u64,
    /// Not known for every type. In the packfile SDKs this is the class signature.
    pub hash: Option<u32>,
    pub parent: Option<u32>,
    /// The element or pointer type.
    pub sub_type: Option<u32>,
    pub template_parameters: Vec<TemplateParameter>,
    /// Inherited ones first.
    pub interfaces: Vec<Interface>,
    /// Inherited ones first.
    pub fields: Vec<Member>,
    /// Fields with a getter or setter, which aren't serialized. Files only store how many there are.
    pub properties: Vec<Option<Member>>,
    /// The values of an enum. The registries built from game files (2015, 2016) have none.
    pub presets: Vec<Preset>,
}

impl TypeData {
    pub fn kind(&self) -> TypeKind {
        match self.format & 0xF {
            0 => TypeKind::Void,
            1 => TypeKind::Opaque,
            2 => TypeKind::Bool,
            3 => TypeKind::String,
            4 => TypeKind::Int,
            5 => TypeKind::Float,
            6 => TypeKind::Pointer,
            7 => TypeKind::Record,
            8 => TypeKind::Array,
            _ => TypeKind::Unknown,
        }
    }

    pub fn is_serializable(&self) -> bool {
        self.flags & type_flags::NON_SERIALIZABLE == 0
    }

    /// Whether the type's values are big-endian in any file. Such types only exist in the tagfile SDKs.
    pub fn is_big_endian(&self) -> bool {
        self.format & 0x100 != 0
    }

    /// Meaningful for integer types only. Unknown widths count as 64 bits, as in the C# generator.
    pub fn int_storage(&self) -> IntStorage {
        match ((self.format >> 10) / 8, self.format & 0x200 != 0) {
            (1, true) => IntStorage::I8,
            (1, false) => IntStorage::U8,
            (2, true) => IntStorage::I16,
            (2, false) => IntStorage::U16,
            (4, true) => IntStorage::I32,
            (4, false) => IntStorage::U32,
            (8, true) => IntStorage::I64,
            _ => IntStorage::U64,
        }
    }

    /// Whether a float type holds a double, including hkSimdDouble64.
    pub fn is_double(&self) -> bool {
        self.size == 8 || (self.size == 16 && self.format >> 16 == 52)
    }

    /// The length of a string stored in place (char\[N\]), or None for a pointer to one.
    pub fn fixed_string_length(&self) -> Option<usize> {
        (self.format & 0x10 != 0).then_some((self.format >> 16).max(0) as usize)
    }

    /// The size as an unsigned number. Only a damaged file's own types have a negative one.
    pub fn byte_size(&self) -> usize {
        self.size.max(0) as usize
    }
}

/// A set of types that refer to each other by index.
#[derive(Debug, Default)]
pub struct TypeTable {
    types: Vec<TypeData>,
    /// For each type, the first type with its identity. Registries hold several copies of some types, and types are
    /// the same when their identities are.
    canonical: Vec<u32>,
    by_identity: HashMap<Arc<str>, u32>,
}

impl TypeTable {
    pub(crate) fn new(types: Vec<TypeData>) -> Self {
        let mut by_identity = HashMap::with_capacity(types.len());
        let canonical =
            types.iter().zip(0u32..).map(|(t, i)| *by_identity.entry(t.identity.clone()).or_insert(i)).collect();
        Self { types, canonical, by_identity }
    }

    /// The number of entries, copies included.
    pub fn len(&self) -> usize {
        self.types.len()
    }

    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    pub fn at(&self, index: usize) -> Option<Type<'_>> {
        (index < self.types.len()).then_some(Type { table: self, index: index as u32 })
    }

    pub fn get(&self, identity: &str) -> Option<Type<'_>> {
        self.by_identity.get(identity).map(|&index| Type { table: self, index })
    }

    /// Every type once, in table order.
    pub fn iter(&self) -> impl Iterator<Item = Type<'_>> {
        self.canonical
            .iter()
            .zip(0u32..)
            .filter(|&(&canonical, index)| canonical == index)
            .map(|(_, index)| Type { table: self, index })
    }
}

/// A type of a [`TypeTable`]. Dereferences to its [`TypeData`]; two types are equal when their identities are.
#[derive(Clone, Copy)]
pub struct Type<'a> {
    table: &'a TypeTable,
    index: u32,
}

impl<'a> Type<'a> {
    pub fn data(self) -> &'a TypeData {
        &self.table.types[self.index as usize]
    }

    /// The type at an index stored in this type's data. The indices are checked when a table is built.
    pub fn resolve(self, index: u32) -> Type<'a> {
        Type { table: self.table, index }
    }

    pub fn parent(self) -> Option<Type<'a>> {
        self.data().parent.map(|i| self.resolve(i))
    }

    pub fn sub_type(self) -> Option<Type<'a>> {
        self.data().sub_type.map(|i| self.resolve(i))
    }

    /// The element or pointer type, taken from the closest parent that has one.
    pub fn inherited_sub_type(self) -> Option<Type<'a>> {
        let mut current = Some(self);
        while let Some(ty) = current {
            if let Some(sub_type) = ty.sub_type() {
                return Some(sub_type);
            }
            current = ty.parent();
        }
        None
    }

    pub fn fields(self) -> &'a [Member] {
        &self.data().fields
    }

    pub fn field_type(self, member: &Member) -> Type<'a> {
        self.resolve(member.ty)
    }

    /// Finds a serialized field by its Havok name (`namedVariants`) or its C# one (`m_namedVariants`).
    pub fn field_index(self, name: &str) -> Option<usize> {
        let find = |name: &str| self.fields().iter().rposition(|f| f.is_serialized() && &*f.name == name);
        find(name).or_else(|| name.strip_prefix("m_").and_then(find))
    }

    /// Whether the type is the one with this identity or inherits from it.
    pub fn is_a(self, identity: &str) -> bool {
        let mut current = Some(self);
        while let Some(ty) = current {
            if &*ty.identity == identity {
                return true;
            }
            current = ty.parent();
        }
        false
    }

    /// The enum behind an integer type: the ENUM or BITS of an hkEnum or hkFlags, the type itself, or its parent's.
    pub fn enum_type(self) -> Option<Type<'a>> {
        let mut current = Some(self);
        while let Some(ty) = current {
            let parameter = ty.data().template_parameters.iter().find_map(|p| match p.value {
                TemplateValue::Type(i) if matches!(&*p.name, "ENUM" | "BITS") => Some(ty.resolve(i)),
                _ => None,
            });
            match parameter {
                Some(parameter) if parameter != ty => return parameter.enum_type(),
                _ if !ty.data().presets.is_empty() => return Some(ty),
                _ => current = ty.parent(),
            }
        }
        None
    }

    pub fn array_shape(self) -> ArrayShape {
        let data = self.data();
        match &*data.name {
            "hkArray" => return ArrayShape::Array,
            "hkSimpleArray" => return ArrayShape::SimpleArray,
            "hkRelArray" => return ArrayShape::RelArray,
            "hkRelArray32" => return ArrayShape::RelArray32,
            "hkPropertyBag" => return ArrayShape::PropertyBag,
            "hkReflect::Any" => return ArrayShape::Any,
            _ => {}
        }
        let count = (data.format >> 8).max(0) as usize;
        if &*data.name == "T[N]" {
            return ArrayShape::Fixed(count);
        }
        if data.format & 0x20 == 0 {
            return ArrayShape::Unsupported;
        }
        let float = self.inherited_sub_type().is_some_and(|t| t.kind() == TypeKind::Float && t.size == 4);
        match count {
            4 if float && data.name.starts_with("hkQuaternion") => ArrayShape::Quaternion,
            4 if float => ArrayShape::Vector4,
            12 if float => ArrayShape::Matrix3,
            16 if float => ArrayShape::Matrix4,
            _ => ArrayShape::Fixed(count),
        }
    }

    /// The type's element type, or an error that names it.
    pub(crate) fn element(self) -> Result<Type<'a>> {
        self.inherited_sub_type()
            .ok_or_else(|| Error::invalid_data(format!("{} has no element type.", self.data().identity)))
    }

    /// Identifies the type within its table: the same for every copy of a type.
    pub(crate) fn key(self) -> u32 {
        self.table.canonical[self.index as usize]
    }

    /// The index in the table, which tells the copies of a type apart.
    pub(crate) fn index(self) -> u32 {
        self.index
    }
}

impl Deref for Type<'_> {
    type Target = TypeData;

    fn deref(&self) -> &TypeData {
        self.data()
    }
}

impl PartialEq for Type<'_> {
    fn eq(&self, other: &Self) -> bool {
        if std::ptr::eq(self.table, other.table) {
            self.key() == other.key()
        } else {
            self.data().identity == other.data().identity
        }
    }
}

impl Eq for Type<'_> {}

impl fmt::Display for Type<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.data().identity)
    }
}

impl fmt::Debug for Type<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Type({})", self.data().identity)
    }
}
