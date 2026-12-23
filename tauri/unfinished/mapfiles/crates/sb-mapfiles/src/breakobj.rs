use crate::util::{count, len32};
use crate::BreakPieces;
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// Far more than any map has. An object without break data is a single bit in the file but not in memory.
const MAX_OBJECTS: usize = 1 << 20;

/// The break data of the breakable objects of a map, in DeS, DS1, BB and DS3. DS2 has [`BreakObj2`](crate::BreakObj2)
/// instead. Extension: .breakobj
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreakObj {
    /// Whether the object count and the break data are big-endian (DeS). A BB file without objects reads as true, which
    /// makes no difference to it.
    pub big_endian: bool,
    /// Whether the magic and version are big-endian (DeS and BB). BB writes the rest of the file little-endian.
    pub big_endian_header: bool,
    /// Looks like a date followed by a revision.
    pub version: u32,
    /// One for each Object part of the MSB with the same name, in MSB order: its break data, if its model is breakable.
    pub objects: Vec<Option<BreakPieces>>,
}

impl BreakObj {
    /// The version of DeS, DS1 and DS3 files.
    pub const VERSION_DES: u32 = 0x08051701;
    /// The version of BB files.
    pub const VERSION_BB: u32 = 0x14082501;
}

impl Default for BreakObj {
    /// The layout of DS1 and DS3.
    fn default() -> Self {
        Self { big_endian: false, big_endian_header: false, version: Self::VERSION_DES, objects: Vec::new() }
    }
}

impl SoulsFile for BreakObj {
    fn matches(br: &mut Reader) -> Result<bool> {
        if br.length() < 0xC {
            return Ok(false);
        }
        let magic = br.get_ascii_len(0, 4)?;
        Ok(magic == "BJBO" || magic == "OBJB" && br.get_i32(4)? != 1)
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        let big_endian_header = br.get_ascii_len(0, 4)? == "OBJB";
        br.big_endian = big_endian_header;
        br.assert_ascii(&[if big_endian_header { "OBJB" } else { "BJBO" }])?;
        let version = br.read_u32()?;
        // The BB chalice dungeon map (m29_00_00_00) uses a third layout with no object mask
        if version != Self::VERSION_DES && version != Self::VERSION_BB {
            return Err(Error::unsupported(format!("BREAKOBJ version 0x{version:08X} is not supported.")));
        }

        // BB has a big-endian header over a little-endian body, so a big-endian count must also fit the file
        let big_endian = big_endian_header && {
            let count = i64::from(br.get_i32(8)?);
            count >= 0 && 0xC + (count + 7) / 8 <= br.length()
        };
        br.big_endian = big_endian;

        let object_count = count(br.read_i32()?)?;
        let mask = br.read_bytes(object_count.div_ceil(8))?;
        if object_count > MAX_OBJECTS {
            return Err(Error::invalid_data(format!("BREAKOBJ has too many objects: {object_count}")));
        }
        let objects = (0..object_count)
            .map(|i| if mask[i / 8] >> (i % 8) & 1 != 0 { BreakPieces::read(br).map(Some) } else { Ok(None) })
            .collect::<Result<_>>()?;
        if br.position() != br.length() {
            return Err(Error::invalid_data(format!(
                "BREAKOBJ has 0x{:X} bytes after its last object.",
                br.length() - br.position()
            )));
        }
        Ok(Self { big_endian, big_endian_header, version, objects })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian_header;
        bw.write_ascii(if self.big_endian_header { "OBJB" } else { "BJBO" }, false);
        bw.write_u32(self.version);

        bw.big_endian = self.big_endian;
        bw.write_i32(len32(&self.objects)?);

        // The mask is a bit per object from the low bit of each byte, whatever the byte order
        let mut mask = vec![0; self.objects.len().div_ceil(8)];
        for (i, _) in self.objects.iter().enumerate().filter(|(_, object)| object.is_some()) {
            mask[i / 8] |= 1 << (i % 8);
        }
        bw.write_bytes(&mask);
        self.objects.iter().flatten().try_for_each(|pieces| pieces.write(bw))
    }
}
