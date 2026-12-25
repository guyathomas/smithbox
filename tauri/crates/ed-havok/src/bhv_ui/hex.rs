//! The bytes at the cursor of the hex view as numbers (`BhvDisplay.HexInspector`).

use sb_contract::{AppError, Project, Registry, Result};
use sb_core::props::{format, parse};
use sb_edit::Edit;
use sb_fields::{FieldType, Value as Plain};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::edits::{gone, parse_bytes};
use super::words;
use crate::bhv_backend::{data, BhvBank, BhvChange, BhvEdit, BhvRecordKind, HISTORY};

/// So many bytes from the cursor on can be typed at once.
const SPAN: usize = 16;

pub(super) fn register(r: &mut Registry) {
    r.query("bhv/hex", |project, args: AtBytes| {
        let bytes = bytes_at(project, args)?;
        let kinds = [BhvHexKind::U8, BhvHexKind::S8, BhvHexKind::S16, BhvHexKind::S32, BhvHexKind::F32];
        let mut values: Vec<_> =
            kinds.into_iter().filter_map(|kind| Some(BhvHexValue { kind, text: format(&kind.read(bytes)?) })).collect();
        let span: Vec<_> = bytes.iter().take(SPAN).map(|byte| format!("{byte:02X}")).collect();
        values.push(BhvHexValue { kind: BhvHexKind::Bytes, text: span.join(" ") });
        Ok(values)
    });
    r.edit("bhv/hex/set", |project, args: SetBytes| {
        project.take_back()?;
        let SetBytes { at, kind, text } = args;
        let words = words(project);
        let is_too_long = bytes_at(project, at)?.len() < kind.size();
        let bytes = match kind.ty() {
            _ if is_too_long => return Err(gone()),
            Some(ty) => encode(&parse(&ty, &text, &words)?),
            None => parse_bytes(&text),
        };
        let wrong = || AppError::invalid(words.format("BHV_Edit_Hex_Invalid", &[&text]));
        let AtBytes { object, record, offset } = at;
        let edit = BhvEdit::Bytes { object, record, offset, bytes: bytes.ok_or_else(wrong)? };
        match BhvChange::new(project, edit)? {
            Some(change) => project.execute(HISTORY, Box::new(change)).map(|_| ()),
            None => Ok(()),
        }
    });
}

/// A place in raw data.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "BhvAtBytes")]
struct AtBytes {
    object: u32,
    record: BhvRecordKind,
    offset: usize,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "BhvSetBytes")]
struct SetBytes {
    at: AtBytes,
    kind: BhvHexKind,
    text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
enum BhvHexKind {
    U8,
    S8,
    S16,
    S32,
    F32,
    /// As hex digits. What is typed overwrites as many bytes; those past the end are dropped.
    Bytes,
}

/// The bytes read as one kind of number. One that would go past the end is left out.
#[derive(Debug, Clone, Serialize, TS)]
struct BhvHexValue {
    kind: BhvHexKind,
    text: String,
}

fn bytes_at(project: &Project, at: AtBytes) -> Result<&[u8]> {
    let (file, place) = project.parts.get::<BhvBank>()?.find(at.object).ok_or_else(gone)?;
    let bytes = data(file.bhv(), at.record, place).and_then(|data| data.get(at.offset..));
    bytes.filter(|bytes| !bytes.is_empty()).ok_or_else(gone)
}

impl BhvHexKind {
    fn ty(self) -> Option<FieldType> {
        Some(match self {
            Self::U8 => FieldType::U8,
            Self::S8 => FieldType::I8,
            Self::S16 => FieldType::I16,
            Self::S32 => FieldType::I32,
            Self::F32 => FieldType::F32,
            Self::Bytes => return None,
        })
    }

    fn size(self) -> usize {
        match self {
            Self::U8 | Self::S8 | Self::Bytes => 1,
            Self::S16 => 2,
            Self::S32 | Self::F32 => 4,
        }
    }

    fn read(self, bytes: &[u8]) -> Option<Plain> {
        Some(match self {
            Self::U8 => Plain::U8(*bytes.first()?),
            Self::S8 => Plain::I8(bytes.first()?.cast_signed()),
            Self::S16 => Plain::I16(i16::from_le_bytes(*bytes.first_chunk()?)),
            Self::S32 => Plain::I32(i32::from_le_bytes(*bytes.first_chunk()?)),
            Self::F32 => Plain::F32(f32::from_le_bytes(*bytes.first_chunk()?)),
            Self::Bytes => return None,
        })
    }
}

fn encode(value: &Plain) -> Option<Vec<u8>> {
    Some(match value {
        Plain::U8(value) => vec![*value],
        Plain::I8(value) => vec![value.cast_unsigned()],
        Plain::I16(value) => value.to_le_bytes().to_vec(),
        Plain::I32(value) => value.to_le_bytes().to_vec(),
        Plain::F32(value) => value.to_le_bytes().to_vec(),
        _ => return None,
    })
}
