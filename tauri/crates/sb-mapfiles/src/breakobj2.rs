use crate::util::{count, len32};
use sb_io::{Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// The break data of the breakable objects of a DS2 map. Unlike [`BreakObj`](crate::BreakObj), it only lists objects that
/// have break data. Extension: .breakobj
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreakObj2 {
    pub entries: Vec<Entry>,
}

/// The break data of an object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The ObjectInstanceID of the MSB part, which is the ID of its MapObjectInstanceParam row.
    pub object_instance_id: u32,
    /// Unknown; 0 in DS2, and a hash-like value in SotFS that repeats across maps.
    pub unk04: i32,
    /// Unknown; usually 1, 0 for some models with only one or two pieces, and 2 for a few. The same for every instance
    /// of a model.
    pub unk08: i32,
    /// One record per piece of the model, like those of [`BreakPieces`](crate::BreakPieces).
    pub pieces: Vec<u64>,
}

impl Default for Entry {
    fn default() -> Self {
        Self { object_instance_id: 0, unk04: 0, unk08: 1, pieces: Vec::new() }
    }
}

impl SoulsFile for BreakObj2 {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 0xC && br.get_ascii_len(0, 4)? == "OBJB" && br.get_i32(4)? == 1)
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["OBJB"])?;
        br.assert_i32(&[1])?;
        let entries = (0..count(br.read_i32()?)?)
            .map(|_| {
                let object_instance_id = br.read_u32()?;
                let unk04 = br.read_i32()?;
                let unk08 = br.read_i32()?;
                let piece_count = count(br.read_i32()?)?;
                Ok(Entry { object_instance_id, unk04, unk08, pieces: br.read_u64s(piece_count)? })
            })
            .collect::<Result<_>>()?;
        Ok(Self { entries })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        bw.write_ascii("OBJB", false);
        bw.write_i32s(&[1, len32(&self.entries)?]);
        for entry in &self.entries {
            bw.write_u32(entry.object_instance_id);
            bw.write_i32s(&[entry.unk04, entry.unk08, len32(&entry.pieces)?]);
            bw.write_u64s(&entry.pieces);
        }
        Ok(())
    }
}
