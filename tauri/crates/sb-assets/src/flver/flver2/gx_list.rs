use super::Header;
use crate::util::{count, to_i32};
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};

/// A collection of items that set various material properties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GxList {
    pub items: Vec<GxItem>,
    /// Marks the end of the list; either `i32::MAX` or -1.
    pub terminator_id: i32,
    /// The length in bytes of the zeroes after the list.
    pub terminator_length: i32,
}

/// Rendering parameters used by materials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GxItem {
    /// In DS2, a number in text form; in other games, four characters.
    pub id: String,
    pub unk04: i32,
    /// The parameters themselves, whose layout depends on the ID.
    pub data: Vec<u8>,
}

impl Default for GxList {
    fn default() -> Self {
        Self { items: Vec::new(), terminator_id: i32::MAX, terminator_length: 0 }
    }
}

impl Default for GxItem {
    fn default() -> Self {
        Self { id: "0".into(), unk04: 100, data: Vec::new() }
    }
}

/// How much of the stored terminator length isn't zeroes. With 0x5 in the header it is the zeroes alone, otherwise it
/// includes the terminator itself.
fn terminator_size(header: &Header) -> i32 {
    if header.unk68 == 5 {
        0
    } else {
        0xC
    }
}

impl GxList {
    pub(super) fn read(br: &mut Reader, header: &Header) -> Result<Self> {
        // Old versions have no terminator
        let mut list = Self { terminator_id: 0, ..Self::default() };
        if header.version < 0x20010 {
            list.items.push(GxItem::read(br, header)?);
            return Ok(list);
        }
        while !matches!(br.get_i32(br.position())?, i32::MAX | -1) {
            list.items.push(GxItem::read(br, header)?);
        }
        list.terminator_id = br.read_i32()?;
        br.assert_i32(&[100])?;
        list.terminator_length = br.read_i32()?.saturating_sub(terminator_size(header));
        br.assert_pattern(count(list.terminator_length)?, 0)?;
        Ok(list)
    }

    pub(super) fn write(&self, bw: &mut Writer, header: &Header) -> Result<()> {
        if header.version < 0x20010 {
            let item = self.items.first();
            return item
                .ok_or_else(|| Error::invalid_operation("A GX list needs an item in this version"))?
                .write(bw, header);
        }
        for item in &self.items {
            item.write(bw, header)?;
        }
        bw.write_i32(self.terminator_id);
        bw.write_i32(100);
        bw.write_i32(self.terminator_length.saturating_add(terminator_size(header)));
        bw.write_pattern(count(self.terminator_length)?, 0);
        Ok(())
    }
}

impl GxItem {
    fn read(br: &mut Reader, header: &Header) -> Result<Self> {
        let id = if header.version <= 0x20010 { br.read_i32()?.to_string() } else { br.read_fix_str(4)? };
        let unk04 = br.read_i32()?;
        let length = count(br.read_i32()?.saturating_sub(0xC))?;
        Ok(Self { id, unk04, data: br.read_bytes(length)?.to_vec() })
    }

    fn write(&self, bw: &mut Writer, header: &Header) -> Result<()> {
        if header.version <= 0x20010 {
            let id = self.id.trim().parse::<i32>();
            bw.write_i32(
                id.map_err(|_| Error::invalid_operation("For Dark Souls 2, GX IDs must be convertible to int."))?,
            );
        } else {
            bw.write_fix_str(&self.id, 4, 0);
        }
        bw.write_i32(self.unk04);
        bw.write_i32(to_i32(self.data.len() as i64 + 0xC)?);
        bw.write_bytes(&self.data);
        Ok(())
    }
}
