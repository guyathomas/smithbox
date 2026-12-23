//! FMG: a list of texts by ID, used throughout the series.

use crate::util::{count, stored_count};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// The game an FMG is for, and thus the format it is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FmgVersion {
    DemonsSouls = 0,
    /// Dark Souls 1 and Dark Souls 2.
    DarkSouls1 = 1,
    /// Bloodborne, Dark Souls 3 and later.
    DarkSouls3 = 2,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fmg {
    pub entries: Vec<Entry>,
    pub version: FmgVersion,
    pub big_endian: bool,
    /// Texts are stored as UTF-16 if set, otherwise as Shift JIS.
    pub unicode: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: i32,
    /// None for an ID that is in the file but has no text, which is not the same as an empty one.
    pub text: Option<String>,
}

impl Default for Fmg {
    fn default() -> Self {
        Self::new(FmgVersion::DarkSouls1)
    }
}

impl Fmg {
    pub fn new(version: FmgVersion) -> Self {
        Self { entries: Vec::new(), version, big_endian: version == FmgVersion::DemonsSouls, unicode: true }
    }

    /// The text of the first entry with the ID, if it has one.
    pub fn text(&self, id: i32) -> Option<&str> {
        self.entries.iter().find(|e| e.id == id)?.text.as_deref()
    }

    /// Sets the text of the first entry with the ID, adding an entry if there is none.
    pub fn set_text(&mut self, id: i32, text: Option<String>) {
        match self.entries.iter_mut().find(|e| e.id == id) {
            Some(entry) => entry.text = text,
            None => self.entries.push(Entry { id, text }),
        }
    }
}

impl SoulsFile for Fmg {
    fn matches(_br: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("FMG files have no signature to recognise them by."))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.assert_u8(&[0])?;
        let big_endian = br.read_bool()?;
        let version = match br.read_u8()? {
            0 => FmgVersion::DemonsSouls,
            1 => FmgVersion::DarkSouls1,
            2 => FmgVersion::DarkSouls3,
            v => return Err(Error::invalid_data(format!("Unknown FMG version: 0x{v:X}"))),
        };
        br.assert_u8(&[0])?;

        br.big_endian = big_endian;
        let wide = version == FmgVersion::DarkSouls3;
        br.varint_long = wide;

        br.read_i32()?; // File size
        let unicode = br.read_bool()?;
        br.assert_u8(&[if version == FmgVersion::DemonsSouls { 0xFF } else { 0 }])?;
        br.assert_u8(&[0])?;
        br.assert_u8(&[0])?;
        let group_count = count(br.read_i32()?)?;
        br.read_i32()?; // String count

        if wide {
            br.assert_i32(&[0xFF])?;
        }
        let string_offsets_offset = br.read_varint()?;
        br.assert_varint(&[0])?;

        let mut entries = Vec::new();
        for _ in 0..group_count {
            let offset_index = i64::from(br.read_i32()?);
            let first_id = i64::from(br.read_i32()?);
            let last_id = i64::from(br.read_i32()?);
            if wide {
                br.assert_i32(&[0])?;
            }

            let offsets = string_offsets_offset.saturating_add(offset_index * br.varint_size());
            if i32::try_from(last_id - first_id + 1).is_err() {
                return Err(Error::invalid_data(format!("Invalid ID range: {first_id} to {last_id}")));
            }
            br.at(offsets, |br| {
                for id in first_id..=last_id {
                    let string_offset = br.read_varint()?;
                    let text = match string_offset {
                        i64::MIN..=0 => None,
                        _ if unicode => Some(br.get_utf16(string_offset)?),
                        _ => Some(br.get_shift_jis(string_offset)?),
                    };
                    entries.push(Entry { id: id as i32, text });
                }
                Ok(())
            })?;
        }

        Ok(Self { entries, version, big_endian, unicode })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        let wide = self.version == FmgVersion::DarkSouls3;
        bw.varint_long = wide;

        bw.write_u8(0);
        bw.write_bool(self.big_endian);
        bw.write_u8(self.version as u8);
        bw.write_u8(0);

        bw.reserve_i32("FileSize")?;
        bw.write_bool(self.unicode);
        bw.write_u8(if self.version == FmgVersion::DemonsSouls { 0xFF } else { 0 });
        bw.write_u8(0);
        bw.write_u8(0);
        bw.reserve_i32("GroupCount")?;
        bw.write_i32(stored_count(self.entries.len())?);

        if wide {
            bw.write_i32(0xFF);
        }
        bw.reserve_varint("StringOffsets")?;
        bw.write_varint(0);

        // Groups are runs of consecutive IDs, which needs the entries in order. Entries that share an ID keep theirs:
        // the first one is the one looked up. (SoulsFormats sorts with List.Sort, which can swap them.)
        let mut entries: Vec<&Entry> = self.entries.iter().collect();
        entries.sort_by_key(|e| e.id);

        let mut group_count = 0;
        let mut i = 0;
        while i < entries.len() {
            bw.write_i32(i as i32);
            bw.write_i32(entries[i].id);
            while i < entries.len() - 1 && entries[i].id.checked_add(1) == Some(entries[i + 1].id) {
                i += 1;
            }
            bw.write_i32(entries[i].id);
            if wide {
                bw.write_i32(0);
            }
            group_count += 1;
            i += 1;
        }
        bw.fill_i32("GroupCount", group_count)?;

        bw.fill_varint("StringOffsets", bw.position())?;
        for i in 0..entries.len() {
            bw.reserve_varint(format!("StringOffset{i}"))?;
        }

        for (i, entry) in entries.iter().enumerate() {
            let Some(text) = &entry.text else {
                bw.fill_varint(format!("StringOffset{i}"), 0)?;
                continue;
            };
            bw.fill_varint(format!("StringOffset{i}"), bw.position())?;
            if self.unicode {
                bw.write_utf16(text, true);
            } else {
                bw.write_shift_jis(text, true);
            }
        }

        bw.fill_i32("FileSize", bw.position() as i32)
    }
}
