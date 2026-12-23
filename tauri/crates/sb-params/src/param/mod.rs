//! The param class Smithbox edits and saves with. Row data stays in the file's own bytes, and columns read and write
//! it in place, so whatever isn't edited is saved exactly as it was, including what a paramdef doesn't describe.
//!
//! The counterpart of `Andre.Formats.Param`. The one difference in shape is that rows belong to their param: a row
//! outside of one is a [`DetachedRow`] with its own copy of the data, for undo, the clipboard and other params.

mod layout;
mod strided;

pub use layout::{Column, Layout};

use crate::dotnet::NEW_LINE;
use crate::format_flags::{FormatFlags1, FormatFlags2};
use crate::paramdef::{Field, ParamDef};
use crate::Value;
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use strided::StridedByteArray;

#[derive(Debug, Clone, Default)]
pub struct Param {
    /// Whether the file is big-endian; true for PS3/360 files, false otherwise. Row data is not converted when this
    /// changes, so it can only be changed while there are no rows.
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

    /// Identifies corresponding params and paramdefs. None if the file has an offset for it that isn't right, as in
    /// some of DS3's, Sekiro's and AC6's params; those are written with an empty one.
    pub param_type: Option<String>,

    rows: Vec<Row>,
    row_size: Option<u32>,
    data: StridedByteArray,
    /// The byte order of the data, fixed when the first row is added.
    data_big_endian: bool,
    columns: Vec<Column>,
    applied_paramdef: Option<Arc<ParamDef>>,
    legacy_name_layout: Option<LegacyNameLayout>,
}

/// The read file had the Demon's Souls name layout (every DeS param does): names start right after the row data, in row
/// order, one copy per row and none for an unnamed row (name offset 0), with no empty string at the end. The header's
/// strings offset is `strings_padding` bytes past the row data, and the file ends with that many zero bytes. Such a
/// param is written back the same way.
#[derive(Debug, Clone, Copy)]
struct LegacyNameLayout {
    strings_padding: usize,
}

/// A row in a param. Its values are accessed through the param, with the row's index.
#[derive(Debug, Clone)]
pub struct Row {
    /// Should be a unique identifier in theory, but in practice it isn't always.
    pub id: i32,

    /// These are usually stripped in many FromSoftware games, but community created names exist for many.
    pub name: Option<String>,

    data_index: usize,
}

/// A row that isn't in a param.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetachedRow {
    pub id: i32,
    pub name: Option<String>,
    /// The raw field data, in the byte order of the param it is for.
    pub data: Vec<u8>,
}

impl DetachedRow {
    /// Cuts the data off or adds zeroes to it, for a param whose rows have another size (e.g. of another regulation
    /// version).
    pub fn resized(mut self, row_size: u32) -> Self {
        self.data.resize(row_size as usize, 0);
        self
    }
}

impl Param {
    /// An empty param. The header fields must be set before saving, and a paramdef applied before adding rows.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty param conforming to a paramdef. The header fields must be set before saving.
    pub fn from_paramdef(def: Arc<ParamDef>, big_endian: bool, regulation_version: u64) -> Result<Self> {
        let mut param = Self {
            big_endian,
            paramdef_data_version: def.data_version,
            param_type: Some(def.param_type.clone()),
            ..Self::default()
        };
        param.apply_paramdef(def, regulation_version)?;
        Ok(param)
    }

    /// An empty param with the header, paramdef and row size of another.
    pub fn new_like(source: &Self) -> Self {
        Self {
            param_type: source.param_type.clone(),
            rows: Vec::new(),
            data: StridedByteArray::new(source.stride()),
            data_big_endian: source.big_endian,
            columns: source.columns.clone(),
            applied_paramdef: source.applied_paramdef.clone(),
            legacy_name_layout: None,
            ..*source
        }
    }

    fn stride(&self) -> usize {
        self.row_size.unwrap_or(0) as usize
    }

    // ---- Paramdef and columns ----

    /// The size of a row's data in bytes. Zero for a param read without rows, and None for a new param that no
    /// paramdef was applied to.
    pub fn row_size(&self) -> Option<u32> {
        self.row_size
    }

    pub fn applied_paramdef(&self) -> Option<&Arc<ParamDef>> {
        self.applied_paramdef.as_ref()
    }

    /// The columns of the applied paramdef, without the fields that don't exist in the regulation version.
    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    /// The column of the first field with an internal name. Searches the whole paramdef.
    pub fn column(&self, internal_name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| self.field(c).is_some_and(|f| f.internal_name == internal_name))
    }

    /// The paramdef field of a column.
    pub fn field(&self, column: &Column) -> Option<&Field> {
        column.field(self.applied_paramdef.as_ref()?)
    }

    /// Applies a paramdef to a new or read param. The rows of a param that was read must be as large as the paramdef
    /// says; note that this can't be true of one read without rows. A new param gets its row size from the paramdef.
    ///
    /// `regulation_version` picks the fields of a version aware def; `u64::MAX` is the latest version.
    pub fn apply_paramdef(&mut self, def: Arc<ParamDef>, regulation_version: u64) -> Result<()> {
        if self.applied_paramdef.is_some() {
            return Err(Error::invalid_operation("Param already has a paramdef applied."));
        }
        let layout = Layout::of(&def, regulation_version)?;
        match self.row_size {
            None => {
                self.row_size = Some(layout.row_size);
                self.data = StridedByteArray::new(layout.row_size as usize);
                self.data_big_endian = self.big_endian;
            }
            Some(row_size) if row_size != layout.row_size => {
                return Err(Error::invalid_data(format!(
                    "The rows of {} are {row_size} bytes, but {} bytes in its paramdef.",
                    self.param_type.as_deref().unwrap_or("the param"),
                    layout.row_size
                )));
            }
            Some(_) => {}
        }
        self.columns = layout.columns;
        self.applied_paramdef = Some(def);
        Ok(())
    }

    /// Adds zeroes to rows that became larger in a regulation patch, if they still have the original size. Returns
    /// whether they had.
    pub fn expand_row_size(&mut self, original_size: u32, new_size: u32) -> Result<bool> {
        if self.row_size != Some(original_size) {
            return Ok(false);
        }
        if new_size < original_size {
            return Err(Error::invalid_operation("Rows can't be expanded to a smaller size."));
        }
        let mut data = StridedByteArray::with_capacity(self.rows.len(), new_size as usize);
        for row in &mut self.rows {
            let index = data.add_zeroed();
            data.element_mut(index)[..original_size as usize].copy_from_slice(self.data.element(row.data_index));
            row.data_index = index;
        }
        self.data = data;
        self.row_size = Some(new_size);
        Ok(true)
    }

    // ---- Rows ----

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// For changing a row's ID or name.
    pub fn row_mut(&mut self, index: usize) -> Option<&mut Row> {
        self.rows.get_mut(index)
    }

    pub fn contains_row(&self, id: i32) -> bool {
        self.index_of_id(id).is_some()
    }

    /// The index of the first row with an ID.
    pub fn index_of_id(&self, id: i32) -> Option<usize> {
        self.rows.iter().position(|r| r.id == id)
    }

    fn check_row_management(&self) -> Result<()> {
        if self.applied_paramdef.is_none() {
            return Err(Error::invalid_operation("Paramdef must be applied to use row management APIs"));
        }
        Ok(())
    }

    fn row(&self, index: usize) -> Result<&Row> {
        self.rows.get(index).ok_or_else(|| self.no_row(index))
    }

    fn no_row(&self, index: usize) -> Error {
        Error::invalid_operation(format!("There is no row at index {index}; the param has {}.", self.rows.len()))
    }

    pub fn clear_rows(&mut self) -> Result<()> {
        self.check_row_management()?;
        self.rows.clear();
        self.data.clear();
        Ok(())
    }

    /// A row with all fields zeroed out, to be added to this param.
    pub fn new_row(&self, id: i32, name: Option<String>) -> DetachedRow {
        DetachedRow { id, name, data: vec![0; self.stride()] }
    }

    /// A copy of a row with its ID, name and data, to be added to this or, after `DetachedRow::resized`, another param.
    pub fn copy_row(&self, index: usize) -> Result<DetachedRow> {
        let row = self.row(index)?;
        Ok(DetachedRow { id: row.id, name: row.name.clone(), data: self.data.element(row.data_index).to_vec() })
    }

    pub fn add_row(&mut self, row: DetachedRow) -> Result<()> {
        self.insert_row(self.rows.len(), row)
    }

    /// Inserts a row before the one at the index.
    pub fn insert_row(&mut self, index: usize, row: DetachedRow) -> Result<()> {
        self.check_row_management()?;
        if index > self.rows.len() {
            return Err(self.no_row(index));
        }
        self.check_row_data(&row.data)?;
        if self.rows.is_empty() {
            self.data_big_endian = self.big_endian;
        }
        let data_index = self.data.add_zeroed();
        self.data.element_mut(data_index).copy_from_slice(&row.data);
        self.rows.insert(index, Row { id: row.id, name: row.name, data_index });
        Ok(())
    }

    /// Removes a row and returns it, so that it can be added again.
    pub fn remove_row_at(&mut self, index: usize) -> Result<DetachedRow> {
        self.check_row_management()?;
        let removed = self.copy_row(index)?;
        let row = self.rows.remove(index);
        self.data.remove(row.data_index);
        Ok(removed)
    }

    /// Reorders the rows: the row at `order[0]` becomes the first, and so on. Rows that aren't listed are removed.
    pub fn set_row_order(&mut self, order: &[usize]) -> Result<()> {
        self.check_row_management()?;
        let mut listed = HashSet::with_capacity(order.len());
        for &index in order {
            self.row(index)?;
            if !listed.insert(index) {
                return Err(Error::invalid_operation(format!("Row {index} is in the new order twice.")));
            }
        }
        let mut rows: Vec<Option<Row>> = std::mem::take(&mut self.rows).into_iter().map(Some).collect();
        self.rows = order.iter().filter_map(|&index| rows[index].take()).collect();
        for row in rows.into_iter().flatten() {
            self.data.remove(row.data_index);
        }
        Ok(())
    }

    // ---- Values ----

    /// A row's raw data, in the param's byte order.
    pub fn row_data(&self, index: usize) -> Result<&[u8]> {
        Ok(self.data.element(self.row(index)?.data_index))
    }

    /// Overwrites a row's raw data, which must have the param's row size.
    pub fn set_row_data(&mut self, index: usize, data: &[u8]) -> Result<()> {
        let data_index = self.row(index)?.data_index;
        self.check_row_data(data)?;
        self.data.element_mut(data_index).copy_from_slice(data);
        Ok(())
    }

    fn check_row_data(&self, data: &[u8]) -> Result<()> {
        if data.len() != self.stride() {
            return Err(Error::invalid_operation(format!(
                "Row data is {} bytes, the param's rows are {} bytes.",
                data.len(),
                self.stride()
            )));
        }
        Ok(())
    }

    /// The value of a field in the row at an index.
    pub fn value(&self, row: usize, column: &Column) -> Result<Value> {
        column.read(self.row_data(row)?, self.data_big_endian)
    }

    /// Sets the value of a field, which must be of the type `value` returns (see `Value::convert`).
    pub fn set_value(&mut self, row: usize, column: &Column, value: &Value) -> Result<()> {
        let data_index = self.row(row)?.data_index;
        column.write(self.data.element_mut(data_index), self.data_big_endian, value)
    }

    /// Whether two rows have the same ID and the same data, byte for byte. The rows may be in different params.
    pub fn rows_equal(&self, row: usize, other: &Self, other_row: usize) -> Result<bool> {
        Ok(self.row(row)?.id == other.row(other_row)?.id && self.row_data(row)? == other.row_data(other_row)?)
    }

    // ---- File ----

    /// Checks whether the file has the Demon's Souls name layout. Only big-endian params with 32-bit offsets and Shift
    /// JIS names are considered; anything else, or any departure from the layout, keeps the usual writer.
    fn detect_legacy_name_layout(
        &self,
        file: &[u8],
        strings_offset: u32,
        data_start: u32,
        name_offsets: &[i64],
    ) -> Option<LegacyNameLayout> {
        if !self.big_endian
            || self.format_2d.has(FormatFlags1::OFFSET_PARAM_TYPE)
            || self.format_2d.long_header()
            || self.format_2e.unicode_names()
        {
            return None;
        }

        let data_end = if self.rows.is_empty() {
            i64::from(strings_offset)
        } else {
            i64::from(data_start) + self.rows.len() as i64 * self.stride() as i64
        };
        let padding = i64::from(strings_offset) - data_end;
        if !(0..0x10).contains(&padding) {
            return None;
        }

        // Names in row order from the end of the row data, each right after the one before, none shared
        let mut position = data_end;
        for &offset in name_offsets.iter().filter(|&&offset| offset != 0) {
            if offset != position {
                return None;
            }
            let name = file.get(usize::try_from(position).ok()?..).unwrap_or(&[]);
            position += name.iter().position(|&b| b == 0).unwrap_or(name.len()) as i64 + 1;
            // terminator
        }

        // Then exactly the padding, all zero, to the end of the file
        if file.len() as i64 - position != padding {
            return None;
        }
        let end = file.get(usize::try_from(position).ok()?..)?;
        end.iter().all(|&b| b == 0).then_some(LegacyNameLayout { strings_padding: end.len() })
    }

    /// Writes the names in the Demon's Souls layout, from the end of the row data.
    fn write_legacy_names(&self, bw: &mut Writer, headers: &RowHeaders, layout: LegacyNameLayout) -> Result<()> {
        bw.fill_u32("StringsOffset", (bw.position() + layout.strings_padding as i64) as u32)?;
        for (i, row) in self.rows.iter().enumerate() {
            let mut name_offset = 0;
            if let Some(name) = &row.name {
                name_offset = bw.position();
                bw.write_shift_jis(name, true);
            }
            headers.fill_name_offset(bw, i, name_offset)?;
        }
        bw.write_pattern(layout.strings_padding, 0x00);
        Ok(())
    }
}

impl SoulsFile for Param {
    /// Params have nothing to recognise them by.
    fn matches(_: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("PARAM can't be recognised by its contents."))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        let mut param = Self::default();
        br.set_position(0x2C);
        param.big_endian = br.assert_u8(&[0, 0xFF])? == 0xFF;
        param.data_big_endian = param.big_endian;
        br.big_endian = param.big_endian;
        param.format_2d = FormatFlags1(br.read_u8()?);
        param.format_2e = FormatFlags2(br.read_u8()?);
        param.paramdef_format_version = br.read_u8()?;
        br.set_position(0);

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
        let mut param_type_offset = None;
        if format.has(FormatFlags1::OFFSET_PARAM_TYPE) {
            br.assert_i32(&[0])?;
            // The type itself is read after the rows
            actual_strings_offset = br.read_i64()?;
            param_type_offset = Some(actual_strings_offset);
            br.assert_pattern(0x14, 0x00)?;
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

        let mut data_offsets = Vec::with_capacity(row_count.into());
        let mut name_offsets = Vec::with_capacity(row_count.into());
        for _ in 0..row_count {
            let id = br.read_i32()?;
            let (data_offset, name_offset) = if format.long_header() {
                br.read_i32()?; // Should be 0, but some of the generatordbglocation params in DS2S have garbage here
                (br.read_i64()? as u32, br.read_i64()?)
            } else {
                (br.read_u32()?, i64::from(br.read_u32()?))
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

            param.rows.push(Row { id, name, data_index: 0 });
            data_offsets.push(data_offset);
            name_offsets.push(name_offset);
        }

        let row_size = match data_offsets[..] {
            [] => 0,
            [only] => {
                let end = if actual_strings_offset == 0 { strings_offset } else { actual_strings_offset as u32 };
                end.wrapping_sub(only)
            }
            [first, second, ..] => second.wrapping_sub(first),
        };
        param.row_size = Some(row_size);

        let data_start = data_offsets.iter().copied().min().unwrap_or(0);
        let data_size = u64::from(row_size) * u64::from(row_count);
        if row_count > 0 {
            let file_size = br.data().len() as u64;
            if row_size == 0 || i32::try_from(row_size).is_err() || u64::from(data_start) + data_size > file_size {
                return Err(Error::invalid_data(format!(
                    "{row_count} rows of {row_size} bytes at 0x{data_start:X} don't fit in the param (0x{file_size:X} \
                     bytes)."
                )));
            }

            // Every row gets its own data, from its own offset. Andre assumes the rows are evenly spaced, and gives
            // rows that share data in the file the same storage, so that an edit changes both.
            param.data = StridedByteArray::with_capacity(row_count.into(), row_size as usize);
            for (row, &offset) in param.rows.iter_mut().zip(&data_offsets) {
                row.data_index = param.data.add_zeroed();
                let bytes = br.get_bytes(offset.into(), row_size as usize)?;
                param.data.element_mut(row.data_index).copy_from_slice(bytes);
            }
        }

        // The offset of the type isn't valid in every file. It never is in a file without rows, by this check.
        if let Some(offset) = param_type_offset {
            if offset == i64::from(data_start) + data_size as i64 {
                param.param_type = Some(br.get_ascii(offset)?);
            }
        }

        param.legacy_name_layout =
            param.detect_legacy_name_layout(br.data(), strings_offset, data_start, &name_offsets);

        // A bug in prior versions of DSMS and other param editors would save soundCutsceneParam as 32 bytes instead of
        // 36 bytes. Fortunately appending 0s at the end should be enough to fix these params.
        if param.param_type.as_deref() == Some("SOUND_CUTSCENE_PARAM_ST") && param.paramdef_data_version == 6 {
            param.expand_row_size(32, 36)?;
        }
        Ok(param)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let def = self
            .applied_paramdef
            .as_ref()
            .ok_or_else(|| Error::invalid_operation("Params cannot be written without applying a paramdef."))?;
        // Written as an empty text if there is none, which Smithbox relies on to save AC6's and DS3's params as they were
        let param_type = self.param_type.as_deref().unwrap_or("");
        if !self.rows.is_empty() && self.big_endian != self.data_big_endian {
            return Err(Error::invalid_operation(format!(
                "The byte order of {} was changed after its rows were added.",
                def.param_type
            )));
        }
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
            headers.fill_data_offset(bw, i, bw.position())?;
            bw.write_bytes(self.data.element(row.data_index));
        }

        if let Some(layout) = self.legacy_name_layout {
            return self.write_legacy_names(bw, &headers, layout);
        }

        bw.fill_u32("StringsOffset", bw.position() as u32)?;

        if format.has(FormatFlags1::OFFSET_PARAM_TYPE) {
            bw.fill_i64("ParamTypeOffset", bw.position())?;
            bw.write_ascii(param_type, true);
        }

        let mut string_offsets = HashMap::new();
        for (i, row) in self.rows.iter().enumerate() {
            headers.fill_shared_name(bw, self.format_2e, i, row.name.as_deref(), &mut string_offsets)?;
        }

        bw.write_i16(0); // FS seems to end their params with an empty string
        Ok(())
    }
}

/// The written headers of the rows, whose offsets are filled in later. Their positions follow from the index, which
/// avoids tens of thousands of named reservations.
pub(crate) struct RowHeaders {
    start: i64,
    long: bool,
}

impl RowHeaders {
    pub fn write(bw: &mut Writer, format: FormatFlags1, ids: impl Iterator<Item = i32>) -> Self {
        let headers = Self { start: bw.position(), long: format.long_header() };
        for id in ids {
            bw.write_i32(id);
            if headers.long {
                bw.write_i32(0);
                bw.write_i64s(&[0, 0]);
            } else {
                bw.write_u32s(&[0, 0]);
            }
        }
        headers
    }

    fn fill(&self, bw: &mut Writer, row: usize, long_position: i64, position: i64, value: i64) -> Result<()> {
        let row = row as i64;
        bw.step_in(self.start + if self.long { row * 0x18 + long_position } else { row * 0xC + position })?;
        if self.long {
            bw.write_i64(value);
        } else {
            bw.write_u32(value as u32);
        }
        bw.step_out()
    }

    pub fn fill_data_offset(&self, bw: &mut Writer, row: usize, offset: i64) -> Result<()> {
        self.fill(bw, row, 8, 4, offset)
    }

    pub fn fill_name_offset(&self, bw: &mut Writer, row: usize, offset: i64) -> Result<()> {
        self.fill(bw, row, 0x10, 8, offset)
    }

    /// Writes a row's name, or uses the one already written if another row has the same.
    pub fn fill_shared_name<'a>(
        &self,
        bw: &mut Writer,
        format: FormatFlags2,
        row: usize,
        name: Option<&'a str>,
        string_offsets: &mut HashMap<&'a str, i64>,
    ) -> Result<()> {
        let name = name.unwrap_or("");
        let offset = *string_offsets.entry(name).or_insert_with(|| {
            let offset = bw.position();
            if format.unicode_names() {
                bw.write_utf16(name, true);
            } else {
                bw.write_shift_jis(name, true);
            }
            offset
        });
        self.fill_name_offset(bw, row, offset)
    }
}

/// A placeholder paramdef in XML for a param that has none, with fields named unkXX that fill the row. Debugging aid.
pub fn placeholder_paramdef_xml(param_type: &str, row_size: u32) -> String {
    let mut lines = vec![
        "<PARAMDEF XmlVersion=\"2\">".to_string(),
        format!("  <ParamType>{param_type}</ParamType>"),
        "  <DataVersion>0</DataVersion>".into(),
        "  <BigEndian>False</BigEndian>".into(),
        "  <Unicode>True</Unicode>".into(),
        "  <FormatVersion>0</FormatVersion>".into(),
        "  <Fields>".into(),
    ];
    let ints = std::iter::repeat_n("s32", (row_size / 4) as usize);
    let short = (row_size % 4 >= 2).then_some("u16");
    let byte = (row_size % 2 == 1).then_some("u8");
    for (i, display_type) in ints.chain(short).chain(byte).enumerate() {
        lines.push(format!("    <Field Def=\"{display_type} unk{i:02X}\" />"));
    }
    lines.push("  </Fields>".into());
    lines.push("</PARAMDEF>".into());
    lines.join(NEW_LINE) + NEW_LINE
}
