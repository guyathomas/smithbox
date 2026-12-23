//! The arguments of an instruction: values aligned to their size, padded to 4 bytes in all.

use super::catalog::{ArgDef, InstrDef};
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArgType {
    U8 = 0,
    U16 = 1,
    U32 = 2,
    S8 = 3,
    S16 = 4,
    S32 = 5,
    F32 = 6,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArgValue {
    U8(u8),
    U16(u16),
    U32(u32),
    S8(i8),
    S16(i16),
    S32(i32),
    F32(f32),
}

impl ArgType {
    /// The type as the layouts name it.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "u8" => Self::U8,
            "u16" => Self::U16,
            "u32" => Self::U32,
            "s8" => Self::S8,
            "s16" => Self::S16,
            "s32" => Self::S32,
            "f32" => Self::F32,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::S8 => "s8",
            Self::S16 => "s16",
            Self::S32 => "s32",
            Self::F32 => "f32",
        }
    }

    pub fn size(self) -> usize {
        match self {
            Self::U8 | Self::S8 => 1,
            Self::U16 | Self::S16 => 2,
            Self::U32 | Self::S32 | Self::F32 => 4,
        }
    }

    /// The integer as a value of this type. None if it doesn't fit, or for a float.
    pub fn from_int(self, value: i64) -> Option<ArgValue> {
        Some(match self {
            Self::U8 => ArgValue::U8(value.try_into().ok()?),
            Self::U16 => ArgValue::U16(value.try_into().ok()?),
            Self::U32 => ArgValue::U32(value.try_into().ok()?),
            Self::S8 => ArgValue::S8(value.try_into().ok()?),
            Self::S16 => ArgValue::S16(value.try_into().ok()?),
            Self::S32 => ArgValue::S32(value.try_into().ok()?),
            Self::F32 => return None,
        })
    }

    fn read(self, br: &mut Reader) -> Result<ArgValue> {
        Ok(match self {
            Self::U8 => ArgValue::U8(br.read_u8()?),
            Self::U16 => ArgValue::U16(br.read_u16()?),
            Self::U32 => ArgValue::U32(br.read_u32()?),
            Self::S8 => ArgValue::S8(br.read_i8()?),
            Self::S16 => ArgValue::S16(br.read_i16()?),
            Self::S32 => ArgValue::S32(br.read_i32()?),
            Self::F32 => ArgValue::F32(br.read_f32()?),
        })
    }
}

impl ArgValue {
    pub fn arg_type(self) -> ArgType {
        match self {
            Self::U8(_) => ArgType::U8,
            Self::U16(_) => ArgType::U16,
            Self::U32(_) => ArgType::U32,
            Self::S8(_) => ArgType::S8,
            Self::S16(_) => ArgType::S16,
            Self::S32(_) => ArgType::S32,
            Self::F32(_) => ArgType::F32,
        }
    }

    /// The value as an integer; None for a float.
    pub fn as_int(self) -> Option<i64> {
        Some(match self {
            Self::U8(v) => v.into(),
            Self::U16(v) => v.into(),
            Self::U32(v) => v.into(),
            Self::S8(v) => v.into(),
            Self::S16(v) => v.into(),
            Self::S32(v) => v.into(),
            Self::F32(_) => return None,
        })
    }

    fn write(self, bw: &mut Writer) {
        match self {
            Self::U8(v) => bw.write_u8(v),
            Self::U16(v) => bw.write_u16(v),
            Self::U32(v) => bw.write_u32(v),
            Self::S8(v) => bw.write_i8(v),
            Self::S16(v) => bw.write_i16(v),
            Self::S32(v) => bw.write_i32(v),
            Self::F32(v) => bw.write_f32(v),
        }
    }
}

/// The bytes of an instruction with these arguments.
pub fn pack_args(args: &[ArgValue], big_endian: bool) -> Result<Vec<u8>> {
    let mut bw = Writer::new(big_endian);
    for arg in args {
        bw.pad(arg.arg_type().size() as i64)?;
        arg.write(&mut bw);
    }
    bw.pad(4)?;
    Ok(bw.data().to_vec())
}

/// The arguments' values, given their types. Fails when the data ends before the last one.
pub fn unpack_args(data: &[u8], types: &[ArgType], big_endian: bool) -> Result<Vec<ArgValue>> {
    let mut br = Reader::new(big_endian, data);
    types
        .iter()
        .map(|t| {
            br.pad(t.size() as i64)?;
            t.read(&mut br)
        })
        .collect()
}

/// The offset of each argument, and the size of them all.
pub fn arg_offsets(types: &[ArgType]) -> (Vec<usize>, usize) {
    let mut position = 0usize;
    let offsets = types
        .iter()
        .map(|t| {
            let offset = position.next_multiple_of(t.size());
            position = offset + t.size();
            offset
        })
        .collect();
    (offsets, position.next_multiple_of(4))
}

/// An argument unpacked with the instruction's layout.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedArg<'a> {
    /// The layout's argument; for a repeated last one, the same definition each time.
    pub def: &'a ArgDef,
    pub offset: usize,
    /// 0 for the defined arguments, 1.. for each extra repeat of the last one.
    pub repeat: usize,
    pub value: ArgValue,
}

/// Unpacks an instruction's arguments with its layout: the last argument repeats when the layout says so, otherwise a
/// use may stop before its optional arguments. Fails when the data fits no form of the layout, for the caller to show
/// it as raw bytes.
///
/// The bytes are in the file's byte order. (Smithbox decodes DarkSouls1BE instructions as little-endian.)
pub fn decode<'a>(def: &'a InstrDef, data: &[u8], big_endian: bool) -> Result<Vec<DecodedArg<'a>>> {
    let mut defs: Vec<&ArgDef> = def.args.iter().collect();
    let types = |defs: &[&ArgDef]| -> Vec<ArgType> { defs.iter().map(|a| a.arg_type).collect() };
    let mut size = arg_offsets(&types(&defs)).1;

    if let (true, Some(last)) = (def.repeat_last_arg, def.args.last()) {
        // Every repeat adds to the size, so no more of them fit than there are bytes
        let end = defs.iter().fold(0, |end: usize, a| end.next_multiple_of(a.arg_type.size()) + a.arg_type.size());
        let mut end = end;
        while end.next_multiple_of(4) < data.len() {
            defs.push(last);
            end += last.arg_type.size();
        }
        size = end.next_multiple_of(4);
    } else {
        let required = def.args.iter().take_while(|a| !a.optional).count();
        while size != data.len() && defs.len() > required {
            defs.pop();
            size = arg_offsets(&types(&defs)).1;
        }
    }
    if size != data.len() {
        return Err(Error::invalid_data(format!("{} bytes fit no form of the layout", data.len())));
    }

    let types = types(&defs);
    let values = unpack_args(data, &types, big_endian)?;
    let (offsets, _) = arg_offsets(&types);
    Ok(defs
        .into_iter()
        .zip(offsets)
        .zip(values)
        .enumerate()
        .map(|(i, ((arg, offset), value))| DecodedArg {
            def: arg,
            offset,
            repeat: (i + 1).saturating_sub(def.args.len()),
            value,
        })
        .collect())
}
