/// Gives plain structs access to their fields by C# name: [`Object`](crate::Object), [`Described`](crate::Described) and
/// [`Field`](crate::Field), so that they can also be nested in one another.
///
/// The structs need `Clone` and `Default` (the default values of the fields come from there), and every field must be
/// listed, in the order of the C# declarations. After the C# name can follow `(private_set)`, `(read_only)` or `(hidden)`
/// (see [`Access`](crate::Access)), then the C# attributes.
///
/// ```
/// #[derive(Clone, Default)]
/// struct Light { name: String, color: sb_io::Color, version: i32 }
///
/// sb_fields::fields! {
///     Light as "SoulsFormats.BTL+Light" {
///         name "Name",
///         color "Color" [SupportsAlpha(Supports = "True")],
///         version "Version" (private_set),
///     }
/// }
/// ```
#[macro_export]
macro_rules! fields {
    ($($type:ident as $name:literal {
        $($field:ident $label:literal $(($access:ident))? $([$($attribute:tt)*])?),* $(,)?
    })*) => {$(
        const _: () = {
            static TYPE: $crate::private::LazyLock<$crate::TypeDesc> = $crate::private::LazyLock::new(|| {
                #[allow(unused_variables)]
                let new = <$type as Default>::default();
                $crate::TypeDesc {
                    name: $crate::private::Cow::Borrowed($name),
                    variant_of: None,
                    fields: vec![$($crate::field_desc!(new.$field, $label $(($access))? $([$($attribute)*])?)),*],
                }
            });

            // Doesn't compile if a field isn't listed
            #[allow(dead_code)]
            fn all_listed(value: &$type) {
                let $type { $($field: _),* } = value;
            }

            $crate::field_access! { $type { $($field)* } }

            impl $crate::Object for $type {
                fn object_type(&self) -> $crate::TypeRef {
                    $crate::TypeRef::Static(&TYPE)
                }

                fn get_at(&self, index: usize) -> Option<$crate::Value> {
                    self.field(index).map($crate::Field::get)
                }

                fn set_at(&mut self, index: usize, value: $crate::Value) -> $crate::Result<()> {
                    let len = TYPE.fields.len();
                    self.field_mut(index).ok_or($crate::FieldError::OutOfRange { index, len })?.set(value)
                }

                fn node_at(&self, index: usize) -> $crate::Node<'_> {
                    self.field(index).map_or($crate::Node::Leaf, $crate::Field::node)
                }

                fn node_at_mut(&mut self, index: usize) -> $crate::NodeMut<'_> {
                    self.field_mut(index).map_or($crate::NodeMut::Leaf, $crate::Field::node_mut)
                }
            }

            impl $crate::Described for $type {
                fn describe() -> $crate::TypeRef {
                    $crate::TypeRef::Static(&TYPE)
                }
            }

            impl $crate::Field for $type {
                fn field_type() -> $crate::FieldType {
                    $crate::FieldType::Object(<Self as $crate::Described>::describe())
                }

                fn get(&self) -> $crate::Value {
                    $crate::snapshot(self).into()
                }

                fn set(&mut self, value: $crate::Value) -> $crate::Result<()> {
                    match value {
                        $crate::Value::Object(object) => $crate::assign(self, &object),
                        value => Err($crate::FieldError::Mismatch {
                            expected: $name.to_string(),
                            value: value.to_string(),
                        }),
                    }
                }

                fn node(&self) -> $crate::Node<'_> {
                    $crate::Node::Object(self)
                }

                fn node_mut(&mut self) -> $crate::NodeMut<'_> {
                    $crate::NodeMut::Object(self)
                }
            }
        };
    )*};
}

/// Finds a struct's field by its index.
#[doc(hidden)]
#[macro_export]
macro_rules! field_access {
    ($type:ident { $($field:ident)* }) => {
        #[allow(non_camel_case_types, clippy::enum_variant_names, clippy::upper_case_acronyms)]
        enum Index { $($field,)* }

        impl $type {
            #[allow(unused_variables)]
            pub(crate) fn field(&self, index: usize) -> Option<&dyn $crate::Field> {
                $(if index == Index::$field as usize {
                    return Some(&self.$field);
                })*
                None
            }

            #[allow(unused_variables)]
            pub(crate) fn field_mut(&mut self, index: usize) -> Option<&mut dyn $crate::Field> {
                $(if index == Index::$field as usize {
                    return Some(&mut self.$field);
                })*
                None
            }
        }
    };
}

/// A field descriptor, given an expression for its value in a new object.
#[doc(hidden)]
#[macro_export]
macro_rules! field_desc {
    ($new:expr, $label:literal $(($access:ident))? $([$(
        $attribute:ident $(($($arg:ident = $value:literal),* $(,)?))?
    ),* $(,)?])?) => {
        $crate::field_desc_of(
            &$new,
            $label,
            $crate::field_desc!(@access $($access)?),
            vec![$($($crate::Attribute {
                name: $crate::private::Cow::Borrowed(stringify!($attribute)),
                args: $crate::private::Cow::Borrowed(&[$($((
                    $crate::private::Cow::Borrowed(stringify!($arg)),
                    $crate::private::Cow::Borrowed($value),
                )),*)?]),
            }),*)?],
        )
    };
    (@access) => { $crate::Access::ReadWrite };
    (@access private_set) => { $crate::Access::PrivateSet };
    (@access read_only) => { $crate::Access::ReadOnly };
    (@access hidden) => { $crate::Access::Hidden };
}

/// Declares an enum that a field can hold: a number with names for its known values, as C# enums are. Files and mods can
/// have other values, which are kept.
///
/// ```
/// sb_fields::named_values! {
///     /// How the ceremony was started.
///     pub Ceremony: u8 as "SoulsFormats.Example+Ceremony" {
///         WHITE_SPIRIT "WhiteSpirit" = 0,
///         INVASION_A "InvasionA" = 1,
///     }
/// }
///
/// assert_eq!(Ceremony::INVASION_A.name(), Some("InvasionA"));
/// assert_eq!(Ceremony(9).name(), None);
/// ```
#[macro_export]
macro_rules! named_values {
    ($($(#[$meta:meta])* $vis:vis $type:ident: $repr:ident as $name:literal {
        $($(#[$option_meta:meta])* $option:ident $label:literal = $value:literal),* $(,)?
    })*) => {$(
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
        $vis struct $type(pub $repr);

        impl $type {
            $($(#[$option_meta])* pub const $option: Self = Self($value);)*

            pub const DESC: $crate::EnumDesc = $crate::EnumDesc {
                name: $crate::private::Cow::Borrowed($name),
                repr: $crate::named_values!(@repr $repr),
                options: $crate::private::Cow::Borrowed(&[$($crate::EnumOption {
                    name: $crate::private::Cow::Borrowed($label),
                    value: $value,
                }),*]),
                closed: false,
            };

            /// The C# name of the value, if it has one.
            pub fn name(self) -> Option<&'static str> {
                match self.0 {
                    $($value => Some($label),)*
                    _ => None,
                }
            }
        }

        const _: () = {
            static DESC: $crate::EnumDesc = $type::DESC;

            impl $crate::Field for $type {
                fn field_type() -> $crate::FieldType {
                    $crate::FieldType::Enum($crate::EnumRef::Static(&DESC))
                }

                fn get(&self) -> $crate::Value {
                    $crate::EnumValue { ty: $crate::EnumRef::Static(&DESC), value: self.0.into() }.into()
                }

                fn set(&mut self, value: $crate::Value) -> $crate::Result<()> {
                    if let $crate::Value::Enum(value) = Self::field_type().convert(value)? {
                        // Converting checked the range
                        self.0 = value.value as $repr;
                    }
                    Ok(())
                }
            }
        };
    )*};
    (@repr i8) => { $crate::EnumRepr::I8 };
    (@repr u8) => { $crate::EnumRepr::U8 };
    (@repr i16) => { $crate::EnumRepr::I16 };
    (@repr u16) => { $crate::EnumRepr::U16 };
    (@repr i32) => { $crate::EnumRepr::I32 };
    (@repr u32) => { $crate::EnumRepr::U32 };
    (@repr i64) => { $crate::EnumRepr::I64 };
}

/// Declares an enum with fields in its variants, for a C# abstract class whose subclasses are only told apart by type,
/// and gives it access by C# name. Setting it to an object of another of the types changes the variant.
///
/// ```
/// sb_fields::any_of! {
///     #[derive(Debug, Clone, PartialEq)]
///     pub enum Shape as "SoulsFormats.Example+Shape" {
///         Point as "SoulsFormats.Example+Shape+Point" {},
///         Circle as "SoulsFormats.Example+Shape+Circle" { radius "Radius": f32 = 1.0 },
///     }
/// }
/// ```
#[macro_export]
macro_rules! any_of {
    ($(#[$meta:meta])* $vis:vis enum $type:ident as $name:literal {
        $($(#[$variant_meta:meta])* $variant:ident as $variant_name:literal {
            $($(#[$field_meta:meta])* $field:ident $label:literal $(($access:ident))? $([$($attribute:tt)*])?:
                $field_type:ty = $default:expr),* $(,)?
        }),* $(,)?
    }) => {
        $(#[$meta])*
        $vis enum $type {
            $($(#[$variant_meta])* $variant { $($(#[$field_meta])* $field: $field_type),* },)*
        }

        const _: () = {
            // One module per variant, for its descriptor
            $(#[allow(non_snake_case)]
            mod $variant {
                #[allow(unused_imports)]
                use super::*;

                pub(super) static TYPE: $crate::private::LazyLock<$crate::TypeDesc> =
                    $crate::private::LazyLock::new(|| $crate::TypeDesc {
                        name: $crate::private::Cow::Borrowed($variant_name),
                        variant_of: Some($crate::private::Cow::Borrowed($name)),
                        fields: vec![$({
                            let new: $field_type = $default;
                            $crate::field_desc!(new, $label $(($access))? $([$($attribute)*])?)
                        }),*],
                    });
            })*

            impl $type {
                fn field(&self, index: usize) -> Option<&dyn $crate::Field> {
                    match self {
                        $(Self::$variant { $($field),* } => {
                            let fields: &[&dyn $crate::Field] = &[$($field),*];
                            fields.get(index).copied()
                        })*
                    }
                }

                fn field_mut(&mut self, index: usize) -> Option<&mut dyn $crate::Field> {
                    match self {
                        $(Self::$variant { $($field),* } => {
                            let fields: Vec<&mut dyn $crate::Field> = vec![$($field),*];
                            fields.into_iter().nth(index)
                        })*
                    }
                }

                /// A new one, by its full C# type name.
                pub fn from_type_name(name: &str) -> Option<Self> {
                    match name {
                        $($variant_name => Some(Self::$variant { $($field: $default),* }),)*
                        _ => None,
                    }
                }
            }

            impl $crate::Object for $type {
                fn object_type(&self) -> $crate::TypeRef {
                    match self {
                        $(Self::$variant { .. } => $crate::TypeRef::Static(&$variant::TYPE),)*
                    }
                }

                fn get_at(&self, index: usize) -> Option<$crate::Value> {
                    self.field(index).map($crate::Field::get)
                }

                fn set_at(&mut self, index: usize, value: $crate::Value) -> $crate::Result<()> {
                    let len = $crate::Object::object_type(self).fields.len();
                    self.field_mut(index).ok_or($crate::FieldError::OutOfRange { index, len })?.set(value)
                }

                fn node_at(&self, index: usize) -> $crate::Node<'_> {
                    self.field(index).map_or($crate::Node::Leaf, $crate::Field::node)
                }

                fn node_at_mut(&mut self, index: usize) -> $crate::NodeMut<'_> {
                    self.field_mut(index).map_or($crate::NodeMut::Leaf, $crate::Field::node_mut)
                }
            }

            impl $crate::Field for $type {
                fn field_type() -> $crate::FieldType {
                    $crate::FieldType::AnyOf(
                        $crate::private::Cow::Borrowed($name),
                        vec![$($crate::TypeRef::Static(&$variant::TYPE)),*],
                    )
                }

                fn get(&self) -> $crate::Value {
                    $crate::snapshot(self).into()
                }

                fn set(&mut self, value: $crate::Value) -> $crate::Result<()> {
                    let mismatch = |value: String| $crate::FieldError::Mismatch { expected: $name.to_string(), value };
                    match value {
                        $crate::Value::Object(object) => {
                            let mut new = Self::from_type_name(&object.ty.name)
                                .ok_or_else(|| mismatch(object.ty.name.to_string()))?;
                            $crate::assign(&mut new, &object)?;
                            *self = new;
                            Ok(())
                        }
                        value => Err(mismatch(value.to_string())),
                    }
                }

                fn node(&self) -> $crate::Node<'_> {
                    $crate::Node::Object(self)
                }

                fn node_mut(&mut self) -> $crate::NodeMut<'_> {
                    $crate::NodeMut::Object(self)
                }
            }
        };
    };
}
