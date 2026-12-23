use sb_io::{Reader, Result, SoulsFile, Vector4, Writer};
use serde::{Deserialize, Serialize};

const FILE_SIZE: i64 = 0x1C;

/// An AC6, ER and NR file with the average light of one baked irradiance volume of a map, which the shaders use to
/// normalise the reflection cubemap of its region. The volume itself is a set of four 3D textures named GIIV####_##_W,
/// _X, _Y and _Z in the map's envmap TPFs; this file has the same name. Extension: .ivInfo
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IvInfo {
    /// 1 in all known files.
    pub version: i32,
    /// The volume's average light as a luminance spherical harmonic, with the L1 band in XYZ and the L0 band in W. A
    /// world normal n gets `max(0, W + 0.5 * dot(XYZ, n))`. A W of zero or less turns the normalisation off.
    pub sh_luminance: Vector4,
    /// Unknown; 0 in AC6 and 1 in ER and NR. Not passed to the shaders.
    pub unk18: f32,
}

impl Default for IvInfo {
    fn default() -> Self {
        Self { version: 1, sh_luminance: Vector4::default(), unk18: 1.0 }
    }
}

impl SoulsFile for IvInfo {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() == FILE_SIZE && br.get_i32(0)? == 1 && br.get_i32(4)? == 0)
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        let version = br.assert_i32(&[1])?;
        br.assert_i32(&[0])?;
        Ok(Self { version, sh_luminance: br.read_vector4()?, unk18: br.read_f32()? })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        bw.write_i32s(&[self.version, 0]);
        bw.write_vector4(self.sh_luminance);
        bw.write_f32(self.unk18);
        Ok(())
    }
}
