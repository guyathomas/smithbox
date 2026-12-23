use crate::util::{count, len32, to_i32};
use sb_io::{Error, Reader, Result, SoulsFile, Vector2, Writer};
use serde::{Deserialize, Serialize};

/// A lightmap atlasing config file introduced in DS2. Extension: .btab
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Btab {
    /// True for PS3/X360, false otherwise.
    pub big_endian: bool,
    /// Whether the file uses the 64-bit format; true for DS3/BB, false for DS2.
    pub long_format: bool,
    pub entries: Vec<BtabEntry>,
}

/// Configures lightmap atlasing for a certain part and material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BtabEntry {
    /// The name of the target part defined in an MSB file.
    pub part_name: String,
    /// The name of the target material in the part's FLVER model.
    pub material_name: String,
    /// The ID of the atlas texture to use.
    pub atlas_id: i32,
    /// Offsets the lightmap UVs.
    pub uv_offset: Vector2,
    /// Scales the lightmap UVs.
    pub uv_scale: Vector2,
}

impl Default for BtabEntry {
    fn default() -> Self {
        Self {
            part_name: String::new(),
            material_name: String::new(),
            atlas_id: 0,
            uv_offset: Vector2::default(),
            uv_scale: Vector2::new(1.0, 1.0),
        }
    }
}

impl SoulsFile for Btab {
    /// Nothing in the file identifies it.
    fn matches(_br: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("BTAB files can only be told by their extension"))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = br.get_bool(0x10)?;
        br.assert_i32(&[1])?;
        br.assert_i32(&[0])?;
        let entry_count = count(br.read_i32()?)?;
        let strings_length = br.read_i32()?;
        let big_endian = br.read_bool()?;
        for _ in 0..3 {
            br.assert_u8(&[0])?;
        }
        let long_format = br.assert_i32(&[0x1C, 0x28])? == 0x28; // Entry size
        br.varint_long = long_format;
        br.assert_pattern(0x24, 0)?;

        let strings_start = br.position();
        br.skip(strings_length.into());
        let entries = (0..entry_count).map(|_| BtabEntry::read(br, strings_start)).collect::<Result<_>>()?;
        Ok(Self { big_endian, long_format, entries })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        bw.varint_long = self.long_format;
        bw.write_i32(1);
        bw.write_i32(0);
        bw.write_i32(len32(&self.entries)?);
        bw.reserve_i32("StringsLength")?;
        bw.write_bytes(&[self.big_endian.into(), 0, 0, 0]);
        bw.write_i32(if self.long_format { 0x28 } else { 0x1C });
        bw.write_pattern(0x24, 0);

        let strings_start = bw.position();
        let write_name = |bw: &mut Writer, name: &str| -> Result<i64> {
            let offset = bw.position() - strings_start;
            bw.write_utf16(name, true);
            // This padding isn't consistent in the games' files
            bw.pad_relative(strings_start, 8)?;
            Ok(offset)
        };
        let offsets: Vec<(i64, i64)> = self
            .entries
            .iter()
            .map(|entry| Ok((write_name(bw, &entry.part_name)?, write_name(bw, &entry.material_name)?)))
            .collect::<Result<_>>()?;

        let strings_length = to_i32(bw.position() - strings_start)?;
        bw.fill_i32("StringsLength", strings_length)?;
        for (entry, (part_name_offset, material_name_offset)) in self.entries.iter().zip(offsets) {
            bw.write_varint(part_name_offset);
            bw.write_varint(material_name_offset);
            bw.write_i32(entry.atlas_id);
            bw.write_vector2(entry.uv_offset);
            bw.write_vector2(entry.uv_scale);
            if self.long_format {
                bw.write_i32(0);
            }
        }
        Ok(())
    }
}

impl BtabEntry {
    fn read(br: &mut Reader, strings_start: i64) -> Result<Self> {
        let part_name_offset = br.read_varint()?;
        let material_name_offset = br.read_varint()?;
        let atlas_id = br.read_i32()?;
        let uv_offset = br.read_vector2()?;
        let uv_scale = br.read_vector2()?;
        if br.varint_long {
            br.assert_i32(&[0])?;
        }
        Ok(Self {
            part_name: br.get_utf16(strings_start.saturating_add(part_name_offset))?,
            material_name: br.get_utf16(strings_start.saturating_add(material_name_offset))?,
            atlas_id,
            uv_offset,
            uv_scale,
        })
    }
}
