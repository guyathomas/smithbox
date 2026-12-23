use sb_io::{Error, Reader, Result, Writer};

/// Deeper than any search tree in the games or made by the editor (10 levels at most).
const MAX_DEPTH: usize = 100;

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
    ($($type:ident: $repr:ident $desc:ident as $name:literal { $($option:ident)* })*) => {$(
        static $desc: sb_fields::EnumDesc = sb_fields::EnumDesc {
            name: std::borrow::Cow::Borrowed($name),
            repr: sb_fields::EnumRepr::$repr,
            options: std::borrow::Cow::Borrowed(&[$(sb_fields::EnumOption {
                name: std::borrow::Cow::Borrowed(stringify!($option)),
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

/// Limits what a damaged file whose lists overlap, or whose tree contains itself, can take.
pub(crate) struct Budget {
    left: u64,
}

impl Budget {
    /// Nothing in a sound file is used twice, so its lists can't be much larger than the file. The margin allows for
    /// tools that let equal lists share their data.
    pub fn new(br: &Reader) -> Self {
        Self { left: br.data().len() as u64 * 4 + (1 << 16) }
    }

    pub fn take(&mut self, count: usize, size: usize) -> Result<()> {
        self.left = (count as u64)
            .checked_mul(size as u64)
            .and_then(|total| self.left.checked_sub(total))
            .ok_or_else(|| Error::invalid_data("The file's lists are larger than the file; it is likely damaged"))?;
        Ok(())
    }
}

pub(crate) fn check_depth(depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(Error::invalid_data(format!("A search tree has more than {MAX_DEPTH} levels")));
    }
    Ok(())
}

/// A count from a file, which can't be negative.
pub(crate) fn count(value: impl Into<i64>) -> Result<usize> {
    let value = value.into();
    usize::try_from(value).map_err(|_| Error::invalid_data(format!("Negative count: {value}")))
}

/// Reads one item after the other. Doesn't make room for them all first, as the count can be wrong.
pub(crate) fn read_list<T>(count: usize, read: impl FnMut() -> Result<T>) -> Result<Vec<T>> {
    std::iter::repeat_with(read).take(count).collect()
}

/// Reads a list of i32 stored elsewhere in the file.
pub(crate) fn get_i32s(br: &mut Reader, budget: &mut Budget, offset: i32, length: i32) -> Result<Vec<i32>> {
    let length = count(length)?;
    budget.take(length, 4)?;
    br.get_i32s(offset.into(), length)
}

/// The part of a list that an index and a count from a file name. An empty part can be anywhere.
pub(crate) fn part<'a, T>(list: &'a [T], index: i32, length: i32, what: &str) -> Result<&'a [T]> {
    let length = count(length)?;
    if length == 0 {
        return Ok(&[]);
    }
    usize::try_from(index).ok().and_then(|start| list.get(start..start.checked_add(length)?)).ok_or_else(|| {
        Error::invalid_data(format!("{length} {what} from {index} on don't exist (there are {})", list.len()))
    })
}

/// The count of a list as the formats store it.
pub(crate) fn len32<T>(list: &[T]) -> Result<i32> {
    i32::try_from(list.len()).map_err(|_| Error::invalid_operation("A list is too long for the format"))
}

pub(crate) fn len16<T>(list: &[T], what: &str) -> Result<i16> {
    i16::try_from(list.len())
        .map_err(|_| Error::invalid_operation(format!("{} {what} are more than the format can hold", list.len())))
}

/// The position as the formats store it.
pub(crate) fn pos32(bw: &Writer) -> Result<i32> {
    i32::try_from(bw.position()).map_err(|_| Error::invalid_operation("The file is too large for the format"))
}

/// What follows the last thing the file points at.
pub(crate) fn trailing_data(br: &mut Reader, end: i64) -> Result<Vec<u8>> {
    match usize::try_from(br.length().saturating_sub(end)) {
        Ok(length) if length > 0 => Ok(br.get_bytes(end, length)?.to_vec()),
        _ => Ok(Vec::new()),
    }
}

/// Fails if an index is outside a list of that length, before a file is written.
pub(crate) fn check_index(length: usize, index: i32, what: impl FnOnce() -> String) -> Result<()> {
    match usize::try_from(index) {
        Ok(i) if i < length => Ok(()),
        _ => Err(Error::invalid_operation(format!("{}: index out of range: {index}", what()))),
    }
}
