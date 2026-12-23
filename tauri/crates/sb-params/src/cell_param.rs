//! The general-purpose param class of SoulsFormats, whose rows hold a separate value per field. [`crate::Param`] is the
//! one to edit and save game params with; this one differs from it where SoulsFormats does:
//!
//! - Bit fields of signed types have a value of their own, and share bytes with unsigned ones of the same size.
//! - Values convert to the type of the field when they are set.
//! - Row names are written after an empty string that unnamed rows use, and followed by two bytes.
//! - Data after the last field of a row, and bits outside of the bit fields, are not kept.

use crate::format_flags::{FormatFlags1, FormatFlags2};
use crate::param::RowHeaders;
use crate::param_util::{self, bit_limit, is_signed_bit_type};
use crate::paramdef::{DefType, Field, ParamDef};
use crate::Value;
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use std::collections::HashMap;
use std::fmt::{self, Display};
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
pub struct CellParam {
    /// Whether the file is big-endian; true for PS3/360 files, false otherwise.
    pub big_endian: bool,

    /// Flags indicating format of the file.
    pub format_2d: FormatFlags1,

    /// More flags indicating format of the file.
    pub format_2e: FormatFlags2,

    /// Originally matched the paramdef for version 101, but since is always 0 or 0xFF.
    pub paramdef_format_version: u8,

    /// Unknown.
    pub unk06: i16,

    /// Indicates a revision of the row data structure.
    pub paramdef_data_version: i16,

    /// Identifies corresponding params and paramdefs.
    pub param_type: Option<String>,

    /// The rows of this param; a paramdef must be applied before cells can be used.
    pub rows: Vec<CellRow>,

    detected_size: i64,
    applied_paramdef: Option<Arc<ParamDef>>,
    /// The file, which rows are read from once a paramdef is applied.
    file: Vec<u8>,
}

/// One row in a param file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellRow {
    pub id: i32,

    /// A name given to this row; no functional significance.
    pub name: Option<String>,

    /// Cells contained in this row, without the fields that don't exist in the applied regulation version.
    pub cells: Vec<Cell>,

    /// Zero for rows that weren't read from a file.
    data_offset: i64,
}

/// One cell in one row in a param.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    def: Arc<ParamDef>,
    field: usize,
    value: Value,
}

impl Cell {
    /// The paramdef field that describes this cell.
    pub fn field(&self) -> &Field {
        &self.def.fields[self.field]
    }

    pub fn value(&self) -> &Value {
        &self.value
    }

    /// Converts the value to the type of the field. Fails if it can't be converted or is out of range.
    pub fn set_value(&mut self, value: &Value) -> Result<()> {
        let field = self.field();
        self.value = value.convert(field.display_type, field.bit_size != -1)?;
        Ok(())
    }
}

impl Display for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} = {}", self.field().display_type, self.field().internal_name, self.value)
    }
}

impl CellRow {
    /// Creates a new row based on the given paramdef with default values.
    pub fn new(id: i32, name: Option<String>, def: &Arc<ParamDef>) -> Result<Self> {
        let cells = def
            .fields
            .iter()
            .enumerate()
            .map(|(i, field)| Ok(Cell { def: def.clone(), field: i, value: param_util::convert_default_value(field)? }))
            .collect::<Result<_>>()?;
        Ok(Self { id, name, cells, data_offset: 0 })
    }

    /// The first cell in the row with the given internal name.
    pub fn cell(&self, internal_name: &str) -> Option<&Cell> {
        self.cells.iter().find(|c| c.field().internal_name == internal_name)
    }

    pub fn cell_mut(&mut self, internal_name: &str) -> Option<&mut Cell> {
        self.cells.iter_mut().find(|c| c.field().internal_name == internal_name)
    }

    fn read_cells(&mut self, br: &mut Reader, def: &Arc<ParamDef>, regulation_version: u64) -> Result<()> {
        // In case someone decides to add new rows before applying the paramdef (please don't do that)
        if self.data_offset == 0 {
            return Ok(());
        }

        br.set_position(self.data_offset);
        self.cells.clear();
        let mut bits: Option<BitReader> = None;
        let lost_bits = |bits: Option<BitReader>, position: i64| match bits {
            Some(bits) if bits.left() != 0 => Err(Error::invalid_data(format!(
                "Invalid paramdef {}; bits would be lost before +0x{:X} in row {}.",
                def.param_type,
                position - self.data_offset,
                self.id
            ))),
            _ => Ok(()),
        };

        for (i, field) in def.fields.iter().enumerate() {
            if def.version_aware && !field.is_valid_for_regulation_version(regulation_version) {
                continue;
            }
            let value = match bit_limit(field.display_type).filter(|_| field.bit_size != -1) {
                Some(limit) => {
                    let size = bit_size(field, limit)?;
                    let mut current = match bits.take() {
                        Some(current) if current.limit == limit && current.offset + size <= limit => current,
                        last => {
                            // The check is after the read, as the position in the error is the one behind it
                            let value = match limit {
                                8 => br.read_u8()?.into(),
                                16 => br.read_u16()?.into(),
                                _ => br.read_u32()?.into(),
                            };
                            lost_bits(last, br.position())?;
                            BitReader { value, offset: 0, limit }
                        }
                    };
                    let value = current.read(field.display_type, size);
                    bits = Some(current);
                    value
                }
                None => {
                    let value = read_whole_value(br, field)?;
                    lost_bits(bits.take(), br.position())?;
                    value
                }
            };
            self.cells.push(Cell { def: def.clone(), field: i, value });
        }
        lost_bits(bits, br.position())
    }

    fn write_cells(&self, bw: &mut Writer) -> Result<()> {
        let mut bits: Option<(u64, i32)> = None;
        for (i, cell) in self.cells.iter().enumerate() {
            let field = cell.field();
            let Some(limit) = bit_limit(field.display_type).filter(|_| field.bit_size != -1) else {
                write_whole_value(bw, field, &cell.value)?;
                continue;
            };

            let size = bit_size(field, limit)?;
            let (mut value, mut offset) = bits.take().unwrap_or((0, 0));
            // Bits above the field's size are dropped
            value |= (raw_bits(&cell.value) & (u64::MAX >> (64 - size))) << offset;
            offset += size;

            let shares_with_next = self.cells.get(i + 1).is_some_and(|next| {
                let next = next.field();
                next.bit_size != -1
                    && bit_limit(next.display_type) == Some(limit)
                    && offset.saturating_add(next.bit_size) <= limit
            });
            if shares_with_next {
                bits = Some((value, offset));
                continue;
            }
            match limit {
                8 => bw.write_u8(value as u8),
                16 => bw.write_u16(value as u16),
                _ => bw.write_u32(value as u32),
            }
        }
        Ok(())
    }
}

impl Display for CellRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.id, self.name.as_deref().unwrap_or(""))
    }
}

/// The value several bit fields share, which are read from the lowest bit up.
struct BitReader {
    value: u64,
    offset: i32,
    limit: i32,
}

impl BitReader {
    /// What is left of the value above the bits read so far.
    fn left(&self) -> u64 {
        self.value >> self.offset
    }

    fn read(&mut self, display_type: DefType, size: i32) -> Value {
        // Moves the bits to the top, so that shifting them back down extends the sign of a signed type
        let top = self.value << (64 - size - self.offset);
        self.offset += size;
        let bits =
            if is_signed_bit_type(display_type) { (top as i64 >> (64 - size)) as u64 } else { top >> (64 - size) };
        match display_type {
            DefType::S8 => Value::I8(bits as i8),
            DefType::S16 => Value::I16(bits as i16),
            DefType::U16 => Value::U16(bits as u16),
            DefType::S32 => Value::I32(bits as i32),
            DefType::U32 => Value::U32(bits as u32),
            _ => Value::U8(bits as u8),
        }
    }
}

fn bit_size(field: &Field, limit: i32) -> Result<i32> {
    if (1..=limit).contains(&field.bit_size) {
        return Ok(field.bit_size);
    }
    Err(Error::invalid_data(format!("Bit size {} is not possible in type {}.", field.bit_size, field.display_type)))
}

fn raw_bits(value: &Value) -> u64 {
    match value {
        Value::I8(v) => (*v as u8).into(),
        Value::U8(v) => (*v).into(),
        Value::I16(v) => (*v as u16).into(),
        Value::U16(v) => (*v).into(),
        Value::I32(v) => (*v as u32).into(),
        Value::U32(v) => (*v).into(),
        // Cells of bit fields never hold another type
        Value::F32(_) | Value::F64(_) | Value::Bytes(_) | Value::Text(_) => 0,
    }
}

fn array_length(field: &Field) -> Result<usize> {
    usize::try_from(field.array_length)
        .map_err(|_| Error::invalid_data(format!("Array length of {} is negative.", field.internal_name)))
}

fn read_whole_value(br: &mut Reader, field: &Field) -> Result<Value> {
    Ok(match field.display_type {
        DefType::S8 => Value::I8(br.read_i8()?),
        DefType::U8 => Value::U8(br.read_u8()?),
        DefType::S16 => Value::I16(br.read_i16()?),
        DefType::U16 => Value::U16(br.read_u16()?),
        DefType::S32 | DefType::B32 => Value::I32(br.read_i32()?),
        DefType::U32 => Value::U32(br.read_u32()?),
        DefType::F32 | DefType::Angle32 => Value::F32(br.read_f32()?),
        DefType::F64 => Value::F64(br.read_f64()?),
        DefType::Dummy8 => Value::Bytes(br.read_bytes(array_length(field)?)?.to_vec()),
        DefType::FixStr => Value::Text(br.read_fix_str(array_length(field)?)?),
        DefType::FixStrW => Value::Text(br.read_fix_str_w(array_length(field)? * 2)?),
    })
}

fn write_whole_value(bw: &mut Writer, field: &Field, value: &Value) -> Result<()> {
    match value {
        Value::I8(v) => bw.write_i8(*v),
        Value::U8(v) => bw.write_u8(*v),
        Value::I16(v) => bw.write_i16(*v),
        Value::U16(v) => bw.write_u16(*v),
        Value::I32(v) => bw.write_i32(*v),
        Value::U32(v) => bw.write_u32(*v),
        Value::F32(v) => bw.write_f32(*v),
        Value::F64(v) => bw.write_f64(*v),
        Value::Bytes(bytes) => {
            // Any other length would move every field after this one
            if bytes.len() != array_length(field)? {
                return Err(Error::invalid_operation(format!("{} bytes given for the field {field}.", bytes.len())));
            }
            bw.write_bytes(bytes);
        }
        Value::Text(text) if field.display_type == DefType::FixStrW => {
            bw.write_fix_str_w(text, array_length(field)? * 2, 0);
        }
        Value::Text(text) => bw.write_fix_str(text, array_length(field)?, 0),
    }
    Ok(())
}

impl CellParam {
    pub fn new() -> Self {
        Self { detected_size: -1, ..Self::default() }
    }

    /// Automatically determined based on spacing of row offsets; -1 if the param had no rows.
    pub fn detected_size(&self) -> i64 {
        self.detected_size
    }

    pub fn applied_paramdef(&self) -> Option<&Arc<ParamDef>> {
        self.applied_paramdef.as_ref()
    }

    /// The first row with the given ID.
    pub fn row(&self, id: i32) -> Option<&CellRow> {
        self.rows.iter().find(|r| r.id == id)
    }

    /// Interprets row data according to the given paramdef and stores it for later writing.
    ///
    /// `regulation_version` picks the fields of a version aware def; `u64::MAX` is the latest version.
    pub fn apply_paramdef(&mut self, def: &Arc<ParamDef>, regulation_version: u64) -> Result<()> {
        let mut br = Reader::new(self.big_endian, &self.file);
        for row in &mut self.rows {
            row.read_cells(&mut br, def, regulation_version)?;
        }
        self.applied_paramdef = Some(def.clone());
        Ok(())
    }

    /// Applies a paramdef only if its param type, data version, and row size match this param's. Returns true if
    /// applied. The row size counts every field, so a version aware def only matches if no field was ever removed.
    pub fn apply_paramdef_carefully(&mut self, def: &Arc<ParamDef>, regulation_version: u64) -> Result<bool> {
        let matches = self.param_type.as_deref() == Some(&def.param_type)
            && self.paramdef_data_version == def.data_version
            && (self.detected_size == -1 || self.detected_size == def.row_size());
        if matches {
            self.apply_paramdef(def, regulation_version)?;
        }
        Ok(matches)
    }
}

impl Display for CellParam {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let param_type = self.param_type.as_deref().unwrap_or("");
        write!(f, "{param_type} v{} [{}]", self.paramdef_data_version, self.rows.len())
    }
}

impl SoulsFile for CellParam {
    /// Params have nothing to recognise them by.
    fn matches(_: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("PARAM can't be recognised by its contents."))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        let mut param = Self::new();
        br.set_position(0x2C);
        param.big_endian = br.assert_u8(&[0, 0xFF])? == 0xFF;
        br.big_endian = param.big_endian;
        param.format_2d = FormatFlags1(br.read_u8()?);
        param.format_2e = FormatFlags2(br.read_u8()?);
        param.paramdef_format_version = br.read_u8()?;
        br.set_position(0);
        param.file = br.data().to_vec();

        let format = param.format_2d;
        // The strings offset in the header is highly unreliable; only use it as a last resort
        let mut actual_strings_offset = 0i64;
        let strings_offset = br.read_u32()?;
        if format.int_header() || format.long_header() {
            br.assert_i16(&[0])?;
        } else {
            br.read_u16()?; // Data start
        }
        param.unk06 = br.read_i16()?;
        param.paramdef_data_version = br.read_i16()?;
        let row_count = br.read_u16()?;
        if format.has(FormatFlags1::OFFSET_PARAM_TYPE) {
            br.assert_i32(&[0])?;
            let param_type_offset = br.read_i64()?;
            br.assert_pattern(0x14, 0x00)?;

            // The offset isn't valid in every file
            if param_type_offset < br.length() {
                param.param_type = Some(br.get_ascii(param_type_offset)?);
                actual_strings_offset = param_type_offset;
            }
        } else {
            param.param_type = Some(br.read_fix_str(0x20)?);
        }
        br.skip(4); // Format
        if format.int_header() {
            br.read_i32()?; // Data start
            br.assert_i32(&[0])?;
            br.assert_i32(&[0])?;
            br.assert_i32(&[0])?;
        } else if format.long_header() {
            br.read_i64()?; // Data start
            br.assert_i64(&[0])?;
        }

        for _ in 0..row_count {
            let id = br.read_i32()?;
            let (data_offset, name_offset) = if format.long_header() {
                br.read_i32()?; // Should be 0, but some of the generatordbglocation params in DS2S have garbage here
                (br.read_i64()?, br.read_i64()?)
            } else {
                (br.read_u32()?.into(), br.read_u32()?.into())
            };

            let mut name = None;
            if name_offset != 0 {
                if actual_strings_offset == 0 || name_offset < actual_strings_offset {
                    actual_strings_offset = name_offset;
                }
                name = Some(if param.format_2e.unicode_names() {
                    br.get_utf16(name_offset)?
                } else {
                    br.get_shift_jis(name_offset)?
                });
            }
            param.rows.push(CellRow { id, name, cells: Vec::new(), data_offset });
        }

        param.detected_size = match &param.rows[..] {
            [] => -1,
            [only] => {
                let end = if actual_strings_offset == 0 { strings_offset.into() } else { actual_strings_offset };
                end.wrapping_sub(only.data_offset)
            }
            [first, second, ..] => second.data_offset.wrapping_sub(first.data_offset),
        };
        Ok(param)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let def = self
            .applied_paramdef
            .as_ref()
            .ok_or_else(|| Error::invalid_operation("Params cannot be written without applying a paramdef."))?;
        // Written as an empty text if there is none, which Smithbox relies on to save AC6's and DS3's params as they were
        let param_type = self.param_type.as_deref().unwrap_or("");
        let row_count = u16::try_from(self.rows.len()).map_err(|_| {
            Error::invalid_operation(format!(
                "Param \"{}\" has more than {} rows and cannot be saved.",
                def.param_type,
                u16::MAX
            ))
        })?;

        let format = self.format_2d;
        bw.big_endian = self.big_endian;

        bw.reserve_u32("StringsOffset")?;
        if format.int_header() || format.long_header() {
            bw.write_i16(0);
        } else {
            bw.reserve_u16("DataStart")?;
        }
        bw.write_i16(self.unk06);
        bw.write_i16(self.paramdef_data_version);
        bw.write_u16(row_count);

        if format.has(FormatFlags1::OFFSET_PARAM_TYPE) {
            bw.write_i32(0);
            bw.reserve_i64("ParamTypeOffset")?;
            bw.write_pattern(0x14, 0x00);
        } else {
            // This padding heuristic isn't completely accurate, not that it matters
            bw.write_fix_str(param_type, 0x20, if format.has(FormatFlags1::FLAG01) { 0x20 } else { 0x00 });
        }
        bw.write_u8(if self.big_endian { 0xFF } else { 0x00 });
        bw.write_u8(format.0);
        bw.write_u8(self.format_2e.0);
        bw.write_u8(self.paramdef_format_version);
        if format.int_header() {
            bw.reserve_u32("DataStart")?;
            bw.write_i32s(&[0, 0, 0]);
        } else if format.long_header() {
            bw.reserve_i64("DataStart")?;
            bw.write_i64(0);
        }

        let headers = RowHeaders::write(bw, format, self.rows.iter().map(|r| r.id));

        // This is probably pretty stupid
        if format == FormatFlags1::FLAG01 {
            bw.write_pattern(0x20, 0x00);
        }

        if format.int_header() {
            bw.fill_u32("DataStart", bw.position() as u32)?;
        } else if format.long_header() {
            bw.fill_i64("DataStart", bw.position())?;
        } else {
            // Truncated for params with thousands of rows, as in the games' own files
            bw.fill_u16("DataStart", bw.position() as u16)?;
        }

        for (i, row) in self.rows.iter().enumerate() {
            // A row the file had no data for would move every row after it, and be read as part of the next
            if row.cells.is_empty() && !def.fields.is_empty() {
                return Err(Error::invalid_operation(format!("Row {} has no data.", row.id)));
            }
            headers.fill_data_offset(bw, i, bw.position())?;
            row.write_cells(bw)?;
        }

        bw.fill_u32("StringsOffset", bw.position() as u32)?;

        if format.has(FormatFlags1::OFFSET_PARAM_TYPE) {
            bw.fill_i64("ParamTypeOffset", bw.position())?;
            bw.write_ascii(param_type, true);
        }

        let mut string_offsets = HashMap::from([("", bw.position())]);
        bw.write_i16(0); // Empty string, two bytes in both encodings
        for (i, row) in self.rows.iter().enumerate() {
            headers.fill_shared_name(bw, self.format_2e, i, row.name.as_deref(), &mut string_offsets)?;
        }
        // DeS and BB sometimes (but not always) include some useless padding here
        bw.write_i16(0);
        Ok(())
    }
}
