//! The nodes that binary and ASCII FBX files are made of.

use crate::dotnet;
use std::borrow::Cow;

/// Between an object's name and its class, as in `"Hips\0\x01Model"`.
pub(crate) const NAME_CLASS_SEPARATOR: &str = "\0\u{1}";

/// One value of a node. Numbers keep the type they are stored with.
#[derive(Debug, Clone)]
pub enum FbxValue {
    /// One byte: 0 or 1 from Blender, a character such as `T` or `Y` from the FBX SDK.
    Bool(u8),
    Int16(i16),
    Int32(i32),
    Int64(i64),
    Float(f32),
    Double(f64),
    String(String),
    Raw(Vec<u8>),
    /// The bytes as they are stored, so that a file is written back as it was.
    BoolArray(Vec<u8>),
    Int32Array(Vec<i32>),
    Int64Array(Vec<i64>),
    FloatArray(Vec<f32>),
    DoubleArray(Vec<f64>),
}

impl FbxValue {
    /// The character that stands for the type in a binary file.
    pub fn type_code(&self) -> u8 {
        match self {
            Self::Bool(_) => b'C',
            Self::Int16(_) => b'Y',
            Self::Int32(_) => b'I',
            Self::Int64(_) => b'L',
            Self::Float(_) => b'F',
            Self::Double(_) => b'D',
            Self::String(_) => b'S',
            Self::Raw(_) => b'R',
            Self::BoolArray(_) => b'b',
            Self::Int32Array(_) => b'i',
            Self::Int64Array(_) => b'l',
            Self::FloatArray(_) => b'f',
            Self::DoubleArray(_) => b'd',
        }
    }
}

/// Floating point values are equal if their bits are, so NaN equals itself and 0 isn't -0.
impl PartialEq for FbxValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Int16(a), Self::Int16(b)) => a == b,
            (Self::Int32(a), Self::Int32(b)) => a == b,
            (Self::Int64(a), Self::Int64(b)) => a == b,
            (Self::Float(a), Self::Float(b)) => a.to_bits() == b.to_bits(),
            (Self::Double(a), Self::Double(b)) => a.to_bits() == b.to_bits(),
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Raw(a), Self::Raw(b)) | (Self::BoolArray(a), Self::BoolArray(b)) => a == b,
            (Self::Int32Array(a), Self::Int32Array(b)) => a == b,
            (Self::Int64Array(a), Self::Int64Array(b)) => a == b,
            (Self::FloatArray(a), Self::FloatArray(b)) => {
                a.iter().map(|v| v.to_bits()).eq(b.iter().map(|v| v.to_bits()))
            }
            (Self::DoubleArray(a), Self::DoubleArray(b)) => {
                a.iter().map(|v| v.to_bits()).eq(b.iter().map(|v| v.to_bits()))
            }
            _ => false,
        }
    }
}

/// A value and how it is stored. Two are equal if their values are.
#[derive(Debug, Clone)]
pub struct FbxProperty {
    pub value: FbxValue,
    /// Whether an array is compressed. A binary file that was read sets it; without it, the writer compresses arrays
    /// of 128 bytes and more.
    pub compressed: Option<bool>,
}

impl PartialEq for FbxProperty {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

macro_rules! from_values {
    ($($type:ty => $variant:ident),* $(,)?) => {
        $(impl From<$type> for FbxProperty {
            fn from(value: $type) -> Self {
                FbxValue::$variant(value.into()).into()
            }
        })*
    };
}

from_values! {
    i16 => Int16, i32 => Int32, i64 => Int64, f32 => Float, f64 => Double, &str => String, String => String,
    Vec<i32> => Int32Array, Vec<i64> => Int64Array, Vec<f32> => FloatArray, Vec<f64> => DoubleArray,
}

impl From<FbxValue> for FbxProperty {
    fn from(value: FbxValue) -> Self {
        Self { value, compressed: None }
    }
}

impl FbxProperty {
    /// An object's name with its class, in the form of binary files.
    pub fn object_name(name: &str, class: &str) -> Self {
        format!("{name}{NAME_CLASS_SEPARATOR}{class}").into()
    }

    pub fn is_array(&self) -> bool {
        use FbxValue::*;
        matches!(self.value, BoolArray(_) | Int32Array(_) | Int64Array(_) | FloatArray(_) | DoubleArray(_))
    }

    /// Whether this is a single number, which a `Bool` counts as.
    pub fn is_number(&self) -> bool {
        self.as_i64().is_some()
    }

    /// A single number as an integer, cut off at the point.
    pub fn as_i64(&self) -> Option<i64> {
        Some(match self.value {
            FbxValue::Bool(v) => v.into(),
            FbxValue::Int16(v) => v.into(),
            FbxValue::Int32(v) => v.into(),
            FbxValue::Int64(v) => v,
            FbxValue::Float(v) => v as i64,
            FbxValue::Double(v) => v as i64,
            _ => return None,
        })
    }

    /// A single number.
    pub fn as_f64(&self) -> Option<f64> {
        Some(match self.value {
            FbxValue::Bool(v) => v.into(),
            FbxValue::Int16(v) => v.into(),
            FbxValue::Int32(v) => v.into(),
            FbxValue::Int64(v) => v as f64,
            FbxValue::Float(v) => v.into(),
            FbxValue::Double(v) => v,
            _ => return None,
        })
    }

    /// The text of a string. Other values give what C# makes of them: a number in digits, an array the name of its
    /// type.
    pub fn as_text(&self) -> Cow<'_, str> {
        match &self.value {
            FbxValue::String(v) => v.into(),
            FbxValue::Raw(v) => String::from_utf8_lossy(v),
            FbxValue::Bool(v) => v.to_string().into(),
            FbxValue::Int16(v) => v.to_string().into(),
            FbxValue::Int32(v) => v.to_string().into(),
            FbxValue::Int64(v) => v.to_string().into(),
            FbxValue::Float(v) => dotnet::float_text(*v).into(),
            FbxValue::Double(v) => dotnet::double_text(*v).into(),
            FbxValue::BoolArray(_) => "System.Byte[]".into(),
            FbxValue::Int32Array(_) => "System.Int32[]".into(),
            FbxValue::Int64Array(_) => "System.Int64[]".into(),
            FbxValue::FloatArray(_) => "System.Single[]".into(),
            FbxValue::DoubleArray(_) => "System.Double[]".into(),
        }
    }

    /// An object's name without its class.
    pub fn as_object_name(&self) -> String {
        let text = self.as_text();
        text.split_once(NAME_CLASS_SEPARATOR).map_or(&*text, |(name, _)| name).to_owned()
    }

    fn as_f64s(&self) -> Option<Vec<f64>> {
        Some(match &self.value {
            FbxValue::BoolArray(v) => v.iter().map(|&v| v.into()).collect(),
            FbxValue::Int32Array(v) => v.iter().map(|&v| v.into()).collect(),
            FbxValue::Int64Array(v) => v.iter().map(|&v| v as f64).collect(),
            FbxValue::FloatArray(v) => v.iter().map(|&v| v.into()).collect(),
            FbxValue::DoubleArray(v) => v.clone(),
            _ => return None,
        })
    }

    fn as_i64s(&self) -> Option<Vec<i64>> {
        Some(match &self.value {
            FbxValue::BoolArray(v) => v.iter().map(|&v| v.into()).collect(),
            FbxValue::Int32Array(v) => v.iter().map(|&v| v.into()).collect(),
            FbxValue::Int64Array(v) => v.clone(),
            FbxValue::FloatArray(v) => v.iter().map(|&v| v as i64).collect(),
            FbxValue::DoubleArray(v) => v.iter().map(|&v| v as i64).collect(),
            _ => return None,
        })
    }
}

/// A node: a name, its values and the nodes in it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FbxNode {
    pub name: String,
    pub properties: Vec<FbxProperty>,
    pub children: Vec<FbxNode>,
    /// The node has values and an empty `{ }` after them, which in a binary file is an end marker. The FBX SDK writes
    /// `AnimationLayer` this way.
    pub empty_body: bool,
}

impl FbxNode {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), ..Self::default() }
    }

    /// The node with another value.
    pub fn with(mut self, value: impl Into<FbxProperty>) -> Self {
        self.properties.push(value.into());
        self
    }

    /// Adds a node to this one and returns it.
    pub fn add(&mut self, child: FbxNode) -> &mut FbxNode {
        self.children.push(child);
        self.children.last_mut().expect("a node was just added")
    }

    /// Adds a node with one value.
    pub fn add_value(&mut self, name: &str, value: impl Into<FbxProperty>) {
        self.children.push(Self::new(name).with(value));
    }

    /// The first child with this name.
    pub fn child(&self, name: &str) -> Option<&FbxNode> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a FbxNode> {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// The first value of the first child with this name.
    pub fn child_value(&self, name: &str) -> Option<&FbxProperty> {
        self.child(name)?.properties.first()
    }

    /// The node's numbers: those of its array, or all its single values, as ASCII files of version 6 write arrays.
    pub fn doubles(&self) -> Vec<f64> {
        match &self.properties[..] {
            [array] if array.is_array() => array.as_f64s().unwrap_or_default(),
            values => values.iter().filter_map(|v| v.as_f64()).collect(),
        }
    }

    /// The node's numbers as integers, see [`Self::doubles`].
    pub fn longs(&self) -> Vec<i64> {
        match &self.properties[..] {
            [array] if array.is_array() => array.as_i64s().unwrap_or_default(),
            values => values.iter().filter_map(|v| v.as_i64()).collect(),
        }
    }
}
