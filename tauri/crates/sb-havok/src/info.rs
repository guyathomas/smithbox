//! What a Havok file says about itself, read from its header without decoding any objects.

use crate::profile::{HavokContainer, HavokSdk};
use sb_io::encoding::decode_ascii;
use std::fmt;

const PACKFILE_MAGIC: u32 = 0x57E0E057;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HavokFileInfo {
    pub container: HavokContainer,
    pub sdk: HavokSdk,
    /// The packfile's contents version or the tagfile's or compendium's SDKV, as stored.
    pub sdk_version: String,
    /// Packfiles only: 4, 5, 8, 9 or 11.
    pub header_version: Option<i32>,
    /// Always 8 for tagfiles.
    pub pointer_size: u8,
    pub big_endian: bool,
    /// Tagfile: its types are in a compendium (TCRF section) rather than in the file (TYPE section).
    pub uses_compendium: bool,
    /// Tagfile: the id of the compendium it refers to, or 0.
    pub compendium_ref: u64,
    /// Compendium: the ids tagfiles use to refer to it.
    pub compendium_ids: Vec<u64>,
    /// Packfile: the class names in the class-name section, in file order.
    pub class_names: Vec<String>,
    /// First four bytes, little-endian, for reporting unknown files.
    pub magic: u32,
}

impl HavokFileInfo {
    /// Reads the header of a decompressed Havok file. Never fails: unrecognised or truncated data gives an unknown
    /// container.
    pub fn read(data: &[u8]) -> Self {
        read(data).unwrap_or_else(|| {
            // Truncated or damaged: a section or string runs past the end of the data
            Self { magic: u32_at(data, 0, false).unwrap_or(0), ..Self::default() }
        })
    }
}

impl fmt::Display for HavokFileInfo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.container {
            HavokContainer::Packfile => write!(
                f,
                "Packfile v{} {} {}-bit {}",
                self.header_version.unwrap_or(-1),
                self.sdk_version,
                u32::from(self.pointer_size) * 8,
                if self.big_endian { "BE" } else { "LE" }
            ),
            HavokContainer::Tagfile => {
                write!(f, "Tagfile {}{}", self.sdk_version, if self.uses_compendium { " +compendium" } else { "" })
            }
            HavokContainer::Compendium => write!(f, "Compendium {}", self.sdk_version),
            container => write!(f, "{container:?} {:08X}", self.magic),
        }
    }
}

fn read(data: &[u8]) -> Option<HavokFileInfo> {
    if data.len() < 8 {
        return Some(HavokFileInfo::default());
    }
    let magic = u32_at(data, 0, false)?;

    // The packfile magics are palindromes, so they read the same in either byte order
    if magic == PACKFILE_MAGIC {
        return read_packfile(data, magic);
    }
    if matches!(magic, 0xCAB00D1E | 0x1E0DB0CA | 0xD011FACE | 0xCEFA11D0) {
        return Some(HavokFileInfo { container: HavokContainer::LegacyTagfile, magic, ..Default::default() });
    }
    match &data[4..8] {
        b"TAG0" => read_tagfile(data, magic, HavokContainer::Tagfile),
        b"TCM0" => read_tagfile(data, magic, HavokContainer::Compendium),
        _ if looks_like_xml(data) => {
            Some(HavokFileInfo { container: HavokContainer::Xml, magic, ..Default::default() })
        }
        _ => Some(HavokFileInfo { magic, ..Default::default() }),
    }
}

fn read_packfile(data: &[u8], magic: u32) -> Option<HavokFileInfo> {
    if data.len() < 0x40 {
        return Some(HavokFileInfo { container: HavokContainer::Packfile, magic, ..Default::default() });
    }
    let big_endian = data[0x11] == 0;
    let int = |offset: i64| u32_at(data, offset, big_endian).map(|v| v as i32);
    let header_version = int(0x0C)?;
    let sdk_version = fix_str(data, 0x28, 16);

    // The class-name section is the first section. From header version 11 the section headers start after an extended
    // header whose size is at 0x3E.
    let mut section_start = 0x40;
    if header_version >= 0x0B {
        let size = [data[0x3E], data[0x3F]];
        section_start += i64::from(if big_endian { i16::from_be_bytes(size) } else { i16::from_le_bytes(size) });
    }
    let length = data.len() as i64;
    let mut class_names = Vec::new();
    if section_start + 28 <= length {
        let start = int(section_start + 20)?;
        let end = i64::from(start.wrapping_add(int(section_start + 24)?)).min(length);
        let mut position = i64::from(start);
        while start >= 0 && position + 5 < end {
            if int(position)? == -1 {
                break;
            }
            // The signature, then 0x09
            position += 5;
            let name = &data[position as usize..end as usize];
            let name = name.split(|&b| b == 0).next().unwrap_or_default();
            class_names.push(decode_ascii(name));
            position += name.len() as i64 + 1;
        }
    }

    Some(HavokFileInfo {
        container: HavokContainer::Packfile,
        magic,
        header_version: Some(header_version),
        pointer_size: data[0x10],
        big_endian,
        sdk: HavokSdk::from_version_string(&sdk_version),
        sdk_version,
        class_names,
        ..Default::default()
    })
}

fn read_tagfile(data: &[u8], magic: u32, container: HavokContainer) -> Option<HavokFileInfo> {
    let mut info = HavokFileInfo { container, magic, pointer_size: 8, ..Default::default() };

    // The child sections of the root: a big-endian size (with 2 flag bits) that includes the header, then the id
    let end = ((u32_at(data, 0, true)? & 0x3FFFFFFF) as usize).min(data.len());
    let mut start = 8;
    while start + 8 <= end {
        let size = (u32_at(data, start as i64, true)? & 0x3FFFFFFF) as usize;
        if size < 8 {
            break;
        }
        match &data[start + 4..start + 8] {
            b"SDKV" => info.sdk_version = fix_str(data, start + 8, size - 8),
            b"TCRF" => {
                info.uses_compendium = true;
                if size >= 16 {
                    info.compendium_ref = u64_at(data, start + 8)?;
                }
            }
            b"TCID" => {
                info.compendium_ids.clear();
                for offset in (start + 8..=(start + size).saturating_sub(8)).step_by(8) {
                    info.compendium_ids.push(u64_at(data, offset)?);
                }
            }
            _ => {}
        }
        start += size;
    }
    info.sdk = HavokSdk::from_version_string(&info.sdk_version);
    Some(info)
}

fn u32_at(data: &[u8], offset: i64, big_endian: bool) -> Option<u32> {
    let start = usize::try_from(offset).ok()?;
    let bytes = data.get(start..)?.first_chunk()?;
    Some(if big_endian { u32::from_be_bytes(*bytes) } else { u32::from_le_bytes(*bytes) })
}

fn u64_at(data: &[u8], offset: usize) -> Option<u64> {
    data.get(offset..)?.first_chunk().map(|b| u64::from_le_bytes(*b))
}

/// Text up to a null or 0xFF, or the end of the field or the data.
fn fix_str(data: &[u8], offset: usize, length: usize) -> String {
    let field = data.get(offset..).unwrap_or_default();
    let field = &field[..length.min(field.len())];
    let end = field.iter().position(|b| matches!(b, 0 | 0xFF)).unwrap_or(field.len());
    decode_ascii(&field[..end])
}

fn looks_like_xml(data: &[u8]) -> bool {
    let text = data.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(data);
    text.iter().find(|b| !matches!(b, b' ' | b'\r' | b'\n' | b'\t')) == Some(&b'<')
}
