use sb_io::{Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// The points where invaders appear in an open world tile of ER. Extension: .aip, in
/// autoinvadepoint.aipbnd
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Aip {
    /// Unknown if used.
    pub version: u32,
    /// The map the points are in.
    pub block_id: BlockId,
    pub points: Vec<AutoInvadePoint>,
}

/// The four parts of a map ID, stored last part first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockId {
    pub index: u8,
    pub region: u8,
    pub block: u8,
    pub area: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct AutoInvadePoint {
    pub position: Vector3,
    pub rotation_y: f32,
}

impl SoulsFile for Aip {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 4 && br.get_ascii_len(0, 4)? == "FPIA")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.assert_ascii(&["FPIA"])?;
        let version = br.read_u32()?;
        let block_id =
            BlockId { index: br.read_u8()?, region: br.read_u8()?, block: br.read_u8()?, area: br.read_u8()? };
        let count = br.read_u32()?;
        let points = (0..count)
            .map(|_| Ok(AutoInvadePoint { position: br.read_vector3()?, rotation_y: br.read_f32()? }))
            .collect::<Result<_>>()?;
        Ok(Self { version, block_id, points })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.write_ascii("FPIA", false);
        bw.write_u32(self.version);
        bw.write_bytes(&[self.block_id.index, self.block_id.region, self.block_id.block, self.block_id.area]);
        bw.write_i32(crate::util::len32(&self.points)?);
        for point in &self.points {
            bw.write_vector3(point.position);
            bw.write_f32(point.rotation_y);
        }
        Ok(())
    }
}
