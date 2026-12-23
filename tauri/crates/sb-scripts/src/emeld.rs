//! EMELD: a companion file to EMEVD that names its events.

use crate::emevd::Game;
use crate::util::{count, has_magic, stored_count};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Emeld {
    pub format: Game,
    pub events: Vec<Event>,
}

/// The name of the event with an ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub id: i64,
    pub name: String,
}

impl Default for Emeld {
    fn default() -> Self {
        Self::new(Game::DarkSouls1)
    }
}

impl Emeld {
    pub fn new(format: Game) -> Self {
        Self { format, events: Vec::new() }
    }
}

impl SoulsFile for Emeld {
    fn matches(br: &mut Reader) -> Result<bool> {
        has_magic(br, &["ELD\0"])
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.assert_ascii(&["ELD\0"])?;
        let big_endian = br.read_bool()?;
        let is_64_bit = br.assert_i8(&[0, -1])? == -1;
        // The Duskbloods has 1 here, with version 0x66 / 0xCD; the layout after the header is Bloodborne's. As in
        // SoulsFormats this isn't kept, so such a file is written with Bloodborne's version.
        let revision = br.assert_u8(&[0, 1])?;
        br.assert_u8(&[0])?;
        br.big_endian = big_endian;
        br.varint_long = is_64_bit;

        br.assert_i16(&[if revision == 1 { 0x66 } else { 0x65 }])?;
        br.assert_i16(&[if revision == 1 { 0xCD } else { 0xCC }])?;
        br.read_i32()?; // File size

        let format = match (big_endian, is_64_bit) {
            (false, false) => Game::DarkSouls1,
            (true, false) => Game::DarkSouls1BE,
            (false, true) => Game::Bloodborne,
            (true, true) => return Err(Error::unsupported("Unknown EMELD format: big-endian and 64-bit")),
        };

        let event_count = count(br.read_varint()?)?;
        let events_offset = br.read_varint()?;
        br.assert_varint(&[0])?; // Unused count 2
        br.read_varint()?; // Unused offset 2
        br.assert_varint(&[0])?; // Unused count 3
        br.read_varint()?; // Unused offset 3
        br.read_varint()?; // Strings length
        let strings_offset = br.read_varint()?;
        if !is_64_bit {
            br.assert_i32(&[0])?;
            br.assert_i32(&[0])?;
        }

        br.set_position(events_offset);
        let mut events = Vec::new();
        for _ in 0..event_count {
            let id = br.read_varint()?;
            let name_offset = br.read_varint()?;
            if !is_64_bit {
                br.assert_i32(&[0])?;
            }
            let name = br.get_utf16(strings_offset.saturating_add(name_offset))?;
            events.push(Event { id, name });
        }
        Ok(Self { format, events })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let big_endian = self.format == Game::DarkSouls1BE;
        let is_64_bit = self.format >= Game::Bloodborne;

        bw.write_ascii("ELD\0", false);
        bw.write_bool(big_endian);
        bw.write_i8(if is_64_bit { -1 } else { 0 });
        bw.write_u8(0);
        bw.write_u8(0);
        bw.big_endian = big_endian;
        bw.varint_long = is_64_bit;

        bw.write_i16(0x65);
        bw.write_i16(0xCC);
        bw.reserve_i32("FileSize")?;

        bw.write_varint(stored_count(self.events.len())?.into());
        bw.reserve_varint("EventsOffset")?;
        bw.write_varint(0);
        bw.reserve_varint("Offset2")?;
        bw.write_varint(0);
        bw.reserve_varint("Offset3")?;
        bw.reserve_varint("StringsLength")?;
        bw.reserve_varint("StringsOffset")?;
        if !is_64_bit {
            bw.write_i32(0);
            bw.write_i32(0);
        }

        bw.fill_varint("EventsOffset", bw.position())?;
        for (i, event) in self.events.iter().enumerate() {
            bw.write_varint(event.id);
            bw.reserve_varint(format!("Event{i}NameOffset"))?;
            if !is_64_bit {
                bw.write_i32(0);
            }
        }

        bw.fill_varint("Offset2", bw.position())?;
        bw.fill_varint("Offset3", bw.position())?;

        let strings_offset = bw.position();
        bw.fill_varint("StringsOffset", strings_offset)?;
        for (i, event) in self.events.iter().enumerate() {
            bw.fill_varint(format!("Event{i}NameOffset"), bw.position() - strings_offset)?;
            bw.write_utf16(&event.name, true);
        }
        bw.pad_relative(strings_offset, 0x10)?;
        bw.fill_varint("StringsLength", bw.position() - strings_offset)?;

        bw.fill_i32("FileSize", bw.position() as i32)
    }
}
