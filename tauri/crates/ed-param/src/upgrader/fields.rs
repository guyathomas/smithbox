//! The fields of a param in two versions, which go together, and their values as text (`RegulationFields.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::{AppError, Result};
use sb_params::param_util::value_size;
use sb_params::{Column, DefType, Param, ParamDef, Value};
use sha2::{Digest, Sha256};

use super::diff::{FieldMove, RowKey};

/// What two fields need to have in common for one to take the value of the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shape {
    display_type: DefType,
    array_length: i32,
    is_bit_field: bool,
    bit_size: i32,
}

/// A field of one version.
#[derive(Debug, Clone)]
pub struct LayoutField {
    /// Its internal name. The second one with that name has `#2` behind it, the next `#3`.
    pub key: String,
    column: Column,
    shape: Shape,
    is_big_endian: bool,
}

impl LayoutField {
    pub fn has_shape_of(&self, other: &Self) -> bool {
        self.shape == other.shape
    }

    pub fn read(&self, row: &[u8]) -> Result<Value> {
        Ok(self.column.read(row, self.is_big_endian)?)
    }

    pub fn write(&self, row: &mut [u8], value: &Value) -> Result<()> {
        Ok(self.column.write(row, self.is_big_endian, value)?)
    }

    /// The bytes of the field, when two values are the same exactly when these are. Not so for a bit field, which shares its
    /// bytes, and for a text, which has anything behind its end.
    fn bytes(&self) -> Option<std::ops::Range<usize>> {
        let is_text = matches!(self.shape.display_type, DefType::FixStr | DefType::FixStrW);
        let start = self.column.byte_offset() as usize;
        let size = value_size(self.shape.display_type) as usize * self.column.array_length() as usize;
        (!is_text && !self.shape.is_bit_field).then_some(start..start + size)
    }

    /// Both ranges, for fields of the same shape.
    fn both_bytes(&self, other: &Self) -> Option<(std::ops::Range<usize>, std::ops::Range<usize>)> {
        let is_plain = self.shape == other.shape && self.is_big_endian == other.is_big_endian;
        is_plain.then(|| self.bytes().zip(other.bytes())).flatten()
    }

    /// Whether the field has the value that a field of the same shape has in another row.
    pub fn is_same(&self, row: &[u8], other: &Self, other_row: &[u8]) -> Result<bool> {
        if let Some((ours, theirs)) = self.both_bytes(other) {
            if let (Some(ours), Some(theirs)) = (row.get(ours), other_row.get(theirs)) {
                return Ok(ours == theirs);
            }
        }
        Ok(same_value(&self.read(row)?, &other.read(other_row)?))
    }

    /// Takes the value that a field of the same shape has in another row.
    pub fn copy_from(&self, row: &mut [u8], other: &Self, other_row: &[u8]) -> Result<()> {
        if let Some((ours, theirs)) = self.both_bytes(other) {
            if let (Some(ours), Some(theirs)) = (row.get_mut(ours), other_row.get(theirs)) {
                ours.copy_from_slice(theirs);
                return Ok(());
            }
        }
        self.write(row, &other.read(other_row)?)
    }

    /// Reads what [`format`] gives.
    pub fn parse(&self, text: &str) -> Result<Value> {
        if self.column.is_byte_array() {
            return from_hex(text).map(Value::Bytes);
        }
        let bits = text.strip_prefix("NaN:");
        let wrong = || AppError::invalid(format!("\"{text}\" isn't a value of {}", self.key));
        Ok(match (self.shape.display_type, bits) {
            (DefType::F32 | DefType::Angle32, Some(bits)) => {
                Value::F32(f32::from_bits(u32::from_str_radix(bits, 16).map_err(|_| wrong())?))
            }
            (DefType::F64, Some(bits)) => {
                Value::F64(f64::from_bits(u64::from_str_radix(bits, 16).map_err(|_| wrong())?))
            }
            _ => Value::Text(text.to_owned()).convert(self.shape.display_type, true)?,
        })
    }
}

/// The fields of a param in one version.
#[derive(Debug, Clone)]
pub struct ParamLayout {
    pub fields: Vec<LayoutField>,
    pub row_size: u32,
    by_key: HashMap<String, usize>,
}

impl ParamLayout {
    pub fn of(param: &Param) -> Self {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let field_of = |column: &Column| {
            let field = param.field(column)?;
            let name = field.internal_name.as_str();
            let count = counts.entry(name).and_modify(|count| *count += 1).or_insert(1);
            let shape = Shape {
                display_type: field.display_type,
                array_length: field.array_length,
                is_bit_field: column.is_bit_field(),
                bit_size: field.bit_size,
            };
            let key = if *count == 1 { name.to_owned() } else { format!("{name}#{count}") };
            Some(LayoutField { key, column: *column, shape, is_big_endian: param.big_endian })
        };
        let fields: Vec<_> = param.columns().iter().filter_map(field_of).collect();
        let by_key = fields.iter().enumerate().map(|(index, field)| (field.key.clone(), index)).collect();
        Self { fields, row_size: param.row_size().unwrap_or(0), by_key }
    }

    pub fn index(&self, key: &str) -> Option<usize> {
        self.by_key.get(key).copied()
    }

    pub fn get(&self, key: &str) -> Option<&LayoutField> {
        self.fields.get(self.index(key)?)
    }

    /// The field with this key, when it has the same shape too.
    pub fn counterpart(&self, field: &LayoutField) -> Option<usize> {
        self.index(&field.key).filter(|index| self.fields[*index].has_shape_of(field))
    }

    /// Whether a row can be taken as it is: the same fields in the same places.
    pub fn is_same(&self, other: &Self) -> bool {
        let same_place = |(a, b): (&LayoutField, &LayoutField)| {
            a.key == b.key
                && a.shape == b.shape
                && a.column.byte_offset() == b.column.byte_offset()
                && a.column.bit_offset() == b.column.bit_offset()
        };
        self.row_size == other.row_size
            && self.fields.len() == other.fields.len()
            && self.fields.iter().zip(&other.fields).all(same_place)
    }
}

/// Which field of the older version each one of the newer has its value from, and the other way round. It is the one with the
/// same key and shape, unless the diff says that another one moved there.
#[derive(Debug, Clone)]
pub struct FieldMap {
    /// For each newer field. `None` when it is new.
    pub older: Vec<Option<usize>>,
    /// For each older field.
    pub newer: Vec<Option<usize>>,
    pub is_identical: bool,
}

impl FieldMap {
    pub fn new(older: &ParamLayout, newer: &ParamLayout, moves: &[FieldMove]) -> Self {
        let mut map = Self {
            older: vec![None; newer.fields.len()],
            newer: vec![None; older.fields.len()],
            is_identical: older.is_same(newer),
        };
        let targets: HashSet<&str> = moves.iter().map(|field| field.to.as_str()).collect();
        for (n, field) in newer.fields.iter().enumerate().filter(|(_, field)| !targets.contains(field.key.as_str())) {
            if let Some(o) = older.counterpart(field) {
                map.join(o, n);
            }
        }
        for FieldMove { from, to } in moves {
            if let (Some(o), Some(n)) = (older.index(from), newer.index(to)) {
                if older.fields[o].has_shape_of(&newer.fields[n]) {
                    map.join(o, n);
                }
            }
        }
        map
    }

    fn join(&mut self, older: usize, newer: usize) {
        self.older[newer] = Some(older);
        self.newer[older] = Some(newer);
    }

    /// A newer row in the older layout.
    ///
    /// It starts as the newer bytes, so that the bits that belong to no field stay where they are.
    pub fn to_older(&self, row: &[u8], newer: &ParamLayout, older: &ParamLayout) -> Result<Vec<u8>> {
        let mut result = resized(row, older.row_size);
        if !self.is_identical {
            for (field, n) in older.fields.iter().zip(&self.newer) {
                if let Some(n) = n {
                    field.copy_from(&mut result, &newer.fields[*n], row)?;
                }
            }
        }
        Ok(result)
    }
}

/// Cut off, or with zeroes behind it.
pub fn resized(row: &[u8], size: u32) -> Vec<u8> {
    let mut row = row.to_vec();
    row.resize(size as usize, 0);
    row
}

/// Bit for bit: `Value` calls all NaN equal, and 0 and -0.
pub fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::F32(a), Value::F32(b)) => a.to_bits() == b.to_bits(),
        (Value::F64(a), Value::F64(b)) => a.to_bits() == b.to_bits(),
        _ => a == b,
    }
}

/// Whether it is what a row of zeroes has.
pub fn is_zero(value: &Value) -> bool {
    match value {
        Value::Bytes(bytes) => bytes.iter().all(|byte| *byte == 0),
        Value::Text(text) => text.is_empty(),
        Value::F32(value) => value.to_bits() == 0,
        Value::F64(value) => value.to_bits() == 0,
        Value::I8(value) => *value == 0,
        Value::U8(value) => *value == 0,
        Value::I16(value) => *value == 0,
        Value::U16(value) => *value == 0,
        Value::I32(value) => *value == 0,
        Value::U32(value) => *value == 0,
    }
}

/// The value as it is in a diff. A NaN keeps its bits: some fields have FFFFFFFF.
pub fn format(value: &Value) -> String {
    match value {
        Value::Bytes(bytes) => to_hex(bytes),
        Value::F32(value) if value.is_nan() => format!("NaN:{:08X}", value.to_bits()),
        Value::F64(value) if value.is_nan() => format!("NaN:{:016X}", value.to_bits()),
        value => value.to_string(),
    }
}

pub fn to_hex(bytes: &[u8]) -> String {
    let digit = |half: u8| char::from(b"0123456789ABCDEF"[usize::from(half)]);
    bytes.iter().flat_map(|byte| [digit(byte >> 4), digit(byte & 15)]).collect()
}

pub fn from_hex(text: &str) -> Result<Vec<u8>> {
    let digit = |byte: &u8| char::from(*byte).to_digit(16);
    let two = |pair: &[u8; 2]| Some((digit(&pair[0])? << 4 | digit(&pair[1])?) as u8);
    let (pairs, rest) = text.as_bytes().as_chunks();
    let bytes = pairs.iter().map(two).collect::<Option<Vec<u8>>>().filter(|_| rest.is_empty());
    bytes.ok_or_else(|| AppError::invalid("The text isn't made of bytes in hexadecimal"))
}

/// Of the rows of a param: IDs, names, order and bytes.
pub fn hash(param: &Param) -> Result<String> {
    let mut hash = Sha256::new();
    for (index, row) in param.rows().iter().enumerate() {
        hash.update(row.id.to_le_bytes());
        hash.update(row.name.as_deref().unwrap_or("\u{1}null"));
        hash.update([0]);
        hash.update(param.row_data(index)?);
    }
    Ok(to_hex(&hash.finalize()[..16]))
}

/// The key of each row, in their order.
pub fn row_keys(param: &Param) -> Vec<RowKey> {
    let mut counts: HashMap<i32, i32> = HashMap::with_capacity(param.rows().len());
    let key = |id: i32| {
        let next = counts.entry(id).or_insert(0);
        let index = *next;
        *next += 1;
        RowKey { id, index }
    };
    param.rows().iter().map(|row| row.id).map(key).collect()
}

/// A param without rows in the layout that a version has, with the header of another param.
pub fn empty_param(def: &Arc<ParamDef>, version: u64, header: &Param) -> Result<Param> {
    let mut param = Param::from_paramdef(def.clone(), header.big_endian, version)?;
    param.format_2d = header.format_2d;
    param.format_2e = header.format_2e;
    param.paramdef_format_version = header.paramdef_format_version;
    param.unk06 = header.unk06;
    param.paramdef_data_version = header.paramdef_data_version;
    Ok(param)
}

#[cfg(test)]
mod tests {
    use sb_settings::Assets;

    use super::*;

    /// No paramdef read from a file has two fields of one version with the same name.
    #[test]
    fn fields_with_the_same_name() {
        let xml = std::fs::read(Assets::path("PARAM").join("ER/Defs/EquipParamAccessory.xml")).unwrap();
        let mut def = ParamDef::from_xml(&xml, true).unwrap();
        let numbers: Vec<_> =
            (0..def.fields.len()).filter(|index| def.fields[*index].display_type == DefType::S32).collect();
        for index in &numbers[..3] {
            def.fields[*index].internal_name = "same".to_owned();
        }
        let layout = ParamLayout::of(&Param::from_paramdef(Arc::new(def), false, 0).unwrap());
        let keys: Vec<_> = layout.fields.iter().map(|field| &field.key).filter(|key| key.starts_with("same")).collect();
        assert_eq!(keys, ["same", "same#2", "same#3"]);
        // Each is in its own place
        let mut row = vec![0; layout.row_size as usize];
        layout.get("same#2").unwrap().write(&mut row, &Value::I32(7)).unwrap();
        let read = |key: &str| layout.get(key).unwrap().read(&row).unwrap().to_i32().unwrap();
        assert_eq!([read("same"), read("same#2"), read("same#3")], [0, 7, 0]);
    }
}
