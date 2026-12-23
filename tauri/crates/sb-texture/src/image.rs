//! A single image in memory.

use std::ops::Range;

use sb_assets::tpf::DxgiFormat;

use crate::error::{CodecError, Result};
use crate::format::{bits_per_pixel, compute_pitch, is_palettized, is_valid, rgba8_like};

/// The largest width and height a texture can have. Files with more are refused.
pub const MAX_SIZE: usize = 16384;

/// An image in any pixel format. Its rows have no padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    format: DxgiFormat,
    width: usize,
    height: usize,
    row_pitch: usize,
    pixels: Vec<u8>,
}

impl Image {
    /// An image from its pixels, whose number has to match the size.
    pub fn new(format: DxgiFormat, width: usize, height: usize, pixels: Vec<u8>) -> Result<Self> {
        let pitch = Self::check(format, width, height)?;
        if pixels.len() != pitch.slice {
            return Err(CodecError::INVALID_ARGUMENT);
        }
        Ok(Self { format, width, height, row_pitch: pitch.row, pixels })
    }

    /// An image whose bytes are all 0.
    pub fn zeroed(format: DxgiFormat, width: usize, height: usize) -> Result<Self> {
        let pitch = Self::check(format, width, height)?;
        Ok(Self { format, width, height, row_pitch: pitch.row, pixels: vec![0; pitch.slice] })
    }

    /// An image with 8 bits for each of red, green, blue and alpha.
    pub fn rgba8(width: usize, height: usize, pixels: Vec<u8>) -> Result<Self> {
        Self::new(DxgiFormat::R8G8B8A8_UNORM, width, height, pixels)
    }

    fn check(format: DxgiFormat, width: usize, height: usize) -> Result<crate::format::Pitch> {
        if !is_valid(format) || width == 0 || height == 0 || width > MAX_SIZE || height > MAX_SIZE {
            return Err(CodecError::INVALID_ARGUMENT);
        }
        if is_palettized(format) {
            return Err(CodecError::NOT_SUPPORTED);
        }
        compute_pitch(format, width, height)
    }

    pub fn format(&self) -> DxgiFormat {
        self.format
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// Bytes from one row of pixels, or of compressed blocks, to the next.
    pub fn row_pitch(&self) -> usize {
        self.row_pitch
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }

    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }

    /// A part of an RGBA image with 8 bits a channel, such as a cell of a sheet. It has to be inside the image.
    pub fn crop(&self, columns: Range<usize>, rows: Range<usize>) -> Result<Self> {
        if self.format != rgba8_like(self.format) {
            return Err(CodecError::NOT_SUPPORTED);
        }
        if columns.is_empty() || rows.is_empty() || columns.end > self.width || rows.end > self.height {
            return Err(CodecError::INVALID_ARGUMENT);
        }
        let lines = self.pixels.chunks_exact(self.row_pitch).skip(rows.start).take(rows.len());
        let pixels = lines.flat_map(|line| &line[columns.start * 4..columns.end * 4]).copied().collect();
        Self::new(self.format, columns.len(), rows.len(), pixels)
    }

    /// The same bytes read as another format with pixels of the same size, as UNORM and its sRGB form are.
    pub fn reinterpret(mut self, format: DxgiFormat) -> Result<Self> {
        if bits_per_pixel(format) != bits_per_pixel(self.format)
            || compute_pitch(format, self.width, self.height)? != compute_pitch(self.format, self.width, self.height)?
        {
            return Err(CodecError::INVALID_ARGUMENT);
        }
        self.format = format;
        Ok(self)
    }
}
