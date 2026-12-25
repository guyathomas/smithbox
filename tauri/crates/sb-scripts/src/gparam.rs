//! GPARAM: a graphics config file used since DS2. Extensions: .fltparam, .gparam

use crate::util::{count, stored_count};
use sb_io::{Color, Error, Reader, Result, SoulsFile, Vector2, Vector3, Vector4, Writer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GparamVersion {
    /// Dark Souls 2.
    V2 = 2,
    /// Bloodborne and later.
    V3 = 3,
    /// Sekiro and later.
    V5 = 5,
    /// Armored Core 6 and later.
    V6 = 6,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gparam {
    pub version: GparamVersion,
    /// Unknown.
    pub unk0d: bool,
    /// Unknown; in DS2, some number of entries.
    pub count14: i32,
    pub params: Vec<Param>,
    /// Unknown.
    pub data30: Vec<u8>,
    pub unk_param_extras: Vec<UnkParamExtra>,
    /// Unknown.
    pub unk40: f32,
    /// Unknown; Sekiro and later.
    pub unk50: f32,
    /// The magic is written as UTF-16.
    pub wide_strings: bool,
    /// V2 only: the bytes after the last section. The game pads these files to 16 bytes with uninitialised memory, so
    /// the original bytes are kept and reused when writing the padding.
    pub padding: Vec<u8>,
}

/// A graphics param: a group of fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub fields: Vec<Field>,
    pub key: String,
    /// The same as the key in V2, which has no names.
    pub name: String,
    /// Always empty in V2, which has no comments.
    pub comments: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnkParamExtra {
    pub group_index: i32,
    pub ids: Vec<i32>,
    /// Sekiro and later.
    pub unk0c: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub key: String,
    /// Always empty in V2, which has no names.
    pub name: String,
    /// The value count the file stores. It must be the number of values: `sync_capacity` sets it after a change.
    pub capacity: i16,
    /// Unknown; a single byte in V6.
    pub unk: i16,
    pub values: FieldValues,
}

/// A value and what it applies to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FieldValue<T> {
    pub id: i32,
    /// Sekiro and later.
    pub time_of_day: f32,
    pub value: T,
}

/// The values of a field, all of one type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "values", rename_all = "lowercase")]
pub enum FieldValues {
    Sbyte(Vec<FieldValue<i8>>),
    Short(Vec<FieldValue<i16>>),
    Int(Vec<FieldValue<i32>>),
    Long(Vec<FieldValue<i64>>),
    Byte(Vec<FieldValue<u8>>),
    Ushort(Vec<FieldValue<u16>>),
    Uint(Vec<FieldValue<u32>>),
    Ulong(Vec<FieldValue<u64>>),
    Float(Vec<FieldValue<f32>>),
    Double(Vec<FieldValue<f64>>),
    Bool(Vec<FieldValue<bool>>),
    Vec2(Vec<FieldValue<Vector2>>),
    Vec3(Vec<FieldValue<Vector3>>),
    Vec4(Vec<FieldValue<Vector4>>),
    Color(Vec<FieldValue<Color>>),
    /// No known file has a field of this type. In V2 the strings are written without a terminator, as in
    /// SoulsFormats, so more than one can't be read back.
    String(Vec<FieldValue<String>>),
}

/// Runs the same code on the values of any type.
macro_rules! for_values {
    ($values:expr, $list:ident => $code:expr) => {
        match $values {
            FieldValues::Sbyte($list) => $code,
            FieldValues::Short($list) => $code,
            FieldValues::Int($list) => $code,
            FieldValues::Long($list) => $code,
            FieldValues::Byte($list) => $code,
            FieldValues::Ushort($list) => $code,
            FieldValues::Uint($list) => $code,
            FieldValues::Ulong($list) => $code,
            FieldValues::Float($list) => $code,
            FieldValues::Double($list) => $code,
            FieldValues::Bool($list) => $code,
            FieldValues::Vec2($list) => $code,
            FieldValues::Vec3($list) => $code,
            FieldValues::Vec4($list) => $code,
            FieldValues::Color($list) => $code,
            FieldValues::String($list) => $code,
        }
    };
}

/// Where the sections of the file start.
struct BaseOffsets {
    fields: i64,
    field_offsets: i64,
    values: i64,
    value_ids: i64,
}

impl Default for Gparam {
    fn default() -> Self {
        Self::new(GparamVersion::V3)
    }
}

impl Gparam {
    pub fn new(version: GparamVersion) -> Self {
        Self {
            version,
            unk0d: true,
            count14: 0,
            params: Vec::new(),
            data30: Vec::new(),
            unk_param_extras: Vec::new(),
            unk40: 0.0,
            unk50: 0.0,
            wide_strings: version > GparamVersion::V2,
            padding: Vec::new(),
        }
    }
}

impl SoulsFile for Gparam {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.get_ascii_len(0, 4)? == "filt" || br.get_ascii_len(0, 8)? == "f\0i\0l\0t\0")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;

        let wide_strings = br.get_ascii_len(0, 4)? != "filt";
        br.assert_ascii(&[if wide_strings { "f\0i\0l\0t\0" } else { "filt" }])?;

        let version = match br.read_u32()? {
            2 => GparamVersion::V2,
            3 => GparamVersion::V3,
            5 => GparamVersion::V5,
            6 => GparamVersion::V6,
            v => return Err(Error::unsupported(format!("Unknown GPARAM version: 0x{v:X}"))),
        };
        br.assert_u8(&[0])?;
        let unk0d = br.read_bool()?;
        br.assert_i16(&[0])?;

        let param_count = count(br.read_i32()?)?;
        let count14 = br.read_i32()?;
        let mut offset = || br.read_i32().map(i64::from);
        let param_offsets_base = offset()?;
        let params_base = offset()?;
        let field_offsets = offset()?;
        let fields = offset()?;
        let values = offset()?;
        let value_ids = offset()?;
        let base_offsets = BaseOffsets { fields, field_offsets, values, value_ids };
        let unk30_base = offset()?;
        let param_extra_count = offset()?;
        let param_extras_base = offset()?;
        let param_extra_ids_base = offset()?;

        let unk40 = br.read_f32()?;

        // V2 has no comments, and its params start here
        let mut comments_bases = None;
        if version > GparamVersion::V2 {
            let mut offset = || br.read_i32().map(i64::from);
            comments_bases = Some((offset()?, offset()?, offset()?));
        }
        let unk50 = if version >= GparamVersion::V5 { br.read_f32()? } else { 0.0 };

        let param_offsets = br.get_i32s(param_offsets_base, param_count)?;
        let mut params = Vec::with_capacity(param_offsets.len());
        for offset in param_offsets {
            br.set_position(params_base + i64::from(offset));
            params.push(Param::read(br, version, &base_offsets)?);
        }

        let data30 = br.get_bytes(unk30_base, count(param_extras_base - unk30_base)?)?.to_vec();

        br.set_position(param_extras_base);
        let mut unk_param_extras = Vec::new();
        for _ in 0..count(param_extra_count)? {
            unk_param_extras.push(UnkParamExtra::read(br, version, param_extra_ids_base)?);
        }

        // V2 ends with the extra IDs, then padding to 16 bytes
        let mut padding = Vec::new();
        if version == GparamVersion::V2 {
            let id_count: usize = unk_param_extras.iter().map(|e| e.ids.len()).sum();
            let content_end = param_extra_ids_base + id_count as i64 * 4;
            if content_end < br.length() {
                padding = br.get_bytes(content_end, (br.length() - content_end) as usize)?.to_vec();
            }
        }

        if let Some((param_comments_offsets, comment_offsets, comments)) = comments_bases {
            // Each param's list of comment offsets ends where the next one's starts
            let mut starts = Vec::with_capacity(param_count + 1);
            for start in br.get_i32s(param_comments_offsets, param_count)? {
                starts.push(comment_offsets + i64::from(start));
            }
            starts.push(comments);
            for (param, range) in params.iter_mut().zip(starts.windows(2)) {
                for offset in br.get_i32s(range[0], count((range[1] - range[0]) / 4)?)? {
                    param.comments.push(br.get_utf16(comments + i64::from(offset))?);
                }
            }
        }

        Ok(Self { version, unk0d, count14, params, data30, unk_param_extras, unk40, unk50, wide_strings, padding })
    }

    /// The value count is stored apart from the values, so a wrong one, or one that doesn't fit, would damage the file.
    fn validate(&self) -> Result<()> {
        let limit = if self.version < GparamVersion::V6 { u8::MAX.into() } else { i16::MAX };
        for param in &self.params {
            for field in &param.fields {
                let count = field.values.len();
                if usize::try_from(field.capacity) != Ok(count) || field.capacity > limit {
                    return Err(Error::invalid_operation(format!(
                        "Field {} of {} has a capacity of {} but {count} values (at most {limit}).",
                        field.key, param.key, field.capacity
                    )));
                }
            }
        }
        Ok(())
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        bw.write_ascii(if self.wide_strings { "f\0i\0l\0t\0" } else { "filt" }, false);
        bw.write_u32(self.version as u32);
        bw.write_u8(0);
        bw.write_bool(self.unk0d);
        bw.write_i16(0);

        bw.write_i32(stored_count(self.params.len())?);
        bw.write_i32(self.count14);
        bw.reserve_i32("ParamOffsetsBase")?;
        bw.reserve_i32("ParamsBase")?;
        bw.reserve_i32("FieldOffsetsBase")?;
        bw.reserve_i32("FieldsBase")?;
        bw.reserve_i32("ValuesBase")?;
        bw.reserve_i32("ValueIdsBase")?;
        bw.reserve_i32("Unk30Base")?;
        bw.write_i32(stored_count(self.unk_param_extras.len())?);
        bw.reserve_i32("ParamExtrasBase")?;
        bw.reserve_i32("ParamExtraIdsBase")?;
        bw.write_f32(self.unk40);
        if self.version > GparamVersion::V2 {
            bw.reserve_i32("ParamCommentsOffsetsBase")?;
            bw.reserve_i32("CommentOffsetsBase")?;
            bw.reserve_i32("CommentsBase")?;
        }
        if self.version >= GparamVersion::V5 {
            bw.write_f32(self.unk50);
        }

        let fields = || {
            self.params.iter().enumerate().flat_map(|(i, param)| {
                param.fields.iter().enumerate().map(move |(j, field)| (format!("Param[{i}]Field[{j}]"), field))
            })
        };

        start_section(bw, "ParamOffsetsBase")?;
        for i in 0..self.params.len() {
            bw.reserve_i32(format!("ParamOffset[{i}]"))?;
        }

        let params_base = start_section(bw, "ParamsBase")?;
        for (i, param) in self.params.iter().enumerate() {
            fill_offset(bw, format!("ParamOffset[{i}]"), params_base)?;
            param.write(bw, self.version, i)?;
            bw.pad(4)?;
        }

        let field_offsets_base = start_section(bw, "FieldOffsetsBase")?;
        for (i, param) in self.params.iter().enumerate() {
            fill_offset(bw, format!("Param[{i}]FieldOffsetsOffset"), field_offsets_base)?;
            for j in 0..param.fields.len() {
                bw.reserve_i32(format!("Param[{i}]Field[{j}]Offset"))?;
            }
        }

        let fields_base = start_section(bw, "FieldsBase")?;
        for (name, field) in fields() {
            fill_offset(bw, format!("{name}Offset"), fields_base)?;
            field.write(bw, self.version, &name)?;
            bw.pad(4)?;
        }

        let values_base = start_section(bw, "ValuesBase")?;
        for (name, field) in fields() {
            fill_offset(bw, format!("{name}ValuesOffset"), values_base)?;
            for_values!(&field.values, list => list.iter().for_each(|v| v.value.write(bw, self.version)));
            bw.pad(4)?;
        }

        let value_ids_base = start_section(bw, "ValueIdsBase")?;
        for (name, field) in fields() {
            fill_offset(bw, format!("{name}ValueIdsOffset"), value_ids_base)?;
            for_values!(&field.values, list => list.iter().for_each(|v| v.write_id(bw, self.version)));
        }

        start_section(bw, "Unk30Base")?;
        bw.write_bytes(&self.data30);
        bw.pad(4)?;

        start_section(bw, "ParamExtrasBase")?;
        for (i, extra) in self.unk_param_extras.iter().enumerate() {
            bw.write_i32(extra.group_index);
            bw.write_i32(stored_count(extra.ids.len())?);
            bw.reserve_i32(format!("ParamExtra[{i}]IdsOffset"))?;
            if self.version >= GparamVersion::V5 {
                bw.write_i32(extra.unk0c);
            }
        }

        let param_extra_ids_base = start_section(bw, "ParamExtraIdsBase")?;
        for (i, extra) in self.unk_param_extras.iter().enumerate() {
            let base = if extra.ids.is_empty() { bw.position() } else { param_extra_ids_base };
            fill_offset(bw, format!("ParamExtra[{i}]IdsOffset"), base)?;
            bw.write_i32s(&extra.ids);
        }

        if self.version == GparamVersion::V2 {
            let pad_count = ((16 - bw.position() % 16) % 16) as usize;
            let mut padding = self.padding.clone();
            padding.resize(pad_count, 0);
            bw.write_bytes(&padding);
            return Ok(());
        }

        start_section(bw, "ParamCommentsOffsetsBase")?;
        for i in 0..self.params.len() {
            bw.reserve_i32(format!("Param[{i}]CommentOffsetsOffset"))?;
        }
        let comment_offsets_base = start_section(bw, "CommentOffsetsBase")?;
        for (i, param) in self.params.iter().enumerate() {
            fill_offset(bw, format!("Param[{i}]CommentOffsetsOffset"), comment_offsets_base)?;
            for j in 0..param.comments.len() {
                bw.reserve_i32(format!("Param[{i}]Comment[{j}]Offset"))?;
            }
        }
        let comments_base = start_section(bw, "CommentsBase")?;
        for (i, param) in self.params.iter().enumerate() {
            for (j, comment) in param.comments.iter().enumerate() {
                fill_offset(bw, format!("Param[{i}]Comment[{j}]Offset"), comments_base)?;
                bw.write_utf16(comment, true);
                bw.pad(4)?;
            }
        }
        Ok(())
    }
}

/// Fills in the start of a section, which is the current position, and returns it.
fn start_section(bw: &mut Writer, name: &str) -> Result<i64> {
    bw.fill_i32(name, bw.position() as i32)?;
    Ok(bw.position())
}

/// Fills in the current position, counted from the start of its section.
fn fill_offset(bw: &mut Writer, name: String, base: i64) -> Result<()> {
    bw.fill_i32(name, (bw.position() - base) as i32)
}

impl Param {
    fn read(br: &mut Reader, version: GparamVersion, base_offsets: &BaseOffsets) -> Result<Self> {
        let field_count = count(br.read_i32()?)?;
        let offset = i64::from(br.read_i32()?);
        let (key, name) = if version == GparamVersion::V2 {
            let key = br.read_shift_jis()?;
            (key.clone(), key)
        } else {
            (br.read_utf16()?, br.read_utf16()?)
        };

        let mut fields = Vec::new();
        for offset in br.get_i32s(base_offsets.field_offsets + offset, field_count)? {
            br.set_position(base_offsets.fields + i64::from(offset));
            fields.push(Field::read(br, version, base_offsets)?);
        }
        Ok(Self { fields, key, name, comments: Vec::new() })
    }

    fn write(&self, bw: &mut Writer, version: GparamVersion, index: usize) -> Result<()> {
        bw.write_i32(stored_count(self.fields.len())?);
        bw.reserve_i32(format!("Param[{index}]FieldOffsetsOffset"))?;
        write_names(bw, version, &self.key, &self.name);
        Ok(())
    }
}

fn write_names(bw: &mut Writer, version: GparamVersion, key: &str, name: &str) {
    if version == GparamVersion::V2 {
        bw.write_shift_jis(key, true);
    } else {
        bw.write_utf16(key, true);
        bw.write_utf16(name, true);
    }
}

impl UnkParamExtra {
    fn read(br: &mut Reader, version: GparamVersion, ids_base: i64) -> Result<Self> {
        let group_index = br.read_i32()?;
        let id_count = count(br.read_i32()?)?;
        let ids_offset = i64::from(br.read_i32()?);
        let unk0c = if version >= GparamVersion::V5 { br.read_i32()? } else { 0 };
        Ok(Self { group_index, ids: br.get_i32s(ids_base + ids_offset, id_count)?, unk0c })
    }
}

impl Field {
    pub fn new(key: impl Into<String>, name: impl Into<String>, values: FieldValues) -> Self {
        let mut field = Self { key: key.into(), name: name.into(), capacity: 0, unk: 0, values };
        field.sync_capacity();
        field
    }

    /// Sets the capacity to the number of values.
    pub fn sync_capacity(&mut self) {
        self.capacity = self.values.len().try_into().unwrap_or(i16::MAX);
    }

    fn read(br: &mut Reader, version: GparamVersion, base_offsets: &BaseOffsets) -> Result<Self> {
        let values_offset = i64::from(br.read_i32()?);
        let value_ids_offset = i64::from(br.read_i32()?);
        let (field_type, capacity, unk);
        if version < GparamVersion::V6 {
            field_type = br.read_u8()?;
            capacity = br.read_u8()?.into();
            unk = br.read_i16()?;
        } else {
            capacity = br.read_i16()?;
            field_type = br.read_u8()?;
            unk = br.read_u8()?.into();
        }
        let (key, name) = if version == GparamVersion::V2 {
            (br.read_shift_jis()?, String::new())
        } else {
            (br.read_utf16()?, br.read_utf16()?)
        };

        let mut values = FieldValues::empty(field_type)
            .ok_or_else(|| Error::unsupported(format!("Unknown field type of {key}: 0x{field_type:X}")))?;
        let value_count = count(capacity)?;
        br.set_position(base_offsets.values + values_offset);
        for_values!(&mut values, list => {
            for _ in 0..value_count {
                list.push(FieldValue { id: 0, time_of_day: 0.0, value: Value::read(br, version)? });
            }
        });
        br.set_position(base_offsets.value_ids + value_ids_offset);
        for_values!(&mut values, list => {
            for value in list {
                value.read_id(br, version)?;
            }
        });
        Ok(Self { key, name, capacity, unk, values })
    }

    fn write(&self, bw: &mut Writer, version: GparamVersion, reservation: &str) -> Result<()> {
        bw.reserve_i32(format!("{reservation}ValuesOffset"))?;
        bw.reserve_i32(format!("{reservation}ValueIdsOffset"))?;
        if version < GparamVersion::V6 {
            bw.write_u8(self.values.type_code());
            bw.write_u8(self.capacity as u8);
            bw.write_i16(self.unk);
        } else {
            bw.write_i16(self.capacity);
            bw.write_u8(self.values.type_code());
            bw.write_u8(self.unk as u8);
        }
        write_names(bw, version, &self.key, &self.name);
        Ok(())
    }
}

impl FieldValues {
    pub fn len(&self) -> usize {
        for_values!(self, list => list.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The value ID of each.
    pub fn ids(&self) -> Vec<i32> {
        for_values!(self, list => list.iter().map(|value| value.id).collect())
    }

    /// The type as the file stores it.
    pub fn type_code(&self) -> u8 {
        match self {
            Self::Sbyte(_) => 1,
            Self::Short(_) => 2,
            Self::Int(_) => 3,
            Self::Long(_) => 4,
            Self::Byte(_) => 5,
            Self::Ushort(_) => 6,
            Self::Uint(_) => 7,
            Self::Ulong(_) => 8,
            Self::Float(_) => 9,
            Self::Double(_) => 10,
            Self::Bool(_) => 11,
            Self::Vec2(_) => 12,
            Self::Vec3(_) => 13,
            Self::Vec4(_) => 14,
            Self::Color(_) => 15,
            Self::String(_) => 16,
        }
    }

    /// No values, of the type with this code.
    pub fn empty(type_code: u8) -> Option<Self> {
        Some(match type_code {
            1 => Self::Sbyte(Vec::new()),
            2 => Self::Short(Vec::new()),
            3 => Self::Int(Vec::new()),
            4 => Self::Long(Vec::new()),
            5 => Self::Byte(Vec::new()),
            6 => Self::Ushort(Vec::new()),
            7 => Self::Uint(Vec::new()),
            8 => Self::Ulong(Vec::new()),
            9 => Self::Float(Vec::new()),
            10 => Self::Double(Vec::new()),
            11 => Self::Bool(Vec::new()),
            12 => Self::Vec2(Vec::new()),
            13 => Self::Vec3(Vec::new()),
            14 => Self::Vec4(Vec::new()),
            15 => Self::Color(Vec::new()),
            16 => Self::String(Vec::new()),
            _ => return None,
        })
    }
}

impl<T> FieldValue<T> {
    fn read_id(&mut self, br: &mut Reader, version: GparamVersion) -> Result<()> {
        self.id = br.read_i32()?;
        if version >= GparamVersion::V5 {
            self.time_of_day = br.read_f32()?;
        }
        Ok(())
    }

    fn write_id(&self, bw: &mut Writer, version: GparamVersion) {
        bw.write_i32(self.id);
        if version >= GparamVersion::V5 {
            bw.write_f32(self.time_of_day);
        }
    }
}

trait Value: Sized {
    fn read(br: &mut Reader, version: GparamVersion) -> Result<Self>;
    fn write(&self, bw: &mut Writer, version: GparamVersion);
}

macro_rules! simple_value {
    ($($type:ty: $read:ident, $write:ident;)*) => {$(
        impl Value for $type {
            fn read(br: &mut Reader, _version: GparamVersion) -> Result<Self> {
                br.$read()
            }

            fn write(&self, bw: &mut Writer, _version: GparamVersion) {
                bw.$write(*self);
            }
        }
    )*};
}

simple_value! {
    i8: read_i8, write_i8;
    i16: read_i16, write_i16;
    i32: read_i32, write_i32;
    i64: read_i64, write_i64;
    u8: read_u8, write_u8;
    u16: read_u16, write_u16;
    u32: read_u32, write_u32;
    u64: read_u64, write_u64;
    f32: read_f32, write_f32;
    f64: read_f64, write_f64;
    bool: read_bool, write_bool;
    Vector4: read_vector4, write_vector4;
    Color: read_rgba, write_rgba;
}

// Vectors take the room of four numbers

impl Value for Vector2 {
    fn read(br: &mut Reader, _version: GparamVersion) -> Result<Self> {
        let value = br.read_vector2()?;
        br.assert_i64(&[0])?;
        Ok(value)
    }

    fn write(&self, bw: &mut Writer, _version: GparamVersion) {
        bw.write_vector2(*self);
        bw.write_i64(0);
    }
}

impl Value for Vector3 {
    fn read(br: &mut Reader, _version: GparamVersion) -> Result<Self> {
        let value = br.read_vector3()?;
        br.assert_i32(&[0])?;
        Ok(value)
    }

    fn write(&self, bw: &mut Writer, _version: GparamVersion) {
        bw.write_vector3(*self);
        bw.write_i32(0);
    }
}

impl Value for String {
    fn read(br: &mut Reader, version: GparamVersion) -> Result<Self> {
        if version == GparamVersion::V2 {
            br.read_shift_jis()
        } else {
            br.read_utf16()
        }
    }

    fn write(&self, bw: &mut Writer, version: GparamVersion) {
        if version == GparamVersion::V2 {
            bw.write_shift_jis(self, false);
        } else {
            bw.write_utf16(self, true);
        }
    }
}
