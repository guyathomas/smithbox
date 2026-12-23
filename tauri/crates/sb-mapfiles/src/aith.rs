use sb_io::{Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

const ENTRY_SIZE: i64 = 0x10;

/// The worker slots that run the AI of each character of an AC6 mission, for three slot counts (5, 6 and 12). The game
/// can write these files itself, so its own are probably recorded or generated. There is no header. Extension: .aith
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Aith {
    /// The characters of the mission's map by ascending index, then those of its placement map
    /// (MissionParam.placementMapUid).
    pub entries: Vec<Entry>,
}

/// The worker slots of one AI character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The character: `index` in bits 0-19, `block_index` in bits 20-27, `type` in bits 28-31.
    pub selector: u32,
    /// The parts of the character's map ID mAA_BB_CC_DD, stored last part first.
    pub map_dd: u8,
    pub map_cc: u8,
    pub map_bb: u8,
    pub map_aa: u8,
    /// The character's slot out of 5 (0-4).
    pub slot5: u8,
    /// The character's slot out of 6 (0-5).
    pub slot6: u8,
    /// The character's slot out of 12 (0-11).
    pub slot12: u8,
    /// Unknown; always 0, like the three after it.
    pub unk0b: u8,
    pub unk0c: u8,
    pub unk0d: u8,
    pub unk0e: u8,
    /// Unknown; always 100. Possibly a weight or percentage.
    pub unk0f: u8,
}

impl Default for Entry {
    /// An entry with the values that never change in the game's files.
    fn default() -> Self {
        Self {
            selector: 1 << 28,
            map_dd: 0,
            map_cc: 0,
            map_bb: 0,
            map_aa: 0,
            slot5: 0,
            slot6: 0,
            slot12: 0,
            unk0b: 0,
            unk0c: 0,
            unk0d: 0,
            unk0e: 0,
            unk0f: 100,
        }
    }
}

impl SoulsFile for Aith {
    /// With no magic this only checks the shape, so use it together with the extension.
    fn matches(br: &mut Reader) -> Result<bool> {
        if br.length() == 0 || br.length() % ENTRY_SIZE != 0 {
            return Ok(false);
        }
        Ok(br.data().iter().skip(0xF).step_by(ENTRY_SIZE as usize).all(|&b| b == 100))
    }

    /// Bytes after the last whole entry are dropped.
    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        let entries = (0..br.length() / ENTRY_SIZE).map(|_| Entry::read(br)).collect::<Result<_>>()?;
        Ok(Self { entries })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        for entry in &self.entries {
            bw.write_u32(entry.selector);
            bw.write_bytes(&[entry.map_dd, entry.map_cc, entry.map_bb, entry.map_aa]);
            bw.write_bytes(&[entry.slot5, entry.slot6, entry.slot12]);
            bw.write_bytes(&[entry.unk0b, entry.unk0c, entry.unk0d, entry.unk0e, entry.unk0f]);
        }
        Ok(())
    }
}

impl Entry {
    /// The character's index in its map. Below the map's MSB Enemy count it is that Enemy part; above it, it is probably
    /// a character spawned at runtime.
    pub fn index(&self) -> u32 {
        self.selector & 0xFFFFF
    }

    /// Only the lowest 20 bits are stored.
    pub fn set_index(&mut self, index: u32) {
        self.selector = (self.selector & 0xFFF00000) | (index & 0xFFFFF);
    }

    /// The map's slot in the game's map list: the same for every row of a map.
    pub fn block_index(&self) -> u8 {
        (self.selector >> 20) as u8
    }

    pub fn set_block_index(&mut self, block_index: u8) {
        self.selector = (self.selector & 0xF00FFFFF) | (u32::from(block_index) << 20);
    }

    /// The kind of selector. Always 1 in the game's files; probably "map character".
    pub fn r#type(&self) -> u8 {
        (self.selector >> 28) as u8
    }

    /// Only the lowest 4 bits are stored.
    pub fn set_type(&mut self, r#type: u8) {
        self.selector = (self.selector & 0x0FFFFFFF) | (u32::from(r#type) << 28);
    }

    /// The character's map as mAA_BB_CC_DD.
    pub fn map_name(&self) -> String {
        format!("m{:02}_{:02}_{:02}_{:02}", self.map_aa, self.map_bb, self.map_cc, self.map_dd)
    }

    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self {
            selector: br.read_u32()?,
            map_dd: br.read_u8()?,
            map_cc: br.read_u8()?,
            map_bb: br.read_u8()?,
            map_aa: br.read_u8()?,
            slot5: br.read_u8()?,
            slot6: br.read_u8()?,
            slot12: br.read_u8()?,
            unk0b: br.read_u8()?,
            unk0c: br.read_u8()?,
            unk0d: br.read_u8()?,
            unk0e: br.read_u8()?,
            unk0f: br.read_u8()?,
        })
    }
}
