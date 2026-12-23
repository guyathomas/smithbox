use crate::param_util::{bit_limit, is_array_type, value_size};
use crate::paramdef::{DefType, Field, ParamDef};
use crate::Value;
use sb_io::{encoding, Error, Result};

/// A field in the rows of a param: where it is and how to read and write it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Column {
    field: usize,
    display_type: DefType,
    byte_offset: u32,
    bit_offset: u32,
    /// None if the field isn't a bit field.
    bit_size: Option<u32>,
    array_length: u32,
}

/// Where a paramdef puts its fields in a row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    pub columns: Vec<Column>,
    /// The size of a row in bytes.
    pub row_size: u32,
}

impl Layout {
    /// `regulation_version` picks the fields of a version aware def; `u64::MAX` is the latest version.
    pub fn of(def: &ParamDef, regulation_version: u64) -> Result<Self> {
        let too_large = || Error::invalid_data(format!("The rows of {} are too large.", def.param_type));
        let mut columns = Vec::with_capacity(def.fields.len());
        let mut byte_offset = 0u32;
        // The bit fields being read share a value of this type, up to this bit
        let mut bits: Option<(DefType, i32)> = None;
        let mut last_size = 0;

        for (index, field) in def.fields.iter().enumerate() {
            if def.version_aware && !field.is_valid_for_regulation_version(regulation_version) {
                continue;
            }

            let display_type = field.display_type;
            let limit = bit_limit(display_type).filter(|_| field.bit_size != -1);
            if let Some(limit) = limit {
                let bit_type = if display_type == DefType::Dummy8 { DefType::U8 } else { display_type };
                if !(1..=limit).contains(&field.bit_size) {
                    return Err(Error::invalid_data(format!(
                        "Bit size {} of {} is not possible in type {bit_type}.",
                        field.bit_size, field.internal_name
                    )));
                }

                // Moves on by the size of the new type rather than the one it moves past, as in Andre. The two only
                // differ if bit fields of one size directly follow those of another.
                last_size = value_size(bit_type);
                let bit_offset = match bits {
                    Some((last_type, offset)) if last_type == bit_type && offset + field.bit_size <= limit => offset,
                    Some(_) => {
                        byte_offset = byte_offset.checked_add(last_size).ok_or_else(too_large)?;
                        0
                    }
                    None => 0,
                };

                columns.push(Column {
                    field: index,
                    display_type,
                    byte_offset,
                    bit_offset: bit_offset.unsigned_abs(),
                    bit_size: Some(field.bit_size.unsigned_abs()),
                    array_length: 1,
                });
                bits = Some((bit_type, bit_offset + field.bit_size));
            } else {
                // Move past the bits read last
                if bits.take().is_some() {
                    byte_offset = byte_offset.checked_add(last_size).ok_or_else(too_large)?;
                }

                let array_length = if is_array_type(display_type) {
                    u32::try_from(field.array_length).map_err(|_| {
                        Error::invalid_data(format!("Array length of {} is negative.", field.internal_name))
                    })?
                } else {
                    1
                };
                columns.push(Column {
                    field: index,
                    display_type,
                    byte_offset,
                    bit_offset: 0,
                    bit_size: None,
                    array_length,
                });
                byte_offset = value_size(display_type)
                    .checked_mul(array_length)
                    .and_then(|size| byte_offset.checked_add(size))
                    .ok_or_else(too_large)?;
            }
        }

        if bits.is_some() {
            byte_offset = byte_offset.checked_add(last_size).ok_or_else(too_large)?;
        }
        if i32::try_from(byte_offset).is_err() {
            return Err(too_large());
        }
        Ok(Self { columns, row_size: byte_offset })
    }
}

impl Column {
    /// The paramdef field this column is for. The def must be the one the layout came from.
    pub fn field<'a>(&self, def: &'a ParamDef) -> Option<&'a Field> {
        def.fields.get(self.field)
    }

    /// The index of the field in the paramdef. Differs from the column's own index if fields before it don't exist in
    /// the regulation version.
    pub fn field_index(&self) -> usize {
        self.field
    }

    pub fn display_type(&self) -> DefType {
        self.display_type
    }

    /// Where the field starts in a row's data, in bytes (for a bit field, the first byte of the value it shares).
    pub fn byte_offset(&self) -> u32 {
        self.byte_offset
    }

    /// The field's first bit in the value it shares with other bit fields, from the lowest.
    pub fn bit_offset(&self) -> u32 {
        self.bit_offset
    }

    /// The number of bits, or None if the field isn't a bit field.
    pub fn bit_size(&self) -> Option<u32> {
        self.bit_size
    }

    pub fn is_bit_field(&self) -> bool {
        self.bit_size.is_some()
    }

    /// The number of elements of a dummy8, fixstr or fixstrW; otherwise 1.
    pub fn array_length(&self) -> u32 {
        self.array_length
    }

    /// Whether the value is a byte array. A dummy8 of a single byte is a number.
    pub fn is_byte_array(&self) -> bool {
        self.display_type == DefType::Dummy8 && self.array_length > 1
    }

    /// Reads a value as the Param Editor's text shows it, into the type this column holds.
    pub fn parse_value(&self, text: &str) -> Result<Value> {
        if self.is_byte_array() {
            return Value::parse_bytes(text, self.array_length as usize);
        }
        Value::Text(text.into()).convert(self.display_type, true)
    }

    /// The field's value in a row's data.
    ///
    /// Bit fields of signed types give the whole value they share with other fields rather than their own bits, as in
    /// Andre. The unsigned types, which all but a few of AC6's paramdefs use, work as expected.
    pub fn read(&self, row: &[u8], big_endian: bool) -> Result<Value> {
        Ok(match self.display_type {
            DefType::S8 => Value::I8(i8::from_le_bytes(self.array(row, big_endian)?)),
            DefType::S16 => Value::I16(i16::from_le_bytes(self.array(row, big_endian)?)),
            DefType::S32 | DefType::B32 => Value::I32(i32::from_le_bytes(self.array(row, big_endian)?)),
            DefType::F32 | DefType::Angle32 => Value::F32(f32::from_le_bytes(self.array(row, big_endian)?)),
            DefType::F64 => Value::F64(f64::from_le_bytes(self.array(row, big_endian)?)),
            DefType::Dummy8 if self.is_byte_array() => {
                Value::Bytes(self.bytes(row, self.array_length as usize)?.to_vec())
            }
            DefType::U8 | DefType::Dummy8 => {
                let [value] = self.array(row, big_endian)?;
                Value::U8(self.take_bits(value.into()) as u8)
            }
            DefType::U16 => {
                let value = u16::from_le_bytes(self.array(row, big_endian)?);
                Value::U16(self.take_bits(value.into()) as u16)
            }
            DefType::U32 => Value::U32(self.take_bits(u32::from_le_bytes(self.array(row, big_endian)?))),
            DefType::FixStr => {
                let bytes = self.bytes(row, self.array_length as usize)?;
                let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                Value::Text(encoding::decode_shift_jis(&bytes[..end]))
            }
            DefType::FixStrW => {
                let bytes = self.bytes(row, self.array_length as usize * 2)?;
                let end = bytes.as_chunks().0.iter().position(|c| c == &[0, 0]).map_or(bytes.len(), |i| i * 2);
                Value::Text(encoding::decode_utf16(&bytes[..end], big_endian))
            }
        })
    }

    /// Stores a value, which must be of the type `read` gives, in a row's data. Bits above a bit field's size are
    /// dropped, and text that is too long is cut off.
    ///
    /// Bit fields of signed types overwrite the other fields they share a value with, as in Andre (see `read`).
    pub fn write(&self, row: &mut [u8], big_endian: bool, value: &Value) -> Result<()> {
        match (self.display_type, value) {
            (DefType::S8, Value::I8(v)) => self.store(row, big_endian, v.to_le_bytes()),
            (DefType::S16, Value::I16(v)) => self.store(row, big_endian, v.to_le_bytes()),
            (DefType::S32 | DefType::B32, Value::I32(v)) => self.store(row, big_endian, v.to_le_bytes()),
            (DefType::F32 | DefType::Angle32, Value::F32(v)) => self.store(row, big_endian, v.to_le_bytes()),
            (DefType::F64, Value::F64(v)) => self.store(row, big_endian, v.to_le_bytes()),
            (DefType::Dummy8, Value::Bytes(bytes)) if self.is_byte_array() => {
                // Fewer bytes leave the rest as they are
                if bytes.len() > self.array_length as usize {
                    return Err(Error::invalid_operation(format!(
                        "{} bytes don't fit in a field of {}.",
                        bytes.len(),
                        self.array_length
                    )));
                }
                self.bytes_mut(row, bytes.len())?.copy_from_slice(bytes);
                Ok(())
            }
            (DefType::U8 | DefType::Dummy8, Value::U8(v)) if !self.is_byte_array() => {
                let [old] = self.array(row, big_endian)?;
                self.store(row, big_endian, [self.put_bits(old.into(), (*v).into()) as u8])
            }
            (DefType::U16, Value::U16(v)) => {
                let old = u16::from_le_bytes(self.array(row, big_endian)?);
                self.store(row, big_endian, (self.put_bits(old.into(), (*v).into()) as u16).to_le_bytes())
            }
            (DefType::U32, Value::U32(v)) => {
                let old = u32::from_le_bytes(self.array(row, big_endian)?);
                self.store(row, big_endian, self.put_bits(old, *v).to_le_bytes())
            }
            (DefType::FixStr, Value::Text(text)) => {
                self.store_text(row, self.array_length as usize, encoding::encode_shift_jis(text))
            }
            (DefType::FixStrW, Value::Text(text)) => {
                self.store_text(row, self.array_length as usize * 2, encoding::encode_utf16(text, big_endian))
            }
            _ => Err(Error::invalid_operation(format!(
                "The value {value} is not of the type of a {} field.",
                self.display_type
            ))),
        }
    }

    fn mask(bit_size: u32) -> u32 {
        u32::MAX >> (32 - bit_size)
    }

    fn take_bits(&self, value: u32) -> u32 {
        self.bit_size.map_or(value, |size| value >> self.bit_offset & Self::mask(size))
    }

    fn put_bits(&self, old: u32, value: u32) -> u32 {
        self.bit_size.map_or(value, |size| {
            let mask = Self::mask(size) << self.bit_offset;
            old & !mask | value << self.bit_offset & mask
        })
    }

    fn outside_row(&self, row_size: usize) -> Error {
        Error::invalid_operation(format!(
            "A field at 0x{:X} is outside a row of 0x{row_size:X} bytes.",
            self.byte_offset
        ))
    }

    fn bytes<'a>(&self, row: &'a [u8], size: usize) -> Result<&'a [u8]> {
        let start = self.byte_offset as usize;
        row.get(start..start + size).ok_or_else(|| self.outside_row(row.len()))
    }

    fn bytes_mut<'a>(&self, row: &'a mut [u8], size: usize) -> Result<&'a mut [u8]> {
        let start = self.byte_offset as usize;
        let error = self.outside_row(row.len());
        row.get_mut(start..start + size).ok_or(error)
    }

    /// The bytes of a number, turned into little-endian order.
    fn array<const N: usize>(&self, row: &[u8], big_endian: bool) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        bytes.copy_from_slice(self.bytes(row, N)?);
        if big_endian {
            bytes.reverse();
        }
        Ok(bytes)
    }

    fn store<const N: usize>(&self, row: &mut [u8], big_endian: bool, mut bytes: [u8; N]) -> Result<()> {
        if big_endian {
            bytes.reverse();
        }
        self.bytes_mut(row, N)?.copy_from_slice(&bytes);
        Ok(())
    }

    fn store_text(&self, row: &mut [u8], size: usize, text: Vec<u8>) -> Result<()> {
        let target = self.bytes_mut(row, size)?;
        let length = text.len().min(size);
        target[..length].copy_from_slice(&text[..length]);
        target[length..].fill(0);
        Ok(())
    }
}
