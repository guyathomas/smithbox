use crate::util::{check_length, count, delta, has_start, len32, product, read_start};
use sb_io::{Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

const MAGIC: &str = "FREGM002";

/// FaceGen geometry modes: how far each statistical mode moves every vertex of a TRI. A face is the TRI's vertices plus
/// the deltas of each mode times its coefficient. Extension: .egm (.egmbe big-endian)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Egm {
    pub big_endian: bool,
    /// The mesh and stat morph vertices of the matching TRI.
    pub vertex_count: i32,
    /// The version of the statistical model. Must match the geometry basis version of the CTL.
    pub basis_version: u32,
    /// Modes that keep the face symmetric (50 in every game).
    pub symmetric_modes: Vec<Mode>,
    /// Modes that make the face asymmetric (30 in every game).
    pub asymmetric_modes: Vec<Mode>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Mode {
    pub scale: f32,
    /// X, Y and Z for each vertex, to be multiplied by the scale.
    pub deltas: Vec<i16>,
}

impl Mode {
    pub fn delta(&self, vertex: usize) -> Option<Vector3> {
        delta(&self.deltas, vertex, self.scale)
    }

    fn read(br: &mut Reader, vertex_count: i32) -> Result<Self> {
        Ok(Self { scale: br.read_f32()?, deltas: br.read_i16s(product(&[vertex_count, 3])?)? })
    }

    fn write(&self, bw: &mut Writer, vertex_count: i32) -> Result<()> {
        check_length("EGM mode deltas", i64::from(vertex_count) * 3, &self.deltas)?;
        bw.write_f32(self.scale);
        bw.write_i16s(&self.deltas);
        Ok(())
    }
}

impl Egm {
    /// Adds the deltas of the modes, weighted by their coefficients, to the positions. Missing coefficients are zero.
    pub fn apply(&self, positions: &mut [Vector3], symmetric: &[f32], asymmetric: &[f32]) {
        let symmetric = self.symmetric_modes.iter().zip(symmetric);
        for (mode, coefficient) in symmetric.chain(self.asymmetric_modes.iter().zip(asymmetric)) {
            let weight = coefficient * mode.scale;
            if weight == 0.0 {
                continue;
            }
            for (position, &[x, y, z]) in positions.iter_mut().zip(mode.deltas.as_chunks().0) {
                position.x += f32::from(x) * weight;
                position.y += f32::from(y) * weight;
                position.z += f32::from(z) * weight;
            }
        }
    }
}

impl SoulsFile for Egm {
    fn matches(br: &mut Reader) -> Result<bool> {
        has_start(br, MAGIC, 64)
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        let big_endian = read_start(br, MAGIC, 8)?;
        let vertex_count = br.read_i32()?;
        let symmetric_count = count(br.read_i32()?)?;
        let asymmetric_count = count(br.read_i32()?)?;
        let basis_version = br.read_u32()?;
        br.assert_pattern(40, 0)?;
        let mut read_modes = |count| (0..count).map(|_| Mode::read(br, vertex_count)).collect::<Result<_>>();
        Ok(Self {
            big_endian,
            vertex_count,
            basis_version,
            symmetric_modes: read_modes(symmetric_count)?,
            asymmetric_modes: read_modes(asymmetric_count)?,
        })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        bw.write_ascii(MAGIC, false);
        bw.write_i32(self.vertex_count);
        bw.write_i32(len32(&self.symmetric_modes)?);
        bw.write_i32(len32(&self.asymmetric_modes)?);
        bw.write_u32(self.basis_version);
        bw.write_pattern(40, 0);
        for mode in self.symmetric_modes.iter().chain(&self.asymmetric_modes) {
            mode.write(bw, self.vertex_count)?;
        }
        Ok(())
    }
}
