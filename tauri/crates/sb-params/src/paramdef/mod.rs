//! A companion format to params that describes each field present in the rows. Extension: .def, .paramdef, and .xml for
//! the form Smithbox ships.

mod field;
mod xml;

pub use field::{DefType, EditFlags, Field};
pub use xml::{xml_text, CURRENT_XML_VERSION};

use crate::param_util::{bit_limit, is_array_type, is_bit_type, value_size};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::Serialize;
use std::collections::HashMap;
use std::fmt::{self, Display};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParamDef {
    /// Indicates a revision of the row data structure.
    pub data_version: i16,

    /// Identifies corresponding params and paramdefs.
    pub param_type: String,

    /// True for PS3 and X360 games, otherwise false.
    pub big_endian: bool,

    /// If true, certain strings are written as UTF-16; if false, as Shift JIS.
    pub unicode: bool,

    /// Determines format of the file.
    ///
    /// - 101 - Enchanted Arms, Chromehounds, Armored Core 4/For Answer/V/Verdict Day, Shadow Assault: Tenchu
    /// - 102 - Demon's Souls
    /// - 103 - Ninja Blade, Another Century's Episode: R
    /// - 104 - Dark Souls, Steel Battalion: Heavy Armor
    /// - 106 - Elden Ring (deprecated ObjectParam)
    /// - 201 - Bloodborne
    /// - 202 - Dark Souls 3
    /// - 203 - Elden Ring
    pub format_version: i16,

    /// Fields in each param row, in order of appearance.
    pub fields: Vec<Field>,

    /// The fields say which regulation versions they exist in, so the def can be applied to older params that have a
    /// different layout than the latest ones.
    pub version_aware: bool,
}

impl Default for ParamDef {
    /// A paramdef formatted for DS1.
    fn default() -> Self {
        Self {
            data_version: 0,
            param_type: String::new(),
            big_endian: false,
            unicode: false,
            format_version: 104,
            fields: Vec::new(),
            version_aware: false,
        }
    }
}

impl Display for ParamDef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} v{}", self.param_type, self.data_version)
    }
}

impl ParamDef {
    /// Whether field default, minimum, maximum, and increment may be variable type. If false, they are always floats.
    pub fn variable_editor_value_types(&self) -> bool {
        self.format_version >= 203
    }

    /// Whether names are stored after the fields rather than in fixed-size blocks.
    fn uses_string_offsets(&self) -> bool {
        self.format_version >= 202 || (106..200).contains(&self.format_version)
    }

    /// The size of each row's data, counting every field whatever regulation version it belongs to. For a version
    /// aware def, use `Layout::of` or filter it first.
    pub fn row_size(&self) -> i64 {
        self.fields_size(self.fields.len())
    }

    /// The size of the first fields. Bit fields share their bytes with the ones before them if those use as many bits
    /// in total, whether signed or not, unlike in `Layout::of`.
    pub(crate) fn fields_size(&self, field_count: usize) -> i64 {
        let fields = &self.fields[..field_count.min(self.fields.len())];
        let mut size = 0;
        let mut i = 0;
        while i < fields.len() {
            let field = &fields[i];
            let length = if is_array_type(field.display_type) { field.array_length.into() } else { 1 };
            size += i64::from(value_size(field.display_type)) * length;

            if is_bit_type(field.display_type) && field.bit_size != -1 {
                let limit = bit_limit(field.display_type);
                let mut bit_offset = i64::from(field.bit_size);
                while let Some(next) = fields.get(i + 1) {
                    if next.bit_size == -1
                        || bit_limit(next.display_type) != limit
                        || bit_offset + i64::from(next.bit_size) > i64::from(limit.unwrap_or(0))
                    {
                        break;
                    }
                    bit_offset += i64::from(next.bit_size);
                    i += 1;
                }
            }
            i += 1;
        }
        size
    }

    /// For a version aware def, the def with only the fields that exist in a regulation version, e.g. to write it as
    /// binary.
    pub fn filtered_for_regulation_version(&self, version: u64) -> Result<Self> {
        if !self.version_aware {
            return Err(Error::invalid_operation("Version aware PARAMDEF required for filtering"));
        }
        Ok(Self {
            fields: self.fields.iter().filter(|f| f.is_valid_for_regulation_version(version)).cloned().collect(),
            version_aware: false,
            param_type: self.param_type.clone(),
            ..*self
        })
    }
}

impl SoulsFile for ParamDef {
    /// Paramdefs have nothing to recognise them by.
    fn matches(_: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("PARAMDEF can't be recognised by its contents."))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        let big_endian = br.get_i8(0x2C)? == -1;
        br.big_endian = big_endian;
        let format_version = br.get_i16(0x2E)?;
        br.varint_long = format_version >= 200;
        let mut def = Self { big_endian, format_version, ..Self::default() };

        br.read_i32()?; // File size
        let header_size = br.assert_i16(&[0x30, 0xFF])?;
        def.data_version = br.read_i16()?;
        let field_count = br.read_i16()?;
        let field_size = br.assert_i16(&[0x48, 0x68, 0x6C, 0x88, 0x8C, 0xAC, 0xB0, 0xD0])?;

        if format_version >= 202 {
            br.assert_i32(&[0])?;
            let offset = br.read_i64()?;
            def.param_type = br.get_shift_jis(offset)?;
            br.assert_i64(&[0])?;
            br.assert_i64(&[0])?;
            br.assert_i32(&[0])?;
        } else if (106..200).contains(&format_version) {
            let offset = br.read_i32()?;
            def.param_type = br.get_shift_jis(offset.into())?;
            br.assert_i64(&[0])?;
            br.assert_i64(&[0])?;
            br.assert_i64(&[0])?;
            br.assert_i32(&[0])?;
        } else {
            def.param_type = br.read_fix_str(0x20)?;
        }

        br.assert_i8(&[0, -1])?; // Big-endian
        def.unicode = br.read_bool()?;
        br.assert_i16(&[101, 102, 103, 104, 106, 201, 202, 203])?; // Format version
        if format_version >= 200 {
            br.assert_i64(&[0x38])?;
        }

        if header_size != if format_version >= 200 { 0xFF } else { 0x30 } {
            return Err(Error::invalid_data(format!(
                "Unexpected header size 0x{header_size:X} for version {format_version}."
            )));
        }

        if field_size_for(format_version) != Some(field_size) {
            return Err(Error::invalid_data(format!(
                "Unexpected field size 0x{field_size:X} for version {format_version}."
            )));
        }

        let field_count = usize::try_from(field_count)
            .map_err(|_| Error::invalid_data(format!("Paramdef has {field_count} fields.")))?;
        for _ in 0..field_count {
            def.fields.push(Field::read(br, &def)?);
        }
        Ok(def)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        if self.version_aware {
            return Err(Error::invalid_operation("Version aware PARAMDEFs cannot be written as binary."));
        }

        let version = self.format_version;
        bw.big_endian = self.big_endian;
        bw.varint_long = version >= 200;

        bw.reserve_i32("FileSize")?;
        bw.write_i16(if version >= 200 { 0xFF } else { 0x30 });
        bw.write_i16(self.data_version);
        bw.write_i16(self.field_count()?);
        bw.write_i16(field_size_for(version).ok_or_else(|| unknown_version(version))?);

        if version >= 202 {
            bw.write_i32(0);
            bw.reserve_varint("ParamTypeOffset")?;
            bw.write_i64s(&[0, 0]);
            bw.write_i32(0);
        } else if (106..200).contains(&version) {
            bw.reserve_varint("ParamTypeOffset")?;
            bw.write_i64s(&[0, 0, 0]);
            bw.write_i32(0);
        } else {
            bw.write_fix_str(&self.param_type, 0x20, if version >= 200 { 0x00 } else { 0x20 });
        }

        bw.write_i8(if self.big_endian { -1 } else { 0 });
        bw.write_bool(self.unicode);
        bw.write_i16(version);
        if version >= 200 {
            bw.write_i64(0x38);
        }

        for (i, field) in self.fields.iter().enumerate() {
            field.write(bw, self, i)?;
        }

        if self.uses_string_offsets() {
            bw.fill_varint("ParamTypeOffset", bw.position())?;
            bw.write_shift_jis(&self.param_type, true);
        }

        let field_strings_start = bw.position();
        let mut shared_string_offsets = HashMap::new();
        for (i, field) in self.fields.iter().enumerate() {
            field.write_strings(bw, self, i, &mut shared_string_offsets)?;
        }

        // This entire heuristic seems extremely dubious
        if version == 104 || version == 201 {
            bw.pad_relative(field_strings_start, 0x10)?;
        } else {
            if version >= 202 && bw.position() % 0x10 == 0 {
                bw.write_pattern(0x10, 0x00);
            }
            bw.pad(0x10)?;
        }
        let size = i32::try_from(bw.position()).map_err(|_| Error::invalid_operation("The paramdef is too large."))?;
        bw.fill_i32("FileSize", size)
    }

    fn validate(&self) -> Result<()> {
        field_size_for(self.format_version).map(|_| ()).ok_or_else(|| unknown_version(self.format_version))
    }
}

impl ParamDef {
    fn field_count(&self) -> Result<i16> {
        i16::try_from(self.fields.len())
            .map_err(|_| Error::invalid_operation(format!("{self} has more than {} fields.", i16::MAX)))
    }
}

fn unknown_version(version: i16) -> Error {
    Error::invalid_data(format!("Unknown version: {version}"))
}

/// Please note that for version 103 this value is wrong.
fn field_size_for(format_version: i16) -> Option<i16> {
    Some(match format_version {
        101 => 0x8C,
        102 => 0xAC,
        103 => 0x6C,
        104 => 0xB0,
        106 => 0x48,
        201 => 0xD0,
        202 => 0x68,
        203 => 0x88,
        _ => return None,
    })
}
