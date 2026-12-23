//! The pixel formats of old DDS files, which name them by a FourCC or by the bits of each channel.

use sb_assets::tpf::DxgiFormat;

use super::PixelFormat;
use crate::format::{dxgi, make_srgb};

pub(super) const FOUR_CC: u32 = 0x4;
const ALPHA: u32 = 0x2;
const PALETTE: u32 = 0x20;
const PALETTE_ALPHA: u32 = 0x21;
const RGB: u32 = 0x40;
const RGBA: u32 = 0x41;
const LUMINANCE: u32 = 0x2_0000;
const LUMINANCE_ALPHA: u32 = 0x2_0001;
const BUMP_LUMINANCE: u32 = 0x4_0000;
const BUMP: u32 = 0x8_0000;
const BUMP_ALPHA: u32 = 0x8_0001;
/// Flags of NVIDIA's old texture tools, which aren't part of the format.
const NVIDIA_SRGB: u32 = 0x4000_0000;
const NVIDIA_FLAGS: u32 = 0xC000_0000;
const PALETTE_BYTES: usize = 256 * 4;

/// How pixels are stored where that isn't how the format has them in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Storage {
    /// As in memory.
    Plain,
    /// As in memory, but the bits of alpha, at the end of each pixel, mean nothing and are set.
    NoAlpha {
        pixel_bytes: usize,
        bits: u8,
    },
    /// Red and blue of 10 bits are swapped.
    SwappedRgb10,
    /// Each brightness comes after a colour instead of before it.
    Uyvy,
    Bgr8,
    Rgb332,
    Argb8332,
    Palette8,
    Palette8Alpha8,
    Alpha4Luminance4,
    /// Two signed channels and an unsigned one of brightness.
    L6V5U5,
    X8L8V8U8,
    A2W10V10U10,
}

impl Storage {
    /// Bits of a pixel, if not as many as in memory.
    pub fn bits(self) -> Option<u32> {
        match self {
            Self::Bgr8 => Some(24),
            Self::Argb8332 | Self::Palette8Alpha8 | Self::L6V5U5 => Some(16),
            Self::Rgb332 | Self::Palette8 | Self::Alpha4Luminance4 => Some(8),
            _ => None,
        }
    }

    /// Splits what follows the header into the palette, if there is one, and the pixels.
    pub fn split_palette(self, bytes: &[u8]) -> Option<(&[u8], &[u8])> {
        match self {
            Self::Palette8 | Self::Palette8Alpha8 => bytes.split_at_checked(PALETTE_BYTES),
            _ => Some((&[], bytes)),
        }
    }

    /// Converts a row of the file to a row in memory.
    pub fn convert_row(self, source: &[u8], row: &mut [u8], palette: &[u8]) {
        match self {
            Self::Plain => row.copy_from_slice(source),
            Self::NoAlpha { pixel_bytes, bits } => {
                row.copy_from_slice(source);
                for alpha in row[pixel_bytes - 1..].iter_mut().step_by(pixel_bytes) {
                    *alpha |= bits;
                }
            }
            Self::SwappedRgb10 => map_words(source, row, |pixel| {
                (pixel & 0xC00F_FC00) | ((pixel & 0x3FF0_0000) >> 20) | ((pixel & 0x3FF) << 20)
            }),
            Self::Uyvy => map(source, row, |[u, y, v, next_y]| [y, u, next_y, v]),
            Self::Bgr8 => map(source, row, |[blue, green, red]| [red, green, blue, 255]),
            Self::Rgb332 => map(source, row, |[pixel]| {
                let pixel = u16::from(pixel);
                let red = ((pixel & 0xE0) << 8) | ((pixel & 0xC0) << 5);
                let green = ((pixel & 0x1C) << 6) | ((pixel & 0x1C) << 3);
                let blue = ((pixel & 3) << 3) | ((pixel & 3) << 1) | ((pixel & 2) >> 1);
                (red | green | blue).to_le_bytes()
            }),
            Self::Argb8332 => map(source, row, |[color, alpha]| {
                let red = (color & 0xE0) | ((color & 0xE0) >> 3) | ((color & 0xC0) >> 6);
                let green = ((color & 0x1C) << 3) | (color & 0x1C) | ((color & 0x18) >> 3);
                [red, green, (color & 3) * 0x55, alpha]
            }),
            Self::Palette8 => map(source, row, |[index]| palette_entry(palette, index)),
            Self::Palette8Alpha8 => map(source, row, |[index, alpha]| {
                let [red, green, blue, unused] = palette_entry(palette, index);
                [red, green, blue, unused | alpha]
            }),
            Self::Alpha4Luminance4 => map(source, row, |[pixel]| [(pixel & 0xF) * 0x11, pixel]),
            Self::L6V5U5 => map(source, row, |pixel| {
                let pixel = u16::from_le_bytes(pixel);
                let light = ((pixel & 0xFC00) >> 8) | (pixel >> 14);
                // Flipping the sign bit makes the signed channels unsigned.
                let unsigned = |bits: u16| {
                    let value = (bits & 0x1F) ^ 0x10;
                    ((value << 3) | (value >> 2)) as u8
                };
                [light as u8, unsigned(pixel), unsigned(pixel >> 5), 255]
            }),
            Self::X8L8V8U8 => map(source, row, |[u, v, light, _]| [light, u ^ 0x80, v ^ 0x80, 255]),
            Self::A2W10V10U10 => map_words(source, row, |pixel| pixel ^ 0x2008_0200),
        }
    }
}

fn palette_entry(palette: &[u8], index: u8) -> [u8; 4] {
    palette.as_chunks::<4>().0[usize::from(index)]
}

fn map<const N: usize, const M: usize>(source: &[u8], row: &mut [u8], map: impl Fn([u8; N]) -> [u8; M]) {
    for (pixel, out) in source.as_chunks::<N>().0.iter().zip(row.as_chunks_mut::<M>().0) {
        *out = map(*pixel);
    }
}

fn map_words(source: &[u8], row: &mut [u8], word: impl Fn(u32) -> u32) {
    map(source, row, |pixel| word(u32::from_le_bytes(pixel)).to_le_bytes());
}

/// What the pixel format of a header stands for.
pub(super) struct Found {
    pub format: DxgiFormat,
    pub storage: Storage,
    pub premultiplied: bool,
}

/// Finds the format of a header without the Direct3D 10 extension.
pub(super) fn find(pixels: &PixelFormat, nvidia_tools: bool) -> Option<Found> {
    let flags = if nvidia_tools { pixels.flags & !NVIDIA_FLAGS } else { pixels.flags };
    let (format, storage, premultiplied) = if flags & FOUR_CC != 0 {
        FOUR_CCS.iter().find(|entry| u32::from_le_bytes(*entry.0) == pixels.four_cc).map(|&(name, format)| {
            let storage = if name == b"UYVY" { Storage::Uyvy } else { Storage::Plain };
            (format, storage, matches!(name, b"DXT2" | b"DXT4"))
        })?
    } else {
        MASKS
            .iter()
            .find(|(entry, ..)| entry.flags == flags && entry.bits == pixels.bits && same_masks(entry, pixels))
            .map(|&(_, format, storage)| (format, storage, false))?
    };
    let format = DxgiFormat(format);
    let srgb = nvidia_tools && pixels.flags & NVIDIA_SRGB != 0;
    Some(Found { format: if srgb { make_srgb(format) } else { format }, storage, premultiplied })
}

/// Compares the channels that the kind of format has. Files are careless with the others.
fn same_masks(entry: &PixelFormat, pixels: &PixelFormat) -> bool {
    let red = entry.red == pixels.red;
    let alpha = entry.alpha == pixels.alpha;
    let color = red && entry.green == pixels.green && entry.blue == pixels.blue;
    match entry.flags {
        PALETTE | PALETTE_ALPHA => true,
        ALPHA => alpha,
        LUMINANCE | BUMP => red,
        LUMINANCE_ALPHA | BUMP_ALPHA => red && alpha,
        RGBA => color && alpha,
        _ => color,
    }
}

/// The pixel format to write for a format, or `None` if only the Direct3D 10 extension can say it.
pub(super) fn describe(format: DxgiFormat, premultiplied: bool) -> Option<PixelFormat> {
    let name =
        |name: &[u8; 4]| PixelFormat { flags: FOUR_CC, four_cc: u32::from_le_bytes(*name), ..Default::default() };
    match format.0 {
        dxgi::BC2_UNORM if premultiplied => Some(name(b"DXT2")),
        dxgi::BC3_UNORM if premultiplied => Some(name(b"DXT4")),
        // The masks for it have been written the wrong way round for so long that readers can't tell.
        dxgi::R10G10B10A2_UNORM | dxgi::BC6H_UF16 | dxgi::BC7_UNORM => None,
        wanted => (FOUR_CCS.iter())
            .find(|entry| entry.1 == wanted && !matches!(entry.0, b"DXT2" | b"DXT4"))
            .map(|entry| name(entry.0))
            .or_else(|| {
                let entry = MASKS.iter().find(|entry| entry.1 == wanted && entry.2 == Storage::Plain)?;
                Some(entry.0)
            }),
    }
}

/// A format of old Direct3D, which files write as a number in place of four letters.
const fn number(value: u8) -> [u8; 4] {
    [value, 0, 0, 0]
}

/// The first name of a format is the one that is written.
const FOUR_CCS: [(&[u8; 4], u32); 38] = [
    (b"DXT1", dxgi::BC1_UNORM),
    (b"DXT3", dxgi::BC2_UNORM),
    (b"DXT5", dxgi::BC3_UNORM),
    (b"DXT2", dxgi::BC2_UNORM),
    (b"DXT4", dxgi::BC3_UNORM),
    // Forms of DXT5 with channels in other places. They are given as they are.
    (b"A2D5", dxgi::BC3_UNORM),
    (b"xGBR", dxgi::BC3_UNORM),
    (b"RxBG", dxgi::BC3_UNORM),
    (b"RBxG", dxgi::BC3_UNORM),
    (b"xRBG", dxgi::BC3_UNORM),
    (b"RGxB", dxgi::BC3_UNORM),
    (b"xGxR", dxgi::BC3_UNORM),
    (b"GXRB", dxgi::BC3_UNORM),
    (b"GRXB", dxgi::BC3_UNORM),
    (b"RXGB", dxgi::BC3_UNORM),
    (b"BRGX", dxgi::BC3_UNORM),
    (b"BC4U", dxgi::BC4_UNORM),
    (b"BC4S", dxgi::BC4_SNORM),
    (b"BC5U", dxgi::BC5_UNORM),
    (b"BC5S", dxgi::BC5_SNORM),
    (b"ATI1", dxgi::BC4_UNORM),
    (b"ATI2", dxgi::BC5_UNORM),
    (b"A2XY", dxgi::BC5_UNORM),
    (b"BC6H", dxgi::BC6H_UF16),
    (b"BC7L", dxgi::BC7_UNORM),
    (b"BC7\0", dxgi::BC7_UNORM),
    (b"RGBG", dxgi::R8G8_B8G8_UNORM),
    (b"GRGB", dxgi::G8R8_G8B8_UNORM),
    (&number(36), dxgi::R16G16B16A16_UNORM),
    (&number(110), dxgi::R16G16B16A16_SNORM),
    (&number(111), dxgi::R16_FLOAT),
    (&number(112), dxgi::R16G16_FLOAT),
    (&number(113), dxgi::R16G16B16A16_FLOAT),
    (&number(114), dxgi::R32_FLOAT),
    (&number(115), dxgi::R32G32_FLOAT),
    (&number(116), dxgi::R32G32B32A32_FLOAT),
    (b"YUY2", dxgi::YUY2),
    (b"UYVY", dxgi::YUY2),
];

const fn masks(flags: u32, bits: u32, red: u32, green: u32, blue: u32, alpha: u32) -> PixelFormat {
    PixelFormat { flags, four_cc: 0, bits, red, green, blue, alpha }
}

const NO_ALPHA_8: Storage = Storage::NoAlpha { pixel_bytes: 4, bits: 0xFF };
const NO_ALPHA_1: Storage = Storage::NoAlpha { pixel_bytes: 2, bits: 0x80 };
const NO_ALPHA_4: Storage = Storage::NoAlpha { pixel_bytes: 2, bits: 0xF0 };

/// The first plain entry of a format is the one that is written.
#[rustfmt::skip]
const MASKS: [(PixelFormat, u32, Storage); 33] = [
    (masks(RGBA, 32, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000), dxgi::B8G8R8A8_UNORM, Storage::Plain),
    (masks(RGB, 32, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0), dxgi::B8G8R8X8_UNORM, Storage::Plain),
    (masks(RGBA, 32, 0x0000_00FF, 0x0000_FF00, 0x00FF_0000, 0xFF00_0000), dxgi::R8G8B8A8_UNORM, Storage::Plain),
    (masks(RGB, 32, 0x0000_00FF, 0x0000_FF00, 0x00FF_0000, 0), dxgi::R8G8B8A8_UNORM, NO_ALPHA_8),
    (masks(RGB, 32, 0x0000_FFFF, 0xFFFF_0000, 0, 0), dxgi::R16G16_UNORM, Storage::Plain),
    (masks(RGBA, 32, 0x0000_03FF, 0x000F_FC00, 0x3FF0_0000, 0xC000_0000),
        dxgi::R10G10B10A2_UNORM, Storage::SwappedRgb10),
    (masks(RGBA, 32, 0x3FF0_0000, 0x000F_FC00, 0x0000_03FF, 0xC000_0000), dxgi::R10G10B10A2_UNORM, Storage::Plain),
    (masks(RGB, 24, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0), dxgi::R8G8B8A8_UNORM, Storage::Bgr8),
    (masks(RGB, 16, 0xF800, 0x07E0, 0x001F, 0), dxgi::B5G6R5_UNORM, Storage::Plain),
    (masks(RGBA, 16, 0x7C00, 0x03E0, 0x001F, 0x8000), dxgi::B5G5R5A1_UNORM, Storage::Plain),
    (masks(RGB, 16, 0x7C00, 0x03E0, 0x001F, 0), dxgi::B5G5R5A1_UNORM, NO_ALPHA_1),
    (masks(RGBA, 16, 0x00E0, 0x001C, 0x0003, 0xFF00), dxgi::R8G8B8A8_UNORM, Storage::Argb8332),
    (masks(RGB, 8, 0xE0, 0x1C, 0x03, 0), dxgi::B5G6R5_UNORM, Storage::Rgb332),
    (masks(LUMINANCE, 8, 0xFF, 0, 0, 0), dxgi::R8_UNORM, Storage::Plain),
    (masks(LUMINANCE, 16, 0xFFFF, 0, 0, 0), dxgi::R16_UNORM, Storage::Plain),
    (masks(LUMINANCE_ALPHA, 16, 0x00FF, 0, 0, 0xFF00), dxgi::R8G8_UNORM, Storage::Plain),
    (masks(LUMINANCE_ALPHA, 8, 0x00FF, 0, 0, 0xFF00), dxgi::R8G8_UNORM, Storage::Plain),
    // The first versions of NVIDIA's tools wrote brightness as red.
    (masks(RGB, 8, 0xFF, 0, 0, 0), dxgi::R8_UNORM, Storage::Plain),
    (masks(RGB, 16, 0xFFFF, 0, 0, 0), dxgi::R16_UNORM, Storage::Plain),
    (masks(RGBA, 16, 0x00FF, 0, 0, 0xFF00), dxgi::R8G8_UNORM, Storage::Plain),
    (masks(ALPHA, 8, 0, 0, 0, 0xFF), dxgi::A8_UNORM, Storage::Plain),
    (masks(RGB, 32, 0xFFFF_FFFF, 0, 0, 0), dxgi::R32_FLOAT, Storage::Plain),
    (masks(PALETTE_ALPHA, 16, 0, 0, 0, 0xFF00), dxgi::R8G8B8A8_UNORM, Storage::Palette8Alpha8),
    (masks(PALETTE, 8, 0, 0, 0, 0), dxgi::R8G8B8A8_UNORM, Storage::Palette8),
    (masks(RGBA, 16, 0x0F00, 0x00F0, 0x000F, 0xF000), dxgi::B4G4R4A4_UNORM, Storage::Plain),
    (masks(RGB, 16, 0x0F00, 0x00F0, 0x000F, 0), dxgi::B4G4R4A4_UNORM, NO_ALPHA_4),
    (masks(LUMINANCE_ALPHA, 8, 0x0F, 0, 0, 0xF0), dxgi::B4G4R4A4_UNORM, Storage::Alpha4Luminance4),
    (masks(BUMP, 16, 0x00FF, 0xFF00, 0, 0), dxgi::R8G8_SNORM, Storage::Plain),
    (masks(BUMP, 32, 0x0000_00FF, 0x0000_FF00, 0x00FF_0000, 0xFF00_0000), dxgi::R8G8B8A8_SNORM, Storage::Plain),
    (masks(BUMP, 32, 0x0000_FFFF, 0xFFFF_0000, 0, 0), dxgi::R16G16_SNORM, Storage::Plain),
    (masks(BUMP_LUMINANCE, 16, 0x001F, 0x03E0, 0xFC00, 0), dxgi::R8G8B8A8_UNORM, Storage::L6V5U5),
    (masks(BUMP_LUMINANCE, 32, 0x0000_00FF, 0x0000_FF00, 0x00FF_0000, 0), dxgi::R8G8B8A8_UNORM, Storage::X8L8V8U8),
    (masks(BUMP_ALPHA, 32, 0x3FF0_0000, 0x000F_FC00, 0x0000_03FF, 0xC000_0000),
        dxgi::R10G10B10A2_UNORM, Storage::A2W10V10U10),
];
