//! What DirectXTex knows about pixel formats: their sizes, families and the layout of an image in memory.

use sb_assets::tpf::DxgiFormat;

use crate::error::{CodecError, Result};

/// The formats this crate names, as in DXGI. The last eight are of the Xbox and of Windows 11.
#[rustfmt::skip]
pub(crate) mod dxgi {
    pub const R32G32B32A32_FLOAT: u32 = 2;
    pub const R32G32B32A32_UINT: u32 = 3;
    pub const R32G32B32A32_SINT: u32 = 4;
    pub const R32G32B32_FLOAT: u32 = 6;
    pub const R32G32B32_UINT: u32 = 7;
    pub const R32G32B32_SINT: u32 = 8;
    pub const R16G16B16A16_FLOAT: u32 = 10;
    pub const R16G16B16A16_UNORM: u32 = 11;
    pub const R16G16B16A16_UINT: u32 = 12;
    pub const R16G16B16A16_SNORM: u32 = 13;
    pub const R16G16B16A16_SINT: u32 = 14;
    pub const R32G32_FLOAT: u32 = 16;
    pub const R32G32_UINT: u32 = 17;
    pub const R32G32_SINT: u32 = 18;
    pub const D32_FLOAT_S8X24_UINT: u32 = 20;
    pub const R10G10B10A2_UNORM: u32 = 24;
    pub const R10G10B10A2_UINT: u32 = 25;
    pub const R11G11B10_FLOAT: u32 = 26;
    pub const R8G8B8A8_UNORM: u32 = 28;
    pub const R8G8B8A8_UNORM_SRGB: u32 = 29;
    pub const R8G8B8A8_UINT: u32 = 30;
    pub const R8G8B8A8_SNORM: u32 = 31;
    pub const R8G8B8A8_SINT: u32 = 32;
    pub const R16G16_FLOAT: u32 = 34;
    pub const R16G16_UNORM: u32 = 35;
    pub const R16G16_UINT: u32 = 36;
    pub const R16G16_SNORM: u32 = 37;
    pub const R16G16_SINT: u32 = 38;
    pub const D32_FLOAT: u32 = 40;
    pub const R32_FLOAT: u32 = 41;
    pub const R32_UINT: u32 = 42;
    pub const R32_SINT: u32 = 43;
    pub const D24_UNORM_S8_UINT: u32 = 45;
    pub const R8G8_UNORM: u32 = 49;
    pub const R8G8_UINT: u32 = 50;
    pub const R8G8_SNORM: u32 = 51;
    pub const R8G8_SINT: u32 = 52;
    pub const R16_FLOAT: u32 = 54;
    pub const D16_UNORM: u32 = 55;
    pub const R16_UNORM: u32 = 56;
    pub const R16_UINT: u32 = 57;
    pub const R16_SNORM: u32 = 58;
    pub const R16_SINT: u32 = 59;
    pub const R8_UNORM: u32 = 61;
    pub const R8_UINT: u32 = 62;
    pub const R8_SNORM: u32 = 63;
    pub const R8_SINT: u32 = 64;
    pub const A8_UNORM: u32 = 65;
    pub const R1_UNORM: u32 = 66;
    pub const R9G9B9E5_SHAREDEXP: u32 = 67;
    pub const R8G8_B8G8_UNORM: u32 = 68;
    pub const G8R8_G8B8_UNORM: u32 = 69;
    pub const BC1_TYPELESS: u32 = 70;
    pub const BC1_UNORM: u32 = 71;
    pub const BC1_UNORM_SRGB: u32 = 72;
    pub const BC2_TYPELESS: u32 = 73;
    pub const BC2_UNORM: u32 = 74;
    pub const BC2_UNORM_SRGB: u32 = 75;
    pub const BC3_TYPELESS: u32 = 76;
    pub const BC3_UNORM: u32 = 77;
    pub const BC3_UNORM_SRGB: u32 = 78;
    pub const BC4_TYPELESS: u32 = 79;
    pub const BC4_UNORM: u32 = 80;
    pub const BC4_SNORM: u32 = 81;
    pub const BC5_TYPELESS: u32 = 82;
    pub const BC5_UNORM: u32 = 83;
    pub const BC5_SNORM: u32 = 84;
    pub const B5G6R5_UNORM: u32 = 85;
    pub const B5G5R5A1_UNORM: u32 = 86;
    pub const B8G8R8A8_UNORM: u32 = 87;
    pub const B8G8R8X8_UNORM: u32 = 88;
    pub const R10G10B10_XR_BIAS_A2_UNORM: u32 = 89;
    pub const B8G8R8A8_UNORM_SRGB: u32 = 91;
    pub const B8G8R8X8_UNORM_SRGB: u32 = 93;
    pub const BC6H_TYPELESS: u32 = 94;
    pub const BC6H_UF16: u32 = 95;
    pub const BC6H_SF16: u32 = 96;
    pub const BC7_TYPELESS: u32 = 97;
    pub const BC7_UNORM: u32 = 98;
    pub const BC7_UNORM_SRGB: u32 = 99;
    pub const AYUV: u32 = 100;
    pub const Y410: u32 = 101;
    pub const Y416: u32 = 102;
    pub const NV12: u32 = 103;
    pub const P010: u32 = 104;
    pub const P016: u32 = 105;
    pub const OPAQUE_420: u32 = 106;
    pub const YUY2: u32 = 107;
    pub const Y210: u32 = 108;
    pub const Y216: u32 = 109;
    pub const NV11: u32 = 110;
    pub const B4G4R4A4_UNORM: u32 = 115;
    pub const R10G10B10_7E3_A2_FLOAT: u32 = 116;
    pub const R10G10B10_6E4_A2_FLOAT: u32 = 117;
    pub const D16_UNORM_S8_UINT: u32 = 118;
    pub const X16_TYPELESS_G8_UINT: u32 = 120;
    pub const P208: u32 = 130;
    pub const V208: u32 = 131;
    pub const V408: u32 = 132;
    pub const R10G10B10_SNORM_A2_UNORM: u32 = 189;
    pub const R4G4_UNORM: u32 = 190;
    pub const A4B4G4R4_UNORM: u32 = 191;
}

/// Whether the number can be a format at all. Many numbers in this range are none, and have no size.
pub(crate) fn is_valid(format: DxgiFormat) -> bool {
    (1..=191).contains(&format.0)
}

/// Whether pixels are stored in blocks of 4 x 4 (BC1 to BC7).
pub fn is_compressed(format: DxgiFormat) -> bool {
    format.is_block_compressed()
}

/// Whether the format stores colours in sRGB.
pub fn is_srgb(format: DxgiFormat) -> bool {
    matches!(format.0, 29 | 72 | 75 | 78 | 91 | 93 | 99)
}

/// RGBA with 8 bits a channel, in the colour space of the given format.
pub(crate) fn rgba8_like(format: DxgiFormat) -> DxgiFormat {
    DxgiFormat(if is_srgb(format) { dxgi::R8G8B8A8_UNORM_SRGB } else { dxgi::R8G8B8A8_UNORM })
}

/// The sRGB form of a format, or the format itself if it has none.
pub fn make_srgb(format: DxgiFormat) -> DxgiFormat {
    DxgiFormat(match format.0 {
        dxgi::R8G8B8A8_UNORM => dxgi::R8G8B8A8_UNORM_SRGB,
        dxgi::BC1_UNORM => dxgi::BC1_UNORM_SRGB,
        dxgi::BC2_UNORM => dxgi::BC2_UNORM_SRGB,
        dxgi::BC3_UNORM => dxgi::BC3_UNORM_SRGB,
        dxgi::B8G8R8A8_UNORM => dxgi::B8G8R8A8_UNORM_SRGB,
        dxgi::B8G8R8X8_UNORM => dxgi::B8G8R8X8_UNORM_SRGB,
        dxgi::BC7_UNORM => dxgi::BC7_UNORM_SRGB,
        other => other,
    })
}

/// Whether pixels are indices into a palette.
pub(crate) fn is_palettized(format: DxgiFormat) -> bool {
    matches!(format.0, 111..=114)
}

/// Whether brightness and colour are stored in separate planes, as video formats do.
pub(crate) fn is_planar(format: DxgiFormat) -> bool {
    matches!(format.0, 103..=106 | 110 | 118..=120 | 130..=132)
}

/// Whether the format says how many bits its channels have, but not what they mean.
pub(crate) fn is_typeless(format: DxgiFormat) -> bool {
    const TYPELESS: [u32; 26] =
        [1, 5, 9, 15, 19, 21, 22, 23, 27, 33, 39, 44, 46, 47, 48, 53, 60, 70, 73, 76, 79, 82, 90, 92, 94, 97];
    TYPELESS.contains(&format.0)
}

/// The size of a pixel, 0 for a number that is no format.
pub fn bits_per_pixel(format: DxgiFormat) -> u32 {
    match format.0 {
        116 | 117 | 189 => 32,
        118..=120 | 132 => 24,
        130 | 131 => 16,
        190 => 8,
        _ => format.bits_per_pixel(),
    }
}

/// How an image lies in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pitch {
    /// Bytes from one row of pixels, or of blocks, to the next.
    pub row: usize,
    /// Bytes of the whole image.
    pub slice: usize,
}

/// The layout of an image without any padding.
pub fn compute_pitch(format: DxgiFormat, width: usize, height: usize) -> Result<Pitch> {
    pitch_with_bits(format, width, height, bits_per_pixel(format))
}

/// As [`compute_pitch`], with another size of a pixel for plain formats: old files store some formats packed tighter
/// than they are in memory.
pub(crate) fn pitch_with_bits(format: DxgiFormat, width: usize, height: usize, bits: u32) -> Result<Pitch> {
    let (width, height) = (width as u64, height as u64);
    // The video formats that halve the rows of colour need an even number of them
    let even = |rows: u64| if height.is_multiple_of(2) { Ok(rows) } else { Err(CodecError::INVALID_ARGUMENT) };
    let halves = width.div_ceil(2);
    let (row, rows) = match format.0 {
        _ if is_compressed(format) => {
            (width.div_ceil(4).max(1) * u64::from(block_bytes(format)), height.div_ceil(4).max(1))
        }
        dxgi::R8G8_B8G8_UNORM | dxgi::G8R8_G8B8_UNORM | dxgi::YUY2 => (halves * 4, height),
        dxgi::Y210 | dxgi::Y216 => (halves * 8, height),
        dxgi::NV12 | dxgi::OPAQUE_420 => (halves * 2, even(height + height.div_ceil(2))?),
        dxgi::P010 | dxgi::P016 => (halves * 4, even(height + height.div_ceil(2))?),
        dxgi::D16_UNORM_S8_UINT..=dxgi::X16_TYPELESS_G8_UINT => (halves * 4, height + height.div_ceil(2)),
        dxgi::NV11 => (width.div_ceil(4) * 4, height * 2),
        dxgi::P208 => (halves * 2, height * 2),
        dxgi::V208 => (width, even(height + height.div_ceil(2) * 2)?),
        dxgi::V408 => (width, height + (height >> 1) * 4),
        _ if bits == 0 => return Err(CodecError::INVALID_ARGUMENT),
        _ => ((width * u64::from(bits)).div_ceil(8), height),
    };
    let slice = row.checked_mul(rows).ok_or(CodecError::OUT_OF_MEMORY)?;
    let bytes = |value: u64| usize::try_from(value).map_err(|_| CodecError::OUT_OF_MEMORY);
    Ok(Pitch { row: bytes(row)?, slice: bytes(slice)? })
}

/// The size of a compressed block.
pub(crate) fn block_bytes(format: DxgiFormat) -> u32 {
    if bits_per_pixel(format) == 4 {
        8
    } else {
        16
    }
}

/// How many mip levels an image has when each is half the one before, down to a single pixel.
pub fn full_mip_chain(width: usize, height: usize) -> usize {
    volume_mip_chain(width, height, 1)
}

/// As [`full_mip_chain`], for a volume texture.
pub(crate) fn volume_mip_chain(width: usize, height: usize, depth: usize) -> usize {
    width.max(height).max(depth).max(1).ilog2() as usize + 1
}
