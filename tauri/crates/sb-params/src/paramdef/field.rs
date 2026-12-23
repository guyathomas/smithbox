use super::ParamDef;
use crate::dotnet;
use crate::param_util::{self, is_array_type, is_bit_type, value_size};
use crate::Value;
use regex::Regex;
use sb_io::{Error, Reader, Result, Writer};
use serde::Serialize;
use std::collections::HashMap;
use std::fmt::{self, Display};
use std::sync::LazyLock;

/// Supported primitive field types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum DefType {
    /// Signed 1-byte integer
    #[serde(rename = "s8")]
    S8,
    /// Unsigned 1-byte integer
    #[serde(rename = "u8")]
    U8,
    /// Signed 2-byte integer
    #[serde(rename = "s16")]
    S16,
    /// Unsigned 2-byte integer
    #[serde(rename = "u16")]
    U16,
    /// Signed 4-byte integer
    #[serde(rename = "s32")]
    S32,
    /// Unsigned 4-byte integer
    #[serde(rename = "u32")]
    U32,
    /// 4-byte integer representing a boolean
    #[serde(rename = "b32")]
    B32,
    /// Single-precision floating point value
    #[serde(rename = "f32")]
    F32,
    /// Single-precision floating point value representing an angle
    #[serde(rename = "angle32")]
    Angle32,
    /// Double-precision floating point value
    #[serde(rename = "f64")]
    F64,
    /// Byte or array of bytes used for padding or placeholding
    #[serde(rename = "dummy8")]
    Dummy8,
    /// Fixed-width Shift JIS string
    #[serde(rename = "fixstr")]
    FixStr,
    /// Fixed-width UTF-16 string
    #[serde(rename = "fixstrW")]
    FixStrW,
}

impl DefType {
    /// In the order of the C# enum, whose numbers a def may use instead of a name.
    pub const ALL: [Self; 13] = [
        Self::S8,
        Self::U8,
        Self::S16,
        Self::U16,
        Self::S32,
        Self::U32,
        Self::B32,
        Self::F32,
        Self::Angle32,
        Self::F64,
        Self::Dummy8,
        Self::FixStr,
        Self::FixStrW,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::S8 => "s8",
            Self::U8 => "u8",
            Self::S16 => "s16",
            Self::U16 => "u16",
            Self::S32 => "s32",
            Self::U32 => "u32",
            Self::B32 => "b32",
            Self::F32 => "f32",
            Self::Angle32 => "angle32",
            Self::F64 => "f64",
            Self::Dummy8 => "dummy8",
            Self::FixStr => "fixstr",
            Self::FixStrW => "fixstrW",
        }
    }

    pub fn parse(text: &str) -> Result<Self> {
        let number = dotnet::parse_enum(text, |name| {
            Self::ALL.iter().position(|t| t.name() == name).and_then(|i| i32::try_from(i).ok())
        })?;
        usize::try_from(number)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
            .ok_or_else(|| Error::invalid_data(format!("\"{text}\" is not a field type.")))
    }
}

impl Display for DefType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Flags that control editor behavior for a field.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct EditFlags(pub i32);

impl EditFlags {
    /// Value is editable and does not wrap.
    pub const NONE: Self = Self(0);
    /// Value wraps around when scrolled past the minimum or maximum.
    pub const WRAP: Self = Self(1);
    /// Value may not be edited.
    pub const LOCK: Self = Self(4);

    pub fn has(self, flag: Self) -> bool {
        self.0 & flag.0 == flag.0
    }

    pub fn parse(text: &str) -> Result<Self> {
        dotnet::parse_enum(text, |name| match name {
            "None" => Some(0),
            "Wrap" => Some(1),
            "Lock" => Some(4),
            _ => None,
        })
        .map(Self)
    }
}

impl Display for EditFlags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            0 => f.write_str("None"),
            1 => f.write_str("Wrap"),
            4 => f.write_str("Lock"),
            5 => f.write_str("Wrap, Lock"),
            unknown => write!(f, "{unknown}"),
        }
    }
}

/// Information about a field present in each row in a param.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Field {
    /// Name to display in the editor.
    pub display_name: String,

    /// Type of value to display in the editor.
    pub display_type: DefType,

    /// Printf-style format string to apply to the value in the editor.
    pub display_format: String,

    /// Default value for new rows. None for types without one in version 203.
    pub default: Option<Value>,

    /// Minimum valid value.
    pub minimum: Option<Value>,

    /// Maximum valid value.
    pub maximum: Option<Value>,

    /// Amount of increase or decrease per step when scrolling in the editor.
    pub increment: Option<Value>,

    /// Flags determining behavior of the field in the editor.
    pub edit_flags: EditFlags,

    /// Number of elements for array types; only supported for dummy8, fixstr, and fixstrW.
    pub array_length: i32,

    /// Optional description of the field.
    pub description: Option<String>,

    /// Type of the value in the engine; may be an enum type.
    pub internal_type: String,

    /// Name of the value in the engine; not present before version 102, where it is empty.
    pub internal_name: String,

    /// Number of bits used by a bitfield; -1 when not used.
    pub bit_size: i32,

    /// Fields are ordered by this value in the editor; not present before version 104.
    pub sort_id: i32,

    /// Unknown; appears to be an identifier. Only supported in versions >= 200, only present in version 202 so far.
    pub unk_b8: Option<String>,

    /// Unknown; appears to be a param type. Only supported in versions >= 200, only present in version 202 so far.
    pub unk_c0: Option<String>,

    /// Unknown; appears to be a display string. Only supported in versions >= 200, only present in version 202 so far.
    pub unk_c8: Option<String>,

    /// The first regulation version this field was introduced in, or 0 if the field has always existed. This is not
    /// part of the binary paramdef format and only exists in XML paramdefs.
    pub first_regulation_version: u64,

    /// The first regulation version that this field no longer exists in, or 0 if the field is never removed. This is
    /// not part of the binary paramdef format and only exists in XML paramdefs.
    pub removed_regulation_version: u64,
}

static ARRAY_LENGTH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?<name>.+?)\s*\[\s*(?<length>\d+)\s*\]\s*$").expect("valid pattern"));
static BIT_SIZE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?<name>.+?)\s*:\s*(?<size>\d+)\s*$").expect("valid pattern"));

/// Matches a name followed by a number, e.g. `pad[3]` or `flag:1`.
fn split_name(pattern: &Regex, text: &str) -> Result<Option<(String, i32)>> {
    pattern
        .captures(text)
        .map(|captures| Ok((captures[1].to_string(), dotnet::parse_integer(&captures[2])?)))
        .transpose()
}

impl Field {
    /// Creates a field with the given type, name, and appropriate default values.
    pub fn new(def: &ParamDef, display_type: DefType, internal_name: &str) -> Self {
        let variable = def.variable_editor_value_types();
        Self {
            display_name: internal_name.into(),
            display_type,
            display_format: param_util::default_format(display_type).into(),
            default: param_util::default_default(variable, display_type),
            minimum: param_util::default_minimum(variable, display_type),
            maximum: param_util::default_maximum(variable, display_type),
            increment: param_util::default_increment(variable, display_type),
            edit_flags: param_util::default_edit_flags(display_type),
            array_length: 1,
            description: None,
            internal_type: display_type.name().into(),
            internal_name: internal_name.into(),
            bit_size: -1,
            sort_id: 0,
            unk_b8: None,
            unk_c0: None,
            unk_c8: None,
            first_regulation_version: 0,
            removed_regulation_version: 0,
        }
    }

    /// Whether the field exists in a regulation version, if its paramdef is version aware.
    pub fn is_valid_for_regulation_version(&self, version: u64) -> bool {
        version >= self.first_regulation_version
            && (self.removed_regulation_version == 0 || version < self.removed_regulation_version)
    }

    pub(super) fn read(br: &mut Reader, def: &ParamDef) -> Result<Self> {
        let version = def.format_version;
        let offsets = def.uses_string_offsets();

        let mut field = Self::new(def, DefType::F32, "");
        field.display_name = if offsets {
            let offset = br.read_varint()?;
            br.get_utf16(offset)?
        } else if def.unicode {
            br.read_fix_str_w(0x40)?
        } else {
            br.read_fix_str(0x40)?
        };

        field.display_type = DefType::parse(&br.read_fix_str(8)?)?;
        field.display_format = br.read_fix_str(8)?;

        if version >= 203 {
            br.assert_pattern(0x10, 0x00)?;
        } else {
            field.default = Some(Value::F32(br.read_f32()?));
            field.minimum = Some(Value::F32(br.read_f32()?));
            field.maximum = Some(Value::F32(br.read_f32()?));
            field.increment = Some(Value::F32(br.read_f32()?));
        }

        field.edit_flags = EditFlags(br.read_i32()?);

        let byte_count = br.read_i32()?;
        let size = value_size(field.display_type) as i32;
        let is_array = is_array_type(field.display_type);
        if !is_array && byte_count != size || is_array && byte_count % size != 0 {
            return Err(Error::invalid_data(format!(
                "Unexpected byte count {byte_count} for type {}.",
                field.display_type
            )));
        }
        field.array_length = byte_count / size;

        let description_offset = br.read_varint()?;
        if description_offset != 0 {
            field.description = Some(if def.unicode {
                br.get_utf16(description_offset)?
            } else {
                br.get_shift_jis(description_offset)?
            });
        }

        let read_name = |br: &mut Reader| -> Result<String> {
            let text = if offsets {
                let offset = br.read_varint()?;
                br.get_ascii(offset)?
            } else {
                br.read_fix_str(0x20)?
            };
            Ok(text.trim().to_string())
        };

        field.internal_type = read_name(br)?;

        if version >= 102 {
            field.internal_name = read_name(br)?;

            if let Some((name, bit_size)) = split_name(&BIT_SIZE, &field.internal_name)? {
                field.internal_name = name;
                field.bit_size = bit_size;
            }

            if is_array {
                let array = split_name(&ARRAY_LENGTH, &field.internal_name)?;
                let length = array.as_ref().map_or(1, |(_, length)| *length);
                if length != field.array_length {
                    return Err(Error::invalid_data(format!(
                        "Mismatched array length in {} with byte count {byte_count}.",
                        field.internal_name
                    )));
                }
                if let Some((name, _)) = array {
                    field.internal_name = name;
                }
            }
        }

        if version >= 104 {
            field.sort_id = br.read_i32()?;
        }

        if version >= 200 {
            br.assert_i32(&[0])?;
            let unk_b8_offset = br.read_i64()?;
            let unk_c0_offset = br.read_i64()?;
            let unk_c8_offset = br.read_i64()?;

            if unk_b8_offset != 0 {
                field.unk_b8 = Some(br.get_ascii(unk_b8_offset)?);
            }
            if unk_c0_offset != 0 {
                field.unk_c0 = Some(br.get_ascii(unk_c0_offset)?);
            }
            if unk_c8_offset != 0 {
                field.unk_c8 = Some(br.get_utf16(unk_c8_offset)?);
            }
        } else if version >= 106 {
            br.assert_i32(&[0])?;
            br.assert_i32(&[0])?;
            br.assert_i32(&[0])?;
        }

        if version >= 203 {
            field.default = read_variable_value(br, field.display_type)?;
            field.minimum = read_variable_value(br, field.display_type)?;
            field.maximum = read_variable_value(br, field.display_type)?;
            field.increment = read_variable_value(br, field.display_type)?;
        }

        Ok(field)
    }

    pub(super) fn write(&self, bw: &mut Writer, def: &ParamDef, index: usize) -> Result<()> {
        let version = def.format_version;
        let offsets = def.uses_string_offsets();

        let display_name_padding = if version >= 104 { 0x00 } else { 0x20 };
        if offsets {
            bw.reserve_varint(format!("DisplayNameOffset{index}"))?;
        } else if def.unicode {
            bw.write_fix_str_w(&self.display_name, 0x40, display_name_padding);
        } else {
            bw.write_fix_str(&self.display_name, 0x40, display_name_padding);
        }

        let padding = if version >= 106 { 0x00 } else { 0x20 };
        bw.write_fix_str(self.display_type.name(), 8, padding);
        bw.write_fix_str(&self.display_format, 8, padding);

        let values = [&self.default, &self.minimum, &self.maximum, &self.increment];
        if version >= 203 {
            bw.write_pattern(0x10, 0x00);
        } else {
            for value in values {
                bw.write_f32(value.as_ref().map_or(Ok(0.0), Value::to_f32)?);
            }
        }

        bw.write_i32(self.edit_flags.0);
        let length = if is_array_type(self.display_type) { self.array_length } else { 1 };
        bw.write_i32((value_size(self.display_type) as i32).wrapping_mul(length));
        bw.reserve_varint(format!("DescriptionOffset{index}"))?;

        if offsets {
            bw.reserve_varint(format!("InternalTypeOffset{index}"))?;
        } else {
            bw.write_fix_str(&self.internal_type, 0x20, padding);
        }

        if offsets {
            bw.reserve_varint(format!("InternalNameOffset{index}"))?;
        } else if version >= 102 {
            bw.write_fix_str(&self.full_internal_name(), 0x20, padding);
        }

        if version >= 104 {
            bw.write_i32(self.sort_id);
        }

        if version >= 200 {
            bw.write_i32(0);
            bw.reserve_i64(format!("UnkB8Offset{index}"))?;
            bw.reserve_i64(format!("UnkC0Offset{index}"))?;
            bw.reserve_i64(format!("UnkC8Offset{index}"))?;
        } else if version >= 106 {
            bw.write_i32s(&[0, 0, 0]);
        }

        if version >= 203 {
            for value in values {
                write_variable_value(bw, self.display_type, value.as_ref())?;
            }
        }
        Ok(())
    }

    pub(super) fn write_strings(
        &self,
        bw: &mut Writer,
        def: &ParamDef,
        index: usize,
        shared_string_offsets: &mut HashMap<String, i64>,
    ) -> Result<()> {
        if def.uses_string_offsets() {
            bw.fill_varint(format!("DisplayNameOffset{index}"), bw.position())?;
            bw.write_utf16(&self.display_name, true);
        }

        let mut description_offset = 0;
        if let Some(description) = &self.description {
            description_offset = bw.position();
            if def.unicode {
                bw.write_utf16(description, true);
            } else {
                bw.write_shift_jis(description, true);
            }
        }
        bw.fill_varint(format!("DescriptionOffset{index}"), description_offset)?;

        if def.uses_string_offsets() {
            bw.fill_varint(format!("InternalTypeOffset{index}"), bw.position())?;
            bw.write_ascii(&self.internal_type, true);

            bw.fill_varint(format!("InternalNameOffset{index}"), bw.position())?;
            bw.write_ascii(&self.full_internal_name(), true);
        }

        if def.format_version >= 200 {
            // One table for both encodings, as in SoulsFormats: a text used as ASCII first and UTF-16 later is written
            // once, as ASCII
            let mut write_shared = |bw: &mut Writer, text: &Option<String>, unicode: bool| -> i64 {
                let Some(text) = text else { return 0 };
                *shared_string_offsets.entry(text.clone()).or_insert_with(|| {
                    let offset = bw.position();
                    if unicode {
                        bw.write_utf16(text, true);
                    } else {
                        bw.write_ascii(text, true);
                    }
                    offset
                })
            };
            let offset = write_shared(bw, &self.unk_b8, false);
            bw.fill_i64(format!("UnkB8Offset{index}"), offset)?;
            let offset = write_shared(bw, &self.unk_c0, false);
            bw.fill_i64(format!("UnkC0Offset{index}"), offset)?;
            let offset = write_shared(bw, &self.unk_c8, true);
            bw.fill_i64(format!("UnkC8Offset{index}"), offset)?;
        }
        Ok(())
    }

    /// The internal name with the bit size or array length after it. This formatting is almost 100% accurate in DS1,
    /// less so in BB, and a complete crapshoot in DS3. C'est la vie.
    fn full_internal_name(&self) -> String {
        if self.bit_size != -1 {
            format!("{}:{}", self.internal_name, self.bit_size)
        } else if is_array_type(self.display_type) {
            format!("{}[{}]", self.internal_name, self.array_length)
        } else {
            self.internal_name.clone()
        }
    }
}

/// The field as XML paramdefs write it, without the default: `u8 flag:1`, `dummy8 pad[3]`, `f32 x`.
impl Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.display_type, self.internal_name)?;
        if is_bit_type(self.display_type) && self.bit_size != -1 {
            write!(f, ":{}", self.bit_size)
        } else if is_array_type(self.display_type) {
            write!(f, "[{}]", self.array_length)
        } else {
            Ok(())
        }
    }
}

fn read_variable_value(br: &mut Reader, display_type: DefType) -> Result<Option<Value>> {
    Ok(match display_type {
        DefType::F32 | DefType::Angle32 => {
            let value = br.read_f32()?;
            br.assert_i32(&[0])?;
            Some(Value::F32(value))
        }
        DefType::F64 => Some(Value::F64(br.read_f64()?)),
        // Given that there are 8 bytes available, these could possibly be offsets
        DefType::Dummy8 | DefType::FixStr | DefType::FixStrW => {
            br.assert_i64(&[0])?;
            None
        }
        _ => {
            let value = br.read_i32()?;
            br.assert_i32(&[0])?;
            Some(Value::I32(value))
        }
    })
}

fn write_variable_value(bw: &mut Writer, display_type: DefType, value: Option<&Value>) -> Result<()> {
    match display_type {
        DefType::F32 | DefType::Angle32 => {
            bw.write_f32(value.map_or(Ok(0.0), Value::to_f32)?);
            bw.write_i32(0);
        }
        DefType::F64 => bw.write_f64(value.map_or(Ok(0.0), Value::to_f64)?),
        DefType::Dummy8 | DefType::FixStr | DefType::FixStrW => bw.write_i64(0),
        _ => {
            bw.write_i32(value.map_or(Ok(0), Value::to_i32)?);
            bw.write_i32(0);
        }
    }
    Ok(())
}
