use crate::util::{count, len32};
use sb_io::{Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// The walls that keep players from leaving an open world tile of ER during multiplayer. There is a file for each small
/// tile of m60 and m61, in the space of that tile's MSB, and most have no panels. Panels stand on the edges of a 4 m
/// grid, and are stacked where the ground steps by more than a panel's height. Extension: .mpw
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mpw {
    /// Unknown; always 1.
    pub version: i32,
    pub panels: Vec<Panel>,
}

/// A wall panel, centered on its position along its width and standing up from it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    /// The middle of the bottom edge of the panel. In the games' files X and Z are on the middle of an edge of a 4 m
    /// grid, offset by -0.01.
    pub position: Vector3,
    /// In radians; only Y is saved. 0 runs the panel along X, and pi / 2 along Z.
    pub rotation: Vector3,
}

impl Panel {
    /// The width of a panel, along its local X axis. Not stored in the file.
    pub const WIDTH: f32 = 4.0;
    /// The height of a panel above its position. Not stored in the file: stacked panels are never closer than this in the
    /// games' files, so it is taken to be the height of one panel.
    pub const HEIGHT: f32 = 10.0;
}

impl Default for Mpw {
    fn default() -> Self {
        Self { version: 1, panels: Vec::new() }
    }
}

impl SoulsFile for Mpw {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 0x10 && br.get_ascii_len(0, 4)? == "mpWF")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["mpWF"])?;
        let version = br.read_i32()?;
        br.read_i32()?; // File size
        let panels = (0..count(br.read_i32()?)?)
            .map(|_| Ok(Panel { position: br.read_vector3()?, rotation: Vector3::new(0.0, br.read_f32()?, 0.0) }))
            .collect::<Result<_>>()?;
        Ok(Self { version, panels })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let count = len32(&self.panels)?;
        bw.big_endian = false;
        bw.write_ascii("mpWF", false);
        bw.write_i32s(&[self.version, count.wrapping_mul(0x10).wrapping_add(0x10), count]);
        for panel in &self.panels {
            bw.write_vector3(panel.position);
            bw.write_f32(panel.rotation.y);
        }
        Ok(())
    }
}
