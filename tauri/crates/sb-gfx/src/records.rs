use crate::swf::{needed_bits, width, SwfReader, SwfWriter};
use sb_io::{Error, Result};
use serde::{Deserialize, Serialize};

/// The pixel size of a twip, the SWF unit for positions and bounds.
pub const TWIPS_PER_PIXEL: f32 = 20.0;

/// SWF RECT: bounds in twips.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x_min: i32,
    pub x_max: i32,
    pub y_min: i32,
    pub y_max: i32,
    /// The bit width in the file. Values are written with at least this many bits.
    pub bits: u32,
}

impl Rect {
    /// In pixels.
    pub fn width(&self) -> f32 {
        self.x_max.wrapping_sub(self.x_min) as f32 / TWIPS_PER_PIXEL
    }

    /// In pixels.
    pub fn height(&self) -> f32 {
        self.y_max.wrapping_sub(self.y_min) as f32 / TWIPS_PER_PIXEL
    }

    pub(crate) fn read(r: &mut SwfReader) -> Result<Self> {
        let bits = r.bits(5)?;
        let rect = Self {
            bits,
            x_min: r.signed_bits(bits)?,
            x_max: r.signed_bits(bits)?,
            y_min: r.signed_bits(bits)?,
            y_max: r.signed_bits(bits)?,
        };
        r.align();
        Ok(rect)
    }

    pub(crate) fn write(&self, w: &mut SwfWriter) -> Result<()> {
        write_sized(w, self.bits, &[self.x_min, self.x_max, self.y_min, self.y_max])?;
        w.align();
        Ok(())
    }
}

fn write_sized(w: &mut SwfWriter, bits: u32, values: &[i32]) -> Result<()> {
    let width = width(bits, values)?;
    w.bits(5, width);
    w.signed_bits(width, values);
    Ok(())
}

/// SWF MATRIX: x' = scale_x * x + rotate_skew1 * y + translate_x, y' = rotate_skew0 * x + scale_y * y + translate_y.
///
/// Scale and rotate/skew are 16.16 fixed point, translation is in twips. Each part is written with at least the bit
/// width it had in the file, as Flash sometimes used more bits than needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Matrix {
    /// Whether the scale is stored. It is 1 otherwise.
    pub has_scale: bool,
    pub scale_x: i32,
    pub scale_y: i32,
    /// Whether rotate/skew is stored. Both terms are 0 otherwise.
    pub has_rotate: bool,
    /// Multiplies x into y'.
    pub rotate_skew0: i32,
    /// Multiplies y into x'.
    pub rotate_skew1: i32,
    pub translate_x: i32,
    pub translate_y: i32,
    pub scale_bits: u32,
    pub rotate_bits: u32,
    pub translate_bits: u32,
}

const FIXED_ONE: i32 = 0x10000;

impl Default for Matrix {
    fn default() -> Self {
        Self {
            has_scale: false,
            scale_x: FIXED_ONE,
            scale_y: FIXED_ONE,
            has_rotate: false,
            rotate_skew0: 0,
            rotate_skew1: 0,
            translate_x: 0,
            translate_y: 0,
            scale_bits: 0,
            rotate_bits: 0,
            translate_bits: 0,
        }
    }
}

impl Matrix {
    pub(crate) fn read(r: &mut SwfReader) -> Result<Self> {
        let mut m = Self { has_scale: r.flag()?, ..Self::default() };
        if m.has_scale {
            m.scale_bits = r.bits(5)?;
            m.scale_x = r.signed_bits(m.scale_bits)?;
            m.scale_y = r.signed_bits(m.scale_bits)?;
        }
        m.has_rotate = r.flag()?;
        if m.has_rotate {
            m.rotate_bits = r.bits(5)?;
            m.rotate_skew0 = r.signed_bits(m.rotate_bits)?;
            m.rotate_skew1 = r.signed_bits(m.rotate_bits)?;
        }
        m.translate_bits = r.bits(5)?;
        m.translate_x = r.signed_bits(m.translate_bits)?;
        m.translate_y = r.signed_bits(m.translate_bits)?;
        r.align();
        Ok(m)
    }

    pub(crate) fn write(&self, w: &mut SwfWriter) -> Result<()> {
        w.flag(self.has_scale);
        if self.has_scale {
            write_sized(w, self.scale_bits, &[self.scale_x, self.scale_y])?;
        }
        w.flag(self.has_rotate);
        if self.has_rotate {
            write_sized(w, self.rotate_bits, &[self.rotate_skew0, self.rotate_skew1])?;
        }
        write_sized(w, self.translate_bits, &[self.translate_x, self.translate_y])?;
        w.align();
        Ok(())
    }

    /// The matrix in pixels, in the order of a row-vector Matrix3x2 (M11, M12, M21, M22, M31, M32).
    pub fn to_matrix3x2(&self) -> [f32; 6] {
        let fixed = |stored: bool, value: i32, default: f32| if stored { value as f32 / 65536.0 } else { default };
        [
            fixed(self.has_scale, self.scale_x, 1.0),
            fixed(self.has_rotate, self.rotate_skew0, 0.0),
            fixed(self.has_rotate, self.rotate_skew1, 0.0),
            fixed(self.has_scale, self.scale_y, 1.0),
            self.translate_x as f32 / TWIPS_PER_PIXEL,
            self.translate_y as f32 / TWIPS_PER_PIXEL,
        ]
    }

    /// Sets the matrix from pixels, in the order of [`Self::to_matrix3x2`]. Scale and rotate/skew that weren't stored
    /// stay that way if they are still the identity.
    pub fn set_matrix3x2(&mut self, m: [f32; 6]) {
        let round = |v: f32| v.round_ties_even() as i32;
        self.scale_x = round(m[0] * 65536.0);
        self.scale_y = round(m[3] * 65536.0);
        self.rotate_skew0 = round(m[1] * 65536.0);
        self.rotate_skew1 = round(m[2] * 65536.0);
        self.has_scale |= self.scale_x != FIXED_ONE || self.scale_y != FIXED_ONE;
        self.has_rotate |= self.rotate_skew0 != 0 || self.rotate_skew1 != 0;
        self.translate_x = round(m[4] * TWIPS_PER_PIXEL);
        self.translate_y = round(m[5] * TWIPS_PER_PIXEL);
    }

    /// Moves the matrix by a number of twips.
    pub fn translate(&mut self, dx: i32, dy: i32) {
        self.translate_x = self.translate_x.wrapping_add(dx);
        self.translate_y = self.translate_y.wrapping_add(dy);
    }
}

/// SWF CXFORMWITHALPHA: colour = colour * mult / 256 + add, for each channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorTransform {
    /// Whether the multiply terms are stored. They are 256 (1.0) otherwise.
    pub has_mult: bool,
    /// 8.8 fixed point, like the other multiply terms.
    pub red_mult: i32,
    pub green_mult: i32,
    pub blue_mult: i32,
    pub alpha_mult: i32,
    /// Whether the add terms are stored. They are 0 otherwise.
    pub has_add: bool,
    /// -255 to 255, like the other add terms.
    pub red_add: i32,
    pub green_add: i32,
    pub blue_add: i32,
    pub alpha_add: i32,
    /// The bit width in the file. Values are written with at least this many bits.
    pub bits: u32,
}

impl Default for ColorTransform {
    fn default() -> Self {
        Self {
            has_mult: false,
            red_mult: 256,
            green_mult: 256,
            blue_mult: 256,
            alpha_mult: 256,
            has_add: false,
            red_add: 0,
            green_add: 0,
            blue_add: 0,
            alpha_add: 0,
            bits: 0,
        }
    }
}

impl ColorTransform {
    pub(crate) fn read(r: &mut SwfReader) -> Result<Self> {
        let mut c = Self { has_add: r.flag()?, has_mult: r.flag()?, bits: r.bits(4)?, ..Self::default() };
        if c.has_mult {
            for value in [&mut c.red_mult, &mut c.green_mult, &mut c.blue_mult, &mut c.alpha_mult] {
                *value = r.signed_bits(c.bits)?;
            }
        }
        if c.has_add {
            for value in [&mut c.red_add, &mut c.green_add, &mut c.blue_add, &mut c.alpha_add] {
                *value = r.signed_bits(c.bits)?;
            }
        }
        r.align();
        Ok(c)
    }

    pub(crate) fn write(&self, w: &mut SwfWriter) -> Result<()> {
        let mut values = Vec::with_capacity(8);
        if self.has_mult {
            values.extend([self.red_mult, self.green_mult, self.blue_mult, self.alpha_mult]);
        }
        if self.has_add {
            values.extend([self.red_add, self.green_add, self.blue_add, self.alpha_add]);
        }
        let width = self.bits.max(needed_bits(&values));
        if width > 15 {
            return Err(Error::invalid_operation("Colour transform values need more than 15 bits."));
        }
        w.flag(self.has_add);
        w.flag(self.has_mult);
        w.bits(4, width);
        w.signed_bits(width, &values);
        w.align();
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum FilterType {
    DropShadow = 0,
    Blur = 1,
    Glow = 2,
    Bevel = 3,
    GradientGlow = 4,
    Convolution = 5,
    ColorMatrix = 6,
    GradientBevel = 7,
}

impl FilterType {
    /// How many bytes at the start of the data say how long it is.
    fn count_bytes(self) -> usize {
        match self {
            Self::GradientGlow | Self::GradientBevel => 1,
            Self::Convolution => 2,
            _ => 0,
        }
    }

    /// The size of the data, which has to have at least its first [`Self::count_bytes`].
    fn size(self, data: &[u8]) -> usize {
        match self {
            Self::DropShadow => 23,
            Self::Blur => 9,
            Self::Glow => 15,
            Self::Bevel => 27,
            Self::ColorMatrix => 80,
            Self::GradientGlow | Self::GradientBevel => 1 + usize::from(data[0]) * 5 + 19,
            Self::Convolution => 2 + 8 + 4 * usize::from(data[0]) * usize::from(data[1]) + 5,
        }
    }
}

impl TryFrom<u8> for FilterType {
    type Error = Error;

    fn try_from(value: u8) -> Result<Self> {
        Ok(match value {
            0 => Self::DropShadow,
            1 => Self::Blur,
            2 => Self::Glow,
            3 => Self::Bevel,
            4 => Self::GradientGlow,
            5 => Self::Convolution,
            6 => Self::ColorMatrix,
            7 => Self::GradientBevel,
            _ => return Err(Error::invalid_data(format!("Unknown filter type {value}."))),
        })
    }
}

/// A PlaceObject3 surface filter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filter {
    pub r#type: FilterType,
    /// The filter's fields after the type, raw.
    pub data: Vec<u8>,
}

impl Filter {
    pub(crate) fn read(r: &mut SwfReader) -> Result<Self> {
        let r#type = FilterType::try_from(r.u8()?)?;
        let mut data = r.bytes(r#type.count_bytes())?.to_vec();
        let size = r#type.size(&data) - data.len();
        data.extend_from_slice(r.bytes(size)?);
        Ok(Self { r#type, data })
    }

    pub(crate) fn write(&self, w: &mut SwfWriter) -> Result<()> {
        // C# writes any data, and with it a tag that can't be read
        if self.data.len() < self.r#type.count_bytes() || self.data.len() != self.r#type.size(&self.data) {
            let length = self.data.len();
            return Err(Error::invalid_operation(format!("{length} bytes don't make a {:?} filter.", self.r#type)));
        }
        w.u8(self.r#type as u8);
        w.bytes(&self.data);
        Ok(())
    }
}
