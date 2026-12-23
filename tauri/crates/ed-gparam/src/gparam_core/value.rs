use sb_io::{Color, Vector2, Vector3, Vector4};
use sb_scripts::gparam::{FieldValue, FieldValues};
use serde::{Deserialize, Serialize};

/// What a field has for one ID, or for one time of day of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValueRow {
    /// Several rows of a field can have the same one, each for its own time of day.
    pub id: i32,
    /// Sekiro and later. 0 in the others.
    pub time_of_day: f32,
    pub value: Value,
}

macro_rules! value_types {
    ($($name:ident($type:ty), $class:literal, $label:literal;)*) => {
        /// A value of any type that a field can have.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(tag = "type", content = "value", rename_all = "lowercase")]
        pub enum Value {
            $($name($type),)*
        }

        /// All rows of a field have values of one type.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum ValueType {
            $($name,)*
        }

        impl Value {
            pub fn value_type(&self) -> ValueType {
                match self {
                    $(Self::$name(_) => ValueType::$name,)*
                }
            }
        }

        impl ValueType {
            pub const ALL: &[Self] = &[$(Self::$name,)*];

            /// By the class of the field in C#, such as `FloatField`, which the annotations have.
            pub fn from_class(name: &str) -> Option<Self> {
                match name {
                    $($class => Some(Self::$name),)*
                    _ => None,
                }
            }

            /// For the user (`GparamUtils.GetReadableObjectTypeName`). C# shows the name of its class for the types that no
            /// file of a game has: long, unsigned long, unsigned short, double and string.
            pub fn label(self) -> &'static str {
                match self {
                    $(Self::$name => $label,)*
                }
            }

            /// Zero, false or an empty text.
            pub fn default_value(self) -> Value {
                match self {
                    $(Self::$name => Value::$name(Default::default()),)*
                }
            }

            /// Rows as a file has them. They all have to be of this type.
            pub(super) fn to_file<'a>(self, rows: impl Iterator<Item = &'a ValueRow>) -> FieldValues {
                match self {
                    $(Self::$name => FieldValues::$name(rows.filter_map(|row| match &row.value {
                        Value::$name(value) => {
                            Some(FieldValue { id: row.id, time_of_day: row.time_of_day, value: value.clone() })
                        }
                        _ => None,
                    }).collect()),)*
                }
            }

            /// The rows of a field of any file, also one that isn't open.
            pub fn from_file(values: FieldValues) -> (Self, Vec<ValueRow>) {
                match values {
                    $(FieldValues::$name(values) => (Self::$name, values.into_iter().map(|row| {
                        ValueRow { id: row.id, time_of_day: row.time_of_day, value: Value::$name(row.value) }
                    }).collect()),)*
                }
            }
        }
    };
}

value_types! {
    Sbyte(i8), "SbyteField", "Signed Byte";
    Short(i16), "ShortField", "Signed Short";
    Int(i32), "IntField", "Signed Integer";
    Long(i64), "LongField", "Signed Long";
    Byte(u8), "ByteField", "Byte";
    Ushort(u16), "UshortField", "Unsigned Short";
    Uint(u32), "UintField", "Unsigned Integer";
    Ulong(u64), "UlongField", "Unsigned Long";
    Float(f32), "FloatField", "Float";
    Double(f64), "DoubleField", "Double";
    Bool(bool), "BoolField", "Boolean";
    Vec2(Vector2), "Vector2Field", "Vector2";
    Vec3(Vector3), "Vector3Field", "Vector3";
    Vec4(Vector4), "Vector4Field", "Vector4";
    Color(Color), "ColorField", "Color";
    String(String), "StringField", "String";
}

/// What an edit does with the value it is given (`ValueChangeType`). Texts, booleans and colours can only be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    Set,
    Add,
    Subtract,
    Multiply,
}

/// A value for comparisons: equal ones are equal as in C#, or bit for bit.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Bits(ValueType, u128),
    Text(String),
}

/// `float.Equals` takes 0 and -0 for the same, and one NaN for another.
pub(super) fn float_key(value: f32) -> u32 {
    if value.is_nan() {
        f32::NAN.to_bits()
    } else if value == 0.0 {
        0
    } else {
        value.to_bits()
    }
}

fn double_key(value: f64) -> u64 {
    if value.is_nan() {
        f64::NAN.to_bits()
    } else if value == 0.0 {
        0
    } else {
        value.to_bits()
    }
}

fn join(parts: &[f32], bits: fn(f32) -> u32) -> u128 {
    parts.iter().fold(0, |all, part| all << 32 | u128::from(bits(*part)))
}

impl Value {
    fn key_with(&self, float: fn(f32) -> u32, double: fn(f64) -> u64) -> Key {
        let bits = match self {
            Self::Sbyte(value) => *value as u128,
            Self::Short(value) => *value as u128,
            Self::Int(value) => *value as u128,
            Self::Long(value) => *value as u128,
            Self::Byte(value) => (*value).into(),
            Self::Ushort(value) => (*value).into(),
            Self::Uint(value) => (*value).into(),
            Self::Ulong(value) => (*value).into(),
            Self::Float(value) => float(*value).into(),
            Self::Double(value) => double(*value).into(),
            Self::Bool(value) => (*value).into(),
            Self::Vec2(value) => join(&[value.x, value.y], float),
            Self::Vec3(value) => join(&[value.x, value.y, value.z], float),
            Self::Vec4(value) => join(&[value.x, value.y, value.z, value.w], float),
            Self::Color(value) => u32::from_be_bytes([value.r, value.g, value.b, value.a]).into(),
            Self::String(value) => return Key::Text(value.clone()),
        };
        Key::Bits(self.value_type(), bits)
    }

    /// Equal for two values that C# takes for equal.
    pub(super) fn key(&self) -> Key {
        self.key_with(float_key, double_key)
    }

    /// Whether C# takes them for equal: 0 is -0, and NaN is NaN.
    pub fn is_same(&self, other: &Self) -> bool {
        self.key() == other.key()
    }

    /// Whether they are the same in a file.
    pub fn is_identical(&self, other: &Self) -> bool {
        self.key_with(f32::to_bits, f64::to_bits) == other.key_with(f32::to_bits, f64::to_bits)
    }

    /// The whole number, rounded to the even one of two that are as near. `None` for what isn't one number.
    fn to_integer(&self) -> Option<i128> {
        let round = |value: f64| value.is_finite().then(|| value.round_ties_even() as i128);
        match self {
            Self::Sbyte(value) => Some((*value).into()),
            Self::Short(value) => Some((*value).into()),
            Self::Int(value) => Some((*value).into()),
            Self::Long(value) => Some((*value).into()),
            Self::Byte(value) => Some((*value).into()),
            Self::Ushort(value) => Some((*value).into()),
            Self::Uint(value) => Some((*value).into()),
            Self::Ulong(value) => Some((*value).into()),
            Self::Bool(value) => Some((*value).into()),
            Self::Float(value) => round((*value).into()),
            Self::Double(value) => round(*value),
            _ => None,
        }
    }

    fn to_f64(&self) -> Option<f64> {
        match self {
            Self::Float(value) => Some((*value).into()),
            Self::Double(value) => Some(*value),
            _ => self.to_integer().map(|value| value as f64),
        }
    }

    /// The value for a field of another type, as `Convert.ChangeType` makes it from a number or a boolean. `None` when it
    /// doesn't fit; C# gives up on the edit then.
    pub fn convert(&self, to: ValueType) -> Option<Self> {
        if self.value_type() == to {
            return Some(self.clone());
        }
        Some(match to {
            ValueType::Sbyte => Self::Sbyte(self.to_integer()?.try_into().ok()?),
            ValueType::Short => Self::Short(self.to_integer()?.try_into().ok()?),
            ValueType::Int => Self::Int(self.to_integer()?.try_into().ok()?),
            ValueType::Long => Self::Long(self.to_integer()?.try_into().ok()?),
            ValueType::Byte => Self::Byte(self.to_integer()?.try_into().ok()?),
            ValueType::Ushort => Self::Ushort(self.to_integer()?.try_into().ok()?),
            ValueType::Uint => Self::Uint(self.to_integer()?.try_into().ok()?),
            ValueType::Ulong => Self::Ulong(self.to_integer()?.try_into().ok()?),
            ValueType::Float => Self::Float(match self {
                // Straight from the integer, not by way of a double
                Self::Long(value) => *value as f32,
                Self::Ulong(value) => *value as f32,
                _ => self.to_f64()? as f32,
            }),
            ValueType::Double => Self::Double(self.to_f64()?),
            ValueType::Bool => Self::Bool(self.to_f64()? != 0.0),
            _ => return None,
        })
    }

    /// This value after an edit. `incoming` has to be of the same type. Integers wrap around, as in C#.
    pub(super) fn changed(&self, change: Change, incoming: &Self) -> Self {
        macro_rules! integer {
            ($name:ident, $old:expr, $new:expr) => {
                Self::$name(match change {
                    Change::Set => *$new,
                    Change::Add => $old.wrapping_add(*$new),
                    Change::Subtract => $old.wrapping_sub(*$new),
                    Change::Multiply => $old.wrapping_mul(*$new),
                })
            };
        }
        macro_rules! float {
            ($old:expr, $new:expr) => {
                match change {
                    Change::Set => $new,
                    Change::Add => $old + $new,
                    Change::Subtract => $old - $new,
                    Change::Multiply => $old * $new,
                }
            };
        }
        match (self, incoming) {
            (Self::Sbyte(old), Self::Sbyte(new)) => integer!(Sbyte, old, new),
            (Self::Short(old), Self::Short(new)) => integer!(Short, old, new),
            (Self::Int(old), Self::Int(new)) => integer!(Int, old, new),
            (Self::Long(old), Self::Long(new)) => integer!(Long, old, new),
            (Self::Byte(old), Self::Byte(new)) => integer!(Byte, old, new),
            (Self::Ushort(old), Self::Ushort(new)) => integer!(Ushort, old, new),
            (Self::Uint(old), Self::Uint(new)) => integer!(Uint, old, new),
            (Self::Ulong(old), Self::Ulong(new)) => integer!(Ulong, old, new),
            (Self::Float(old), Self::Float(new)) => Self::Float(float!(*old, *new)),
            (Self::Double(old), Self::Double(new)) => Self::Double(float!(*old, *new)),
            (Self::Vec2(old), Self::Vec2(new)) => Self::Vec2(Vector2::new(float!(old.x, new.x), float!(old.y, new.y))),
            (Self::Vec3(old), Self::Vec3(new)) => {
                Self::Vec3(Vector3::new(float!(old.x, new.x), float!(old.y, new.y), float!(old.z, new.z)))
            }
            (Self::Vec4(old), Self::Vec4(new)) => Self::Vec4(Vector4::new(
                float!(old.x, new.x),
                float!(old.y, new.y),
                float!(old.z, new.z),
                float!(old.w, new.w),
            )),
            // A colour has no arithmetic and stays as it is
            (Self::Color(_), _) if change != Change::Set => self.clone(),
            _ => incoming.clone(),
        }
    }
}

impl ValueRow {
    /// Whether they are the same in a file.
    pub fn is_identical(&self, other: &Self) -> bool {
        self.id == other.id
            && self.time_of_day.to_bits() == other.time_of_day.to_bits()
            && self.value.is_identical(&other.value)
    }
}
