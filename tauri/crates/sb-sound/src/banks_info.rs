use crate::data::Data;
use indexmap::IndexMap;
use sb_io::{Error, Result};
use serde::Serialize;
use std::collections::HashSet;

/// FromSoftware's list of which Wwise bank has which events (ER, NR, AC6, DB_NT), so that a sound can be found without
/// opening every bank. File: soundbanksinfo.mobnkinfo
///
/// It starts with "SBI\0", u32 version, u32 header size (0x18), u32 0, u32 section count and u32 0. A section, one for each
/// language, is a 16-byte key, i64 bank count and i64 offset, a bank u32 ID, i32 event count and i64 offset, and an event
/// u32 ID and u32 flag (1 for most that loop).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SoundBanksInfo {
    /// The IDs of the banks an event is in, by the event's ID. Most are in one.
    pub event_banks: IndexMap<u32, Vec<u32>>,
    pub section_count: i32,
    pub bank_count: usize,
    pub event_count: usize,
}

const HEADER_SIZE: i64 = 0x18;
const SECTION_SIZE: i64 = 0x20;
const BANK_SIZE: i64 = 16;
const EVENT_SIZE: i64 = 8;

/// How many sections may share the same lists before it is taken for a damaged file.
const MAX_SHARED: i64 = 16;

impl SoundBanksInfo {
    pub fn read(data: &[u8]) -> Result<Self> {
        let d = Data(data);
        if d.len() < HEADER_SIZE || !d.is_at(0, "SBI") {
            return Err(Error::invalid_data("Not a soundbanksinfo (SBI) file"));
        }

        let mut info = Self { section_count: d.i32(0x10)?, ..Self::default() };
        let mut left = d.len() * MAX_SHARED;
        // C# uses only the lower half of the offsets
        let mut table = |offset: i64, count: i64, size: i64| {
            let offset = i64::from(offset as i32);
            let bytes = count.max(0).checked_mul(size).filter(|&bytes| bytes <= left);
            left -= bytes.ok_or_else(|| Error::invalid_data(format!("{count} entries at 0x{offset:X} don't fit")))?;
            Ok::<_, Error>((0..count).map(move |i| offset + i * size))
        };
        let mut seen = HashSet::new();
        // Sections can have the same banks, but banks with the same events take up memory
        let mut budget = d.budget();
        for section in (0..i64::from(info.section_count)).map(|i| HEADER_SIZE + i * SECTION_SIZE) {
            for bank in table(d.i64(section + 0x18)?, d.i64(section + 0x10)?, BANK_SIZE)? {
                let bank_id = d.u32(bank)?;
                info.bank_count += 1;
                for event in table(d.i64(bank + 8)?, d.i32(bank + 4)?.into(), EVENT_SIZE)? {
                    let event_id = d.u32(event)?;
                    if seen.insert((event_id, bank_id)) {
                        budget.take(EVENT_SIZE, event)?;
                        info.event_banks.entry(event_id).or_default().push(bank_id);
                        // There can't be more events than places for them. More come from lists that overlap in part
                        if info.event_banks.len() as i64 * EVENT_SIZE > d.len() {
                            return Err(Error::invalid_data("The events overlap."));
                        }
                    }
                    info.event_count += 1;
                }
            }
        }
        Ok(info)
    }
}
