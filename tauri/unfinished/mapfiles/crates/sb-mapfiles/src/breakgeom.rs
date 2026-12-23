use crate::util::{count, len32, read_array, Budget};
use crate::BreakPieces;
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// The break data of the breakable assets of a map, in ER and NR. Each map has a lod0 file, and open world tiles also
/// have lod1 and lod2 files. Every asset is in exactly one of them, chosen by its model. Extension: .breakgeom
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreakGeom {
    /// Unknown; always 0x19071000.
    pub version: u32,
    /// The four parts of the map's ID mAA_BB_CC_DD. The first three are plain numbers, but the last is stored as if it
    /// were hexadecimal, so m60_45_36_10 has 0x10.
    pub map_id: [u8; 4],
    /// Ordered by model ID and then instance number.
    pub entries: Vec<Entry>,
}

/// The break data of an asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The instance number of the asset part, as in AEGxxx_yyy_[instance_id]. Only the lowest 17 bits are stored.
    pub instance_id: i32,
    /// Unknown; stored in the 15 bits below the instance number, and always 1.
    pub unk00: i16,
    /// An asset model AEGxxx_yyy has `BreakGeom::ASSET_MODEL_ID_BASE` + xxx * 1000 + yyy.
    pub model_id: i32,
    pub pieces: BreakPieces,
}

impl Default for BreakGeom {
    fn default() -> Self {
        Self { version: 0x19071000, map_id: [0; 4], entries: Vec::new() }
    }
}

impl Default for Entry {
    fn default() -> Self {
        Self { instance_id: 0, unk00: 1, model_id: 0, pieces: BreakPieces::default() }
    }
}

impl BreakGeom {
    pub const ASSET_MODEL_ID_BASE: i32 = 10000000;

    /// Sets the map ID from a map name such as m60_45_36_10.
    pub fn set_map_id(&mut self, map_name: &str) -> Result<()> {
        self.map_id = parse_map_id(map_name).ok_or_else(|| {
            Error::invalid_data(format!("\"{map_name}\" is not a map name of the form mAA_BB_CC_DD."))
        })?;
        Ok(())
    }
}

fn parse_map_id(map_name: &str) -> Option<[u8; 4]> {
    let mut parts = map_name.trim_start_matches('m').split('_');
    let mut part = |radix| {
        let digits = parts.next().filter(|part| part.chars().all(|c| c.is_ascii_hexdigit()))?;
        u8::from_str_radix(digits, radix).ok()
    };
    let map_id = [part(10)?, part(10)?, part(10)?, part(16)?];
    parts.next().is_none().then_some(map_id)
}

impl SoulsFile for BreakGeom {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 0x10 && br.get_ascii_len(0, 4)? == "BOEG")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["BOEG"])?;
        let version = br.read_u32()?;
        let entry_count = count(br.read_i32()?)?;
        let mut map_id: [u8; 4] = read_array(br)?;
        map_id.reverse();

        let mut budget = Budget::new(br);
        let entries = (0..entry_count)
            .map(|_| {
                let packed = br.read_u32()?;
                let model_id = br.read_i32()?;
                let pieces_offset = br.read_i64()?;
                let pieces = br.at(pieces_offset, BreakPieces::read)?;
                budget.take(pieces.size())?;
                Ok(Entry { instance_id: (packed >> 15) as i32, unk00: (packed & 0x7FFF) as i16, model_id, pieces })
            })
            .collect::<Result<_>>()?;
        Ok(Self { version, map_id, entries })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let [aa, bb, cc, dd] = self.map_id;
        bw.big_endian = false;
        bw.write_ascii("BOEG", false);
        bw.write_u32(self.version);
        bw.write_i32(len32(&self.entries)?);
        bw.write_bytes(&[dd, cc, bb, aa]);

        for (i, entry) in self.entries.iter().enumerate() {
            bw.write_u32((entry.instance_id as u32) << 15 | (entry.unk00 as u32 & 0x7FFF));
            bw.write_i32(entry.model_id);
            bw.reserve_i64(format!("PiecesOffset{i}"))?;
        }
        for (i, entry) in self.entries.iter().enumerate() {
            let position = bw.position();
            bw.fill_i64(format!("PiecesOffset{i}"), position)?;
            entry.pieces.write(bw)?;
        }
        Ok(())
    }
}
