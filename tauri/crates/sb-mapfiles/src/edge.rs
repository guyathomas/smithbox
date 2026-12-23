use crate::util::{assert_zeros, count, file_enum, len32};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// The grapple points, hangable ledges and huggable walls of a Sekiro model. Extension: .edge
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    /// Unknown.
    pub id: i32,
    pub edges: Vec<EdgeEntry>,
}

file_enum! {
    EdgeType: u8 {
        /// A grapplable point.
        Grapple = 1,
        /// A hangable ledge.
        Hang = 2,
        /// A huggable wall.
        Hug = 3,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EdgeEntry {
    /// The starting point of the edge.
    pub v1: Vector3,
    /// The ending point of the edge.
    pub v2: Vector3,
    /// Only for grapple points: where the player is pulled towards.
    pub v3: Vector3,
    /// Unknown; only for grapple points, where it is always 1.
    pub unk2c: f32,
    pub unk30: i32,
    pub r#type: EdgeType,
    /// For grapple points, a relative ID in WireVariationParam; for walls, unknown.
    pub variation_id: u8,
    pub unk36: u8,
}

impl Default for EdgeEntry {
    fn default() -> Self {
        Self {
            v1: Vector3::default(),
            v2: Vector3::default(),
            v3: Vector3::default(),
            unk2c: 0.0,
            unk30: 0,
            r#type: EdgeType::Grapple,
            variation_id: 0,
            unk36: 0,
        }
    }
}

impl SoulsFile for Edge {
    /// Nothing in the file identifies it.
    fn matches(_br: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("EDGE files can only be told by their extension"))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_i32(&[4])?;
        let edge_count = count(br.read_i32()?)?;
        let id = br.read_i32()?;
        br.assert_i32(&[0])?;
        let edges = (0..edge_count).map(|_| EdgeEntry::read(br)).collect::<Result<_>>()?;
        Ok(Self { id, edges })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        bw.write_i32s(&[4, len32(&self.edges)?, self.id, 0]);
        for edge in &self.edges {
            bw.write_vector3(edge.v1);
            bw.write_f32(1.0);
            bw.write_vector3(edge.v2);
            bw.write_f32(1.0);
            bw.write_vector3(edge.v3);
            bw.write_f32(edge.unk2c);
            bw.write_i32(edge.unk30);
            bw.write_bytes(&[edge.r#type as u8, edge.variation_id, edge.unk36, 0]);
            bw.write_i32s(&[0, 0]);
        }
        Ok(())
    }
}

impl EdgeEntry {
    fn read(br: &mut Reader) -> Result<Self> {
        let v1 = br.read_vector3()?;
        br.assert_f32(&[1.0])?;
        let v2 = br.read_vector3()?;
        br.assert_f32(&[1.0])?;
        let edge = Self {
            v1,
            v2,
            v3: br.read_vector3()?,
            unk2c: br.read_f32()?,
            unk30: br.read_i32()?,
            r#type: br.read_u8()?.try_into()?,
            variation_id: br.read_u8()?,
            unk36: br.read_u8()?,
        };
        br.assert_u8(&[0])?;
        assert_zeros(br, 2)?;
        Ok(edge)
    }
}
