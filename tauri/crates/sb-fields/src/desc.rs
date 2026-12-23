use crate::{FieldPath, Step, Value};
use std::borrow::Cow;
use std::collections::VecDeque;
use std::fmt;
use std::ops::Deref;
use std::sync::{Arc, LazyLock};

/// A C# type: its fields in declaration order, which is the order the property editor lists them in.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeDesc {
    /// C#'s `Type.FullName`, such as `SoulsFormats.MSBE+Part+Enemy`.
    pub name: Cow<'static, str>,
    /// The abstract C# type this is one of, if any. The JSON form then says which one an object is.
    pub variant_of: Option<Cow<'static, str>>,
    /// Includes the ones C# doesn't show (`Access::Hidden`).
    pub fields: Vec<FieldDesc>,
}

/// A C# property.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldDesc {
    pub name: Cow<'static, str>,
    pub ty: FieldType,
    /// The value in a new object.
    pub default: Value,
    pub attributes: Vec<Attribute>,
    pub access: Access,
}

/// Who C# lets set a property. Nothing here enforces it: that is up to the editor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Access {
    #[default]
    ReadWrite,
    /// Only the format itself replaces the value. The items of an array can still be set.
    PrivateSet,
    ReadOnly,
    /// Not public. Kept so that copies and comparisons by value are complete, but not found by name.
    Hidden,
}

/// A C# attribute with its arguments, such as `MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")`. Types are
/// given by their full name, constructor arguments by the name of the property they set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    pub name: Cow<'static, str>,
    pub args: Cow<'static, [(Cow<'static, str>, Cow<'static, str>)]>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldType {
    Bool,
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
    String,
    Vector2,
    Vector3,
    Vector4,
    Quaternion,
    Color,
    Enum(EnumRef),
    Array(Box<FieldType>, usize),
    /// Items can be added and removed.
    List(Box<FieldType>),
    Object(TypeRef),
    /// One of several object types: a C# abstract class.
    AnyOf(Cow<'static, str>, Vec<TypeRef>),
    /// Can be null.
    Optional(Box<FieldType>),
}

/// An enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDesc {
    pub name: Cow<'static, str>,
    /// The integer type behind it.
    pub repr: EnumRepr,
    pub options: Cow<'static, [EnumOption]>,
    /// Only values with a name can be set. Otherwise a field can hold any number, as in C#.
    pub closed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumOption {
    pub name: Cow<'static, str>,
    pub value: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumRepr {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
}

/// A type descriptor, from the code or built at run time.
#[derive(Clone)]
pub enum TypeRef {
    Static(&'static LazyLock<TypeDesc>),
    Shared(Arc<TypeDesc>),
}

#[derive(Clone)]
pub enum EnumRef {
    Static(&'static EnumDesc),
    Shared(Arc<EnumDesc>),
}

impl TypeDesc {
    /// The index of a field by its exact name. Hidden ones aren't found.
    pub fn position(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|field| field.access != Access::Hidden && field.name == name)
    }

    pub fn field(&self, name: &str) -> Option<&FieldDesc> {
        self.position(name).map(|index| &self.fields[index])
    }

    /// The fields C# shows, with their index.
    pub fn visible(&self) -> impl Iterator<Item = (usize, &FieldDesc)> {
        self.fields.iter().enumerate().filter(|(_, field)| field.access != Access::Hidden)
    }

    /// Finds a field by name without knowing which struct it is in: on the object first, then in its structs, nearest
    /// first, up to three levels. Ignores case, but prefers an exact match.
    pub fn find(&self, name: &str) -> Option<FieldPath> {
        const MAX_DEPTH: usize = 3;
        let lower = name.to_lowercase();
        let mut queue = VecDeque::from([(self.clone(), FieldPath::default())]);
        while let Some((desc, path)) = queue.pop_front() {
            let found = desc
                .field(name)
                .or_else(|| desc.visible().map(|(_, field)| field).find(|field| field.name.to_lowercase() == lower));
            if let Some(field) = found {
                return Some(path.child(Step::Field(field.name.to_string())));
            }
            if path.steps().len() + 1 < MAX_DEPTH {
                for (_, field) in desc.visible() {
                    if let FieldType::Object(nested) = field.ty.required() {
                        queue.push_back(((**nested).clone(), path.child(Step::Field(field.name.to_string()))));
                    }
                }
            }
        }
        None
    }
}

impl FieldDesc {
    pub fn attribute(&self, name: &str) -> Option<&Attribute> {
        self.attributes.iter().find(|attribute| attribute.name == name)
    }
}

impl Attribute {
    pub fn arg(&self, name: &str) -> Option<&str> {
        self.args.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_ref())
    }
}

impl FieldType {
    /// The type without `Optional`.
    pub fn required(&self) -> &FieldType {
        match self {
            Self::Optional(inner) => inner.required(),
            _ => self,
        }
    }

    /// The type of the items of an array or list.
    pub fn element(&self) -> Option<&FieldType> {
        match self.required() {
            Self::Array(element, _) | Self::List(element) => Some(element),
            _ => None,
        }
    }
}

impl EnumDesc {
    pub fn name_of(&self, value: i64) -> Option<&str> {
        self.options.iter().find(|option| option.value == value).map(|option| option.name.as_ref())
    }

    /// Ignores ASCII case.
    pub fn value_of(&self, name: &str) -> Option<i64> {
        self.options.iter().find(|option| option.name.eq_ignore_ascii_case(name)).map(|option| option.value)
    }

    /// Whether a field can hold the value.
    pub fn accepts(&self, value: i64) -> bool {
        self.repr.contains(value) && (!self.closed || self.name_of(value).is_some())
    }
}

impl EnumRepr {
    pub fn contains(self, value: i64) -> bool {
        match self {
            Self::I8 => i8::try_from(value).is_ok(),
            Self::U8 => u8::try_from(value).is_ok(),
            Self::I16 => i16::try_from(value).is_ok(),
            Self::U16 => u16::try_from(value).is_ok(),
            Self::I32 => i32::try_from(value).is_ok(),
            Self::U32 => u32::try_from(value).is_ok(),
            Self::I64 => true,
        }
    }
}

/// What messages call the type.
impl fmt::Display for FieldType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Bool => f.write_str("bool"),
            Self::I8 => f.write_str("sbyte"),
            Self::U8 => f.write_str("byte"),
            Self::I16 => f.write_str("short"),
            Self::U16 => f.write_str("ushort"),
            Self::I32 => f.write_str("int"),
            Self::U32 => f.write_str("uint"),
            Self::I64 => f.write_str("long"),
            Self::U64 => f.write_str("ulong"),
            Self::F32 => f.write_str("float"),
            Self::F64 => f.write_str("double"),
            Self::String => f.write_str("string"),
            Self::Vector2 => f.write_str("Vector2"),
            Self::Vector3 => f.write_str("Vector3"),
            Self::Vector4 => f.write_str("Vector4"),
            Self::Quaternion => f.write_str("Quaternion"),
            Self::Color => f.write_str("Color"),
            Self::Enum(desc) => f.write_str(&desc.name),
            Self::Array(element, len) => write!(f, "{element}[{len}]"),
            Self::List(element) => write!(f, "List<{element}>"),
            Self::Object(desc) => f.write_str(&desc.name),
            Self::AnyOf(name, _) => f.write_str(name),
            Self::Optional(inner) => inner.fmt(f),
        }
    }
}

impl Deref for TypeRef {
    type Target = TypeDesc;

    fn deref(&self) -> &TypeDesc {
        match self {
            Self::Static(desc) => desc,
            Self::Shared(desc) => desc,
        }
    }
}

impl Deref for EnumRef {
    type Target = EnumDesc;

    fn deref(&self) -> &EnumDesc {
        match self {
            Self::Static(desc) => desc,
            Self::Shared(desc) => desc,
        }
    }
}

// Types with the same name can have other fields: a param's fields depend on the version of the game. The types of the
// fields aren't compared, because a type can hold itself.
impl PartialEq for TypeRef {
    fn eq(&self, other: &Self) -> bool {
        let (a, b): (&TypeDesc, &TypeDesc) = (self, other);
        std::ptr::eq(a, b)
            || (a.name == b.name
                && a.fields.len() == b.fields.len()
                && a.fields.iter().zip(&b.fields).all(|(a, b)| a.name == b.name))
    }
}

// Compared and printed by name only
impl PartialEq for EnumRef {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl fmt::Debug for TypeRef {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "TypeRef({})", self.name)
    }
}

impl fmt::Debug for EnumRef {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "EnumRef({})", self.name)
    }
}
