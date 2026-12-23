use sb_io::{Error, Reader, Result, Writer};

/// Declares an enum stored as a number, where any value that isn't listed is an error (`ReadEnum` in SoulsFormats).
macro_rules! file_enum {
    ($(#[$meta:meta])* $name:ident: $repr:ty { $($(#[$variant_meta:meta])* $variant:ident = $value:literal,)* }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        #[repr($repr)]
        pub enum $name {
            $($(#[$variant_meta])* $variant = $value,)*
        }

        impl TryFrom<$repr> for $name {
            type Error = sb_io::Error;

            fn try_from(value: $repr) -> sb_io::Result<Self> {
                match value {
                    $($value => Ok(Self::$variant),)*
                    _ => Err(sb_io::Error::invalid_data(format!("0x{value:X} is not a known {}", stringify!($name)))),
                }
            }
        }
    };
}
pub(crate) use file_enum;

/// Gives enums that only have their known values access by C# name.
macro_rules! enums {
    ($($type:ident: $repr:ident $desc:ident as $name:literal { $($option:ident $label:literal)* })*) => {$(
        static $desc: sb_fields::EnumDesc = sb_fields::EnumDesc {
            name: std::borrow::Cow::Borrowed($name),
            repr: sb_fields::EnumRepr::$repr,
            options: std::borrow::Cow::Borrowed(&[$(sb_fields::EnumOption {
                name: std::borrow::Cow::Borrowed($label),
                value: $type::$option as i64,
            }),*]),
            closed: true,
        };

        impl sb_fields::Field for $type {
            fn field_type() -> sb_fields::FieldType {
                sb_fields::FieldType::Enum(sb_fields::EnumRef::Static(&$desc))
            }

            fn get(&self) -> sb_fields::Value {
                sb_fields::EnumValue { ty: sb_fields::EnumRef::Static(&$desc), value: *self as i64 }.into()
            }

            fn set(&mut self, value: sb_fields::Value) -> sb_fields::Result<()> {
                let number = Self::field_type().convert(value)?.as_integer();
                // The conversion only lets these through
                if let Some(known) = [$($type::$option),*].into_iter().find(|option| Some(*option as i128) == number) {
                    *self = known;
                }
                Ok(())
            }
        }
    )*};
}
pub(crate) use enums;

/// A count or length from a file, which can't be negative.
pub(crate) fn count(value: i32) -> Result<usize> {
    usize::try_from(value).map_err(|_| Error::invalid_data(format!("Negative count: {value}")))
}

/// The count of a list as the formats store it.
pub(crate) fn len32<T>(list: &[T]) -> Result<i32> {
    i32::try_from(list.len()).map_err(|_| Error::invalid_operation("A list is too long for the format"))
}

/// The position as the formats store it.
pub(crate) fn pos32(bw: &Writer) -> Result<i32> {
    to_i32(bw.position())
}

pub(crate) fn to_i32(value: i64) -> Result<i32> {
    i32::try_from(value).map_err(|_| Error::invalid_operation("The file is too large for the format"))
}

/// Fills a reserved offset with the current position.
pub(crate) fn fill_position(bw: &mut Writer, name: String) -> Result<()> {
    let position = pos32(bw)?;
    bw.fill_i32(name, position)
}

pub(crate) fn read_array<const N: usize>(br: &mut Reader) -> Result<[u8; N]> {
    let mut bytes = [0; N];
    bytes.copy_from_slice(br.read_bytes(N)?);
    Ok(bytes)
}

/// Asserts a run of unused 32-bit values.
pub(crate) fn assert_zeros(br: &mut Reader, count: usize) -> Result<()> {
    for _ in 0..count {
        br.assert_i32(&[0])?;
    }
    Ok(())
}

/// Limits how much is read by offset in total. All the offsets of a damaged file can point to the same data, which would
/// take the square of the file's size.
pub(crate) struct Budget(usize);

impl Budget {
    pub(crate) fn new(br: &Reader) -> Self {
        Self(br.data().len().saturating_mul(16).saturating_add(1 << 16))
    }

    pub(crate) fn take(&mut self, size: usize) -> Result<()> {
        self.0 = self
            .0
            .checked_sub(size)
            .ok_or_else(|| Error::invalid_data("The file refers to the same data too many times"))?;
        Ok(())
    }

    /// Charges for a list before it is read.
    pub(crate) fn take_list(&mut self, count: usize, size: usize) -> Result<()> {
        self.take(count.saturating_mul(size))
    }

    pub(crate) fn get_utf16(&mut self, br: &mut Reader, offset: i64) -> Result<String> {
        let text = br.get_utf16(offset)?;
        self.take(text.len())?;
        Ok(text)
    }
}
