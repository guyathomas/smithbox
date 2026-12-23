use crate::records::Matrix;
use crate::swf::SwfReader;
use crate::tags::DefineShape;
use sb_io::{Color, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FillKind {
    Solid,
    /// A linear, radial or focal gradient.
    Gradient,
    Bitmap,
    /// A fill type this reader does not know.
    Unknown,
}

/// A shape's first fill style, for a preview: most FromSoftware shapes are one rectangle with one fill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShapeFill {
    pub kind: FillKind,
    /// 0x00 solid, 0x10/0x12/0x13 gradients, 0x40 to 0x43 bitmaps.
    pub r#type: u8,
    /// The solid colour, or a gradient's first stop.
    pub color: Color,
    pub bitmap_id: u16,
    /// From bitmap pixels or the gradient square to the shape's twips.
    pub matrix: Option<Matrix>,
}

impl ShapeFill {
    /// Whether the bitmap repeats rather than clamps.
    pub fn repeats(&self) -> bool {
        matches!(self.r#type, 0x40 | 0x42)
    }
}

impl DefineShape {
    /// The first fill style, or none when there is none or it can't be read. The version is that of the tag, 1 to 4.
    pub fn first_fill(&self, version: u8) -> Option<ShapeFill> {
        self.read_first_fill(version).ok().flatten()
    }

    fn read_first_fill(&self, version: u8) -> Result<Option<ShapeFill>> {
        if self.records.is_empty() {
            return Ok(None);
        }
        let r = &mut SwfReader::new(&self.records);
        let mut count = r.u8()?.into();
        if count == 0xFF && version >= 2 {
            count = r.u16()?;
        }
        if count == 0 {
            return Ok(None);
        }

        let read_color = |r: &mut SwfReader| -> Result<Color> {
            Ok(Color { r: r.u8()?, g: r.u8()?, b: r.u8()?, a: if version >= 3 { r.u8()? } else { 255 } })
        };
        let mut fill = ShapeFill {
            kind: FillKind::Unknown,
            r#type: r.u8()?,
            color: Color { r: 255, g: 255, b: 255, a: 255 },
            bitmap_id: 0,
            matrix: None,
        };
        match fill.r#type {
            0x00 => {
                fill.kind = FillKind::Solid;
                fill.color = read_color(r)?;
            }
            0x10 | 0x12 | 0x13 => {
                fill.kind = FillKind::Gradient;
                fill.matrix = Some(Matrix::read(r)?);
                let stops = r.u8()? & 0x0F;
                if stops > 0 {
                    r.u8()?; // Ratio
                    fill.color = read_color(r)?;
                }
            }
            0x40..=0x43 => {
                fill.kind = FillKind::Bitmap;
                fill.bitmap_id = r.u16()?;
                fill.matrix = Some(Matrix::read(r)?);
            }
            _ => {}
        }
        Ok(Some(fill))
    }
}
