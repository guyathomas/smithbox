use crate::util::{check_length, count, has_start, len32, product, read_start};
use sb_io::{Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

const MAGIC: &str = "FREGT003";

/// FaceGen texture modes: how far each statistical mode shifts every texel of the base face texture. Extension: .egt
/// (.egtbe big-endian)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Egt {
    pub big_endian: bool,
    pub width: i32,
    pub height: i32,
    /// The version of the statistical model. Must match the texture basis version of the CTL.
    pub basis_version: u32,
    /// Modes that keep the texture symmetric (50 in every game).
    pub symmetric_modes: Vec<Mode>,
    /// Modes that make the texture asymmetric (none in any game).
    pub asymmetric_modes: Vec<Mode>,
}

/// A value for each texel and channel, rows from top to bottom, to be multiplied by the scale.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Mode {
    pub scale: f32,
    pub red: Vec<i8>,
    pub green: Vec<i8>,
    pub blue: Vec<i8>,
}

impl Mode {
    fn read(br: &mut Reader, width: i32, height: i32) -> Result<Self> {
        let texels = product(&[width, height])?;
        Ok(Self {
            scale: br.read_f32()?,
            red: br.read_i8s(texels)?,
            green: br.read_i8s(texels)?,
            blue: br.read_i8s(texels)?,
        })
    }

    fn write(&self, bw: &mut Writer, texels: i64) -> Result<()> {
        check_length("EGT red", texels, &self.red)?;
        check_length("EGT green", texels, &self.green)?;
        check_length("EGT blue", texels, &self.blue)?;
        bw.write_f32(self.scale);
        bw.write_i8s(&self.red);
        bw.write_i8s(&self.green);
        bw.write_i8s(&self.blue);
        Ok(())
    }
}

impl SoulsFile for Egt {
    fn matches(br: &mut Reader) -> Result<bool> {
        has_start(br, MAGIC, 64)
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        let big_endian = read_start(br, MAGIC, 8)?;
        let height = br.read_i32()?;
        let width = br.read_i32()?;
        let symmetric_count = count(br.read_i32()?)?;
        let asymmetric_count = count(br.read_i32()?)?;
        let basis_version = br.read_u32()?;
        br.assert_pattern(36, 0)?;
        let mut read_modes = |count| (0..count).map(|_| Mode::read(br, width, height)).collect::<Result<_>>();
        Ok(Self {
            big_endian,
            width,
            height,
            basis_version,
            symmetric_modes: read_modes(symmetric_count)?,
            asymmetric_modes: read_modes(asymmetric_count)?,
        })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        bw.write_ascii(MAGIC, false);
        bw.write_i32(self.height);
        bw.write_i32(self.width);
        bw.write_i32(len32(&self.symmetric_modes)?);
        bw.write_i32(len32(&self.asymmetric_modes)?);
        bw.write_u32(self.basis_version);
        bw.write_pattern(36, 0);
        let texels = i64::from(self.width) * i64::from(self.height);
        for mode in self.symmetric_modes.iter().chain(&self.asymmetric_modes) {
            mode.write(bw, texels)?;
        }
        Ok(())
    }
}
