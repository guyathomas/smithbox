//! The file format of a design (`AcDesign.cs`): a header, sections with names, and a trailer, most of the time compressed
//! in an `ASMC` container. Everything is kept as it was read, also what nobody knows the meaning of.

use std::io::{Error, Read, Result as IoResult, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use sb_io::encoding::{decode_ascii, decode_utf16, encode_utf16};
use sb_settings::Localization;

const CONTAINER: &[u8] = b"ASMC";
/// What the header and the trailer begin with, and no section.
const MARK: &[u8] = b"----";
/// For the content of all designs of a binder: far more than they have. A few bytes of zlib can have a thousand times as many
/// zeros in them, and the designs stay in the memory.
pub const ROOM: usize = 0x400_0000;

/// The sections with a text.
pub const AC_NAME: &str = "AcName";
/// Older designs don't have it.
pub const DATA_NAME: &str = "DataName";
const ASSEMBLE: &str = "Assemble";
const COLORING: &str = "Coloring";

/// The paint has this many records of [`COLORS`] colours, and of other values.
const RECORDS: usize = 14;
const RECORD_SIZE: usize = 68;
/// Six whose use is known, then four others.
pub const COLORS: usize = 10;

/// Red, green, blue and alpha.
pub type Color = [u8; 4];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Design {
    /// The second field of the container, 0x00291222 in all files of the game. `None` for a file without a container.
    container: Option<i32>,
    header: [u8; 32],
    sections: Vec<Section>,
    trailer: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Section {
    /// Filled up with zeros.
    name: [u8; 16],
    version: i32,
    padding: [u8; 8],
    data: Vec<u8>,
}

/// Why a file isn't a design.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesignError {
    /// The sizes in the container can't be.
    Sizes,
    /// What is in the container can't be decompressed, or ends early.
    Compression,
    NoHeader,
    NoTrailer,
    /// The header of a section at this offset isn't complete.
    SectionHeader(usize),
    /// The data of the section with this name isn't complete.
    Section(String),
}

impl DesignError {
    pub fn text(&self, words: &Localization) -> String {
        match self {
            Self::Sizes => words.get("PARAM_AcAssembly_Damaged_Sizes").to_owned(),
            Self::Compression => words.get("PARAM_AcAssembly_Damaged_Compression").to_owned(),
            Self::NoHeader => words.get("PARAM_AcAssembly_Damaged_Header").to_owned(),
            Self::NoTrailer => words.get("PARAM_AcAssembly_Damaged_Trailer").to_owned(),
            Self::SectionHeader(offset) => {
                words.format("PARAM_AcAssembly_Damaged_Section_Header", &[&format!("{offset:X}")])
            }
            Self::Section(name) => words.format("PARAM_AcAssembly_Damaged_Section", &[name]),
        }
    }
}

/// Takes the first bytes off.
fn take<const N: usize>(bytes: &mut &[u8]) -> Option<[u8; N]> {
    let (first, rest) = bytes.split_first_chunk()?;
    *bytes = rest;
    Some(*first)
}

fn take_size(bytes: &mut &[u8]) -> Option<usize> {
    usize::try_from(i32::from_le_bytes(take(bytes)?)).ok()
}

impl Section {
    /// The section without its data, and the size of that. `None` when it isn't complete.
    fn read_header(bytes: &mut &[u8]) -> Option<(Self, i32)> {
        let name = take(bytes)?;
        let size = i32::from_le_bytes(take(bytes)?);
        let version = i32::from_le_bytes(take(bytes)?);
        Some((Self { name, version, padding: take(bytes)?, data: Vec::new() }, size))
    }

    fn read(bytes: &mut &[u8], offset: usize) -> Result<Self, DesignError> {
        let (mut section, size) = Self::read_header(bytes).ok_or(DesignError::SectionHeader(offset))?;
        let data = usize::try_from(size).ok().and_then(|size| bytes.split_at_checked(size));
        let (data, rest) = data.ok_or_else(|| DesignError::Section(decode_ascii(trimmed(&section.name))))?;
        section.data = data.to_vec();
        *bytes = rest;
        Ok(section)
    }

    fn write(&self, out: &mut Vec<u8>) -> IoResult<()> {
        out.extend(self.name);
        out.extend(size(self.data.len())?);
        out.extend(self.version.to_le_bytes());
        out.extend(self.padding);
        out.extend(&self.data);
        Ok(())
    }
}

fn trimmed(name: &[u8]) -> &[u8] {
    let end = name.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1);
    &name[..end]
}

fn size(size: usize) -> IoResult<[u8; 4]> {
    i32::try_from(size).map(i32::to_le_bytes).map_err(Error::other)
}

/// What sets something does nothing when the design has no place for it.
impl Design {
    /// Takes what is decompressed off the `room`. What is said to need more isn't read.
    pub fn read(file: &[u8], room: &mut usize) -> Result<Self, DesignError> {
        let Some(mut rest) = file.strip_prefix(CONTAINER).filter(|rest| rest.len() >= 12) else {
            return Self::read_plain(file, None);
        };
        let container = take(&mut rest).map(i32::from_le_bytes);
        let (compressed, size) = (take_size(&mut rest), take_size(&mut rest));
        let compressed = compressed.and_then(|size| rest.get(..size)).ok_or(DesignError::Sizes)?;
        let size = size.filter(|size| *size <= *room).ok_or(DesignError::Sizes)?;
        let mut plain = Vec::new();
        let read = ZlibDecoder::new(compressed).take(size as u64).read_to_end(&mut plain);
        if read.is_err() || plain.len() != size {
            return Err(DesignError::Compression);
        }
        *room -= size;
        Self::read_plain(&plain, container)
    }

    fn read_plain(plain: &[u8], container: Option<i32>) -> Result<Self, DesignError> {
        let mut rest = plain;
        let header = take(&mut rest).filter(|header: &[u8; 32]| header.starts_with(MARK));
        let header = header.ok_or(DesignError::NoHeader)?;
        let mut sections = Vec::new();
        while !rest.starts_with(MARK) {
            if rest.len() < MARK.len() {
                return Err(DesignError::NoTrailer);
            }
            let offset = plain.len() - rest.len();
            sections.push(Section::read(&mut rest, offset)?);
        }
        Ok(Self { container, header, sections, trailer: rest.to_vec() })
    }

    /// The file, compressed if it was.
    pub fn to_bytes(&self) -> IoResult<Vec<u8>> {
        let plain = self.plain()?;
        let Some(version) = self.container else { return Ok(plain) };
        let mut zlib = ZlibEncoder::new(Vec::new(), Compression::best());
        zlib.write_all(&plain)?;
        let compressed = zlib.finish()?;
        let mut file = CONTAINER.to_vec();
        file.extend(version.to_le_bytes());
        file.extend(size(compressed.len())?);
        file.extend(size(plain.len())?);
        file.extend(compressed);
        Ok(file)
    }

    /// The content without the container.
    pub fn plain(&self) -> IoResult<Vec<u8>> {
        let mut plain = self.header.to_vec();
        self.sections.iter().try_for_each(|section| section.write(&mut plain))?;
        plain.extend(&self.trailer);
        Ok(plain)
    }

    pub fn is_compressed(&self) -> bool {
        self.container.is_some()
    }

    /// The first section with this name.
    fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|section| trimmed(&section.name) == name.as_bytes())
    }

    fn section_mut(&mut self, name: &str) -> Option<&mut Section> {
        self.sections.iter_mut().find(|section| trimmed(&section.name) == name.as_bytes())
    }

    /// The text of a section, up to the first 0. `None` when the design doesn't have it.
    pub fn text(&self, name: &str) -> Option<String> {
        let mut text = decode_utf16(&self.section(name)?.data, false);
        text.truncate(text.find('\0').unwrap_or(text.len()));
        Some(text)
    }

    pub fn set_text(&mut self, name: &str, text: &str) {
        let Some(section) = self.section_mut(name) else { return };
        section.data = encode_utf16(text, false);
        section.data.extend([0, 0]);
    }

    /// -1 when the design has no parts.
    pub fn assemble_version(&self) -> i32 {
        self.section(ASSEMBLE).map_or(-1, |section| section.version)
    }

    /// The values of all slots as they are stored.
    pub fn slots(&self) -> Vec<i32> {
        let data = self.section(ASSEMBLE).map_or(&[][..], |section| &section.data);
        data.as_chunks().0.iter().map(|value| i32::from_le_bytes(*value)).collect()
    }

    pub fn set_slot(&mut self, index: usize, stored: i32) {
        let section = self.section_mut(ASSEMBLE);
        if let Some(value) = section.and_then(|section| section.data.as_chunks_mut().0.get_mut(index)) {
            *value = stored.to_le_bytes();
        }
    }

    /// The colours of each record: the main ones first. Empty when the design has no paint, or not all of it.
    pub fn colors(&self) -> Vec<[Color; COLORS]> {
        let Some(section) = self.section(COLORING) else { return Vec::new() };
        let (records, _) = section.data.as_chunks::<RECORD_SIZE>();
        let records = records.get(..RECORDS).unwrap_or_default();
        records
            .iter()
            .map(|record| COLOR_OFFSETS.map(|at| [record[at], record[at + 1], record[at + 2], record[at + 3]]))
            .collect()
    }

    fn records_mut(&mut self) -> Option<&mut [[u8; RECORD_SIZE]]> {
        self.section_mut(COLORING)?.data.as_chunks_mut().0.get_mut(..RECORDS)
    }

    pub fn set_color(&mut self, record: usize, color: usize, value: Color) {
        let record = self.records_mut().and_then(|records| records.get_mut(record));
        if let (Some(record), Some(at)) = (record, COLOR_OFFSETS.get(color)) {
            record[*at..at + 4].copy_from_slice(&value);
        }
    }

    /// Copies a record over all others, also what is in it beside the colours.
    pub fn copy_record_to_all(&mut self, record: usize) {
        let Some(records) = self.records_mut() else { return };
        if let Some(copied) = records.get(record).copied() {
            records.fill(copied);
        }
    }
}

/// Where the colours are in a record.
const COLOR_OFFSETS: [usize; COLORS] = [8, 12, 16, 20, 24, 28, 48, 52, 56, 60];

/// A slot of the `Assemble` section whose use is known.
#[derive(Debug, PartialEq, Eq)]
pub struct Slot {
    pub index: usize,
    /// The key of its name.
    pub key: &'static str,
    /// The param with the parts that go into it.
    pub param: &'static str,
    /// In the upper 4 bits of what is stored.
    kind: i32,
    /// The field of `CharaInitParam` with the same part.
    pub field: &'static str,
}

impl Slot {
    /// In the order they are shown. Of the others, 7 and 14 are always empty in the game's designs, and 12 and 13 have the
    /// rows of the BackRail Weapon Loader (299300 and 299100).
    pub const KNOWN: [Self; 12] = [
        Self::new(9, "PARAM_AcAssembly_Slot_RightArm", "EquipParamWeapon", 0, "equip_Wep_Right"),
        Self::new(8, "PARAM_AcAssembly_Slot_LeftArm", "EquipParamWeapon", 0, "equip_Wep_Left"),
        Self::new(11, "PARAM_AcAssembly_Slot_RightBack", "EquipParamWeapon", 0, "equip_Bolt"),
        Self::new(10, "PARAM_AcAssembly_Slot_LeftBack", "EquipParamWeapon", 0, "equip_Arrow"),
        Self::new(0, "PARAM_AcAssembly_Slot_Head", "EquipParamProtector", 1, "equip_Helm"),
        Self::new(1, "PARAM_AcAssembly_Slot_Core", "EquipParamProtector", 1, "equip_Armer"),
        Self::new(2, "PARAM_AcAssembly_Slot_Arms", "EquipParamProtector", 1, "equip_Gaunt"),
        Self::new(3, "PARAM_AcAssembly_Slot_Legs", "EquipParamProtector", 1, "equip_Leg"),
        Self::new(4, "PARAM_AcAssembly_Slot_Booster", "EquipParamBooster", 6, "equip_Booster_Main"),
        Self::new(6, "PARAM_AcAssembly_Slot_Fcs", "EquipParamFcs", 7, "equip_Fcs"),
        Self::new(5, "PARAM_AcAssembly_Slot_Generator", "EquipParamGenerator", 5, "equip_Generator"),
        Self::new(15, "PARAM_AcAssembly_Slot_Expansion", "EquipParamWeapon", 0, "equip_AssaultDrive"),
    ];

    /// The greatest ID there is room for.
    pub const MAX_ID: i32 = 0x0FFF_FFFF;

    const fn new(index: usize, key: &'static str, param: &'static str, kind: i32, field: &'static str) -> Self {
        Self { index, key, param, kind, field }
    }

    pub fn known(index: usize) -> Option<&'static Self> {
        Self::KNOWN.iter().find(|slot| slot.index == index)
    }

    /// The ID of the part, or -1 for none. What isn't of the slot's kind is given as it is stored.
    pub fn id(&self, stored: i32) -> i32 {
        let is_of_kind = self.kind != 0 && stored != -1 && stored >> 28 == self.kind;
        if is_of_kind {
            stored & Self::MAX_ID
        } else {
            stored
        }
    }

    /// What to store for a part. A negative ID empties the slot; `None` for one that is too great.
    pub fn stored(&self, id: i32) -> Option<i32> {
        match id {
            ..0 => Some(-1),
            0..=Self::MAX_ID => Some(self.kind << 28 | id),
            _ => None,
        }
    }
}
