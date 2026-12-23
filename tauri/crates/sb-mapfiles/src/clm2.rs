use crate::util::{assert_zeros, count, len32, Budget};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// A file beside a FLVER that probably has to do with cloth. Extension: .clm2
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clm2 {
    /// One for each mesh of the FLVER.
    pub meshes: Vec<Mesh>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mesh {
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub unk00: i16,
    pub unk02: i16,
}

impl SoulsFile for Clm2 {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 4 && br.get_ascii_len(0, 4)? == "CLM2")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.assert_ascii(&["CLM2"])?;
        br.assert_i32(&[0])?;
        br.assert_i16(&[1])?;
        br.assert_i16(&[1])?;
        assert_zeros(br, 2)?;
        let mesh_count = count(br.read_i32()?)?;
        br.assert_i32(&[0x28])?;
        assert_zeros(br, 2)?;
        br.assert_i32(&[0x28])?;

        let mut budget = Budget::new(br);
        let meshes = (0..mesh_count).map(|_| Mesh::read(br, &mut budget)).collect::<Result<_>>()?;
        Ok(Self { meshes })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.write_ascii("CLM2", false);
        bw.write_i32(0);
        bw.write_i16s(&[1, 1]);
        bw.write_i32s(&[0, 0, len32(&self.meshes)?, 0x28, 0, 0, 0x28]);

        for (i, mesh) in self.meshes.iter().enumerate() {
            bw.write_i32s(&[0, len32(&mesh.entries)?]);
            bw.reserve_u32(format!("EntriesOffset{i}"))?;
            bw.write_i32(0);
        }
        for (i, mesh) in self.meshes.iter().enumerate() {
            let offset = if mesh.entries.is_empty() { 0 } else { bw.position() };
            let offset =
                u32::try_from(offset).map_err(|_| Error::invalid_operation("The file is too large for the format"))?;
            bw.fill_u32(format!("EntriesOffset{i}"), offset)?;
            if !mesh.entries.is_empty() {
                for entry in &mesh.entries {
                    bw.write_i16s(&[entry.unk00, entry.unk02]);
                }
                bw.pad(8)?;
            }
        }
        Ok(())
    }
}

impl Mesh {
    fn read(br: &mut Reader, budget: &mut Budget) -> Result<Self> {
        br.assert_i32(&[0])?;
        // A negative count reads as none
        let entry_count = br.read_i32()?.max(0) as usize;
        let entries_offset = br.read_u32()?;
        br.assert_i32(&[0])?;
        budget.take_list(entry_count, 4)?;
        let entries = br.at(entries_offset.into(), |br| {
            (0..entry_count).map(|_| Ok(Entry { unk00: br.read_i16()?, unk02: br.read_i16()? })).collect::<Result<_>>()
        })?;
        Ok(Self { entries })
    }
}
