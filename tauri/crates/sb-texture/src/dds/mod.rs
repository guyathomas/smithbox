//! DDS files, read and written as DirectXTex does.

mod legacy;
mod read;
mod write;

pub(crate) use legacy::Storage;
pub(crate) use read::read_header;
use sb_assets::tpf::DxgiFormat;

use crate::error::{CodecError, Result};
use crate::format::{full_mip_chain, volume_mip_chain};
use crate::image::Image;

/// The size of the header, with the four letters before it.
pub(crate) const HEADER_SIZE: usize = 128;
/// The size of the header with its Direct3D 10 extension.
pub(crate) const DX10_HEADER_SIZE: usize = 148;
/// Where the FourCC of the pixel format is.
pub(crate) const FOUR_CC_OFFSET: usize = 0x54;

/// A texture's kind, by the number DDS files have for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    Texture1D = 2,
    Texture2D = 3,
    Texture3D = 4,
}

/// What a DDS header says, with old formats already named as the format their pixels are given in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadata {
    pub format: DxgiFormat,
    pub width: usize,
    pub height: usize,
    /// 1 for anything but a volume texture.
    pub depth: usize,
    /// How many textures there are. The six faces of a cube count as six.
    pub array_size: usize,
    pub mip_levels: usize,
    pub dimension: Dimension,
    pub cube: bool,
    /// Whether colours are multiplied by alpha, which the old formats DXT2 and DXT4 say.
    pub premultiplied: bool,
    /// The flags of the Direct3D 10 extension, without the one for cubes.
    pub misc_flags: u32,
}

impl Metadata {
    /// A plain 2D texture.
    pub fn texture_2d(format: DxgiFormat, width: usize, height: usize, mip_levels: usize) -> Self {
        Self {
            format,
            width,
            height,
            depth: 1,
            array_size: 1,
            mip_levels,
            dimension: Dimension::Texture2D,
            cube: false,
            premultiplied: false,
            misc_flags: 0,
        }
    }

    /// The most mip levels a texture of this size can have.
    pub(crate) fn max_mip_levels(&self) -> usize {
        match self.dimension {
            Dimension::Texture3D => volume_mip_chain(self.width, self.height, self.depth),
            _ => full_mip_chain(self.width, self.height),
        }
    }

    /// The size of every image in the order of the file: each texture with its mip levels, or each level of a volume
    /// with its slices.
    pub(crate) fn image_sizes(&self) -> Vec<(usize, usize)> {
        let level = |size: usize, level: usize| (size >> level).max(1);
        let mut sizes = Vec::new();
        for _ in 0..self.array_size {
            for mip in 0..self.mip_levels {
                let size = (level(self.width, mip), level(self.height, mip));
                sizes.extend(std::iter::repeat_n(size, level(self.depth, mip)));
            }
        }
        sizes
    }
}

/// A texture with all its images.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    pub metadata: Metadata,
    /// Each texture of an array with its mip levels, or each level of a volume with its slices.
    pub images: Vec<Image>,
}

impl Texture {
    /// A plain 2D texture from its mip levels, the largest first.
    pub fn from_levels(images: Vec<Image>) -> Result<Self> {
        let top = images.first().ok_or(CodecError::INVALID_ARGUMENT)?;
        let metadata = Metadata::texture_2d(top.format(), top.width(), top.height(), images.len());
        Ok(Self { metadata, images })
    }
}

/// How the format is written in the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HeaderStyle {
    /// By a FourCC or by masks where the format has them, otherwise with the Direct3D 10 extension.
    #[default]
    Legacy,
    /// Always with the Direct3D 10 extension.
    Dx10,
}

/// The pixel format of a DDS header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct PixelFormat {
    flags: u32,
    four_cc: u32,
    bits: u32,
    red: u32,
    green: u32,
    blue: u32,
    alpha: u32,
}
