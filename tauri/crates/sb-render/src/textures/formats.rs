use std::sync::Arc;

use sb_assets::tpf::{Dds, PixelFormat, Platform, Texture};
use wgpu::TextureFormat;

use super::{NotShown, TextureError};

/// TPF formats that tell what a DDS header can't: BC7 with colours, and BC1 without, for normal maps
const SRGB_BC7: u8 = 38;
const LINEAR_BC1: u8 = 108;
/// 24 bits to the header of a DDS, but 32 in the data
const PS3_ARGB: u8 = 10;

/// What must be done to the pixels of a file before they are those of the format
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Change {
    None,
    /// The fourth byte is padding
    OpaqueAlpha,
    ArgbToRgba,
    /// wgpu has no format of 16 bits per pixel with alpha
    Bgr5A1ToRgba8,
}

pub(super) fn of_dds(dds: &Dds, texture: &Texture) -> Result<(TextureFormat, Change), TextureError> {
    let pixels = &dds.ddspf;
    let is_rgb = pixels.dw_flags & PixelFormat::DDPF_RGB != 0;
    let is_ps3_argb =
        texture.platform == Platform::Ps3 && texture.format == PS3_ARGB && is_rgb && pixels.dw_rgb_bit_count == 24;

    if let Some(header) = &dds.header10 {
        let (format, change) = of_dxgi(header.dxgi_format.0)?;
        let format = match format {
            TextureFormat::Bc7RgbaUnorm if texture.format == SRGB_BC7 => TextureFormat::Bc7RgbaUnormSrgb,
            format => format,
        };
        return Ok((format, if is_ps3_argb { Change::ArgbToRgba } else { change }));
    }
    if is_ps3_argb {
        return Ok((TextureFormat::Rgba8UnormSrgb, Change::ArgbToRgba));
    }
    if is_rgb && pixels.dw_rgb_bit_count == 32 {
        let is_bgra = pixels.dw_r_bit_mask == 0x00FF_0000;
        let format = if is_bgra { TextureFormat::Bgra8UnormSrgb } else { TextureFormat::Rgba8UnormSrgb };
        let has_alpha = pixels.dw_flags & PixelFormat::DDPF_ALPHAPIXELS != 0 && pixels.dw_a_bit_mask != 0;
        return Ok((
            if is_vertex_animation(&texture.name) { format.remove_srgb_suffix() } else { format },
            if has_alpha { Change::None } else { Change::OpaqueAlpha },
        ));
    }
    if pixels.dw_flags == PixelFormat::DDPF_RGB && pixels.dw_rgb_bit_count == 24 {
        return Err(NotShown::Rgb24.into());
    }
    let format = match pixels.dw_four_cc.as_str() {
        "DXT1" if texture.format == LINEAR_BC1 => TextureFormat::Bc1RgbaUnorm,
        "DXT1" => TextureFormat::Bc1RgbaUnormSrgb,
        "DXT3" => TextureFormat::Bc2RgbaUnormSrgb,
        "DXT5" => TextureFormat::Bc3RgbaUnormSrgb,
        "ATI1" | "BC4U" => TextureFormat::Bc4RUnorm,
        "ATI2" => TextureFormat::Bc5RgUnorm,
        "q\0\0\0" => TextureFormat::Rgba16Float,
        other => return Err(TextureError::UnknownFormat(format!("FourCC {other:?}, flags {:#X}", pixels.dw_flags))),
    };
    Ok((format, Change::None))
}

/// By the number of a DXGI format. Those without a type count as linear.
pub(super) fn of_dxgi(number: u32) -> Result<(TextureFormat, Change), TextureError> {
    let format = match number {
        // The C# leaves them out because it can't read those of Bloodborne, but does it on every platform
        10 => return Err(NotShown::HalfFloats.into()),
        27 | 28 => TextureFormat::Rgba8Unorm,
        29 => TextureFormat::Rgba8UnormSrgb,
        70 | 71 => TextureFormat::Bc1RgbaUnorm,
        72 => TextureFormat::Bc1RgbaUnormSrgb,
        73 | 74 => TextureFormat::Bc2RgbaUnorm,
        75 => TextureFormat::Bc2RgbaUnormSrgb,
        76 | 77 => TextureFormat::Bc3RgbaUnorm,
        78 => TextureFormat::Bc3RgbaUnormSrgb,
        79 | 80 => TextureFormat::Bc4RUnorm,
        81 => TextureFormat::Bc4RSnorm,
        82 | 83 => TextureFormat::Bc5RgUnorm,
        84 => TextureFormat::Bc5RgSnorm,
        86 => return Ok((TextureFormat::Rgba8Unorm, Change::Bgr5A1ToRgba8)),
        87 | 88 | 90 | 92 => TextureFormat::Bgra8Unorm,
        91 | 93 => TextureFormat::Bgra8UnormSrgb,
        94 | 95 => TextureFormat::Bc6hRgbUfloat,
        96 => TextureFormat::Bc6hRgbFloat,
        97 | 98 => TextureFormat::Bc7RgbaUnorm,
        99 => TextureFormat::Bc7RgbaUnormSrgb,
        _ => return Err(TextureError::UnknownFormat(format!("DXGI format {number}"))),
    };
    Ok((format, Change::None))
}

/// Whether a texture holds the positions (`_vat`) or normals (`_van`) of an animation instead of colours
pub(super) fn is_vertex_animation(name: &str) -> bool {
    let end = name.as_bytes().last_chunk::<4>();
    end.is_some_and(|end| end.eq_ignore_ascii_case(b"_vat") || end.eq_ignore_ascii_case(b"_van"))
}

impl Change {
    /// A format whose pixels are as large as those of the file
    pub(super) fn format_before(self, format: TextureFormat) -> TextureFormat {
        if self == Self::Bgr5A1ToRgba8 {
            TextureFormat::Rg8Unorm
        } else {
            format
        }
    }

    /// The bytes from `start` on, changed. Returns where they start then.
    pub(super) fn apply(self, mut bytes: Arc<[u8]>, start: usize) -> (Arc<[u8]>, usize) {
        if self == Self::None {
            return (bytes, start);
        }
        if self == Self::Bgr5A1ToRgba8 {
            let pixels = bytes.get(start..).unwrap_or_default().as_chunks().0;
            return (pixels.iter().flat_map(|&pixel| bgr5a1_to_rgba8(pixel)).collect(), 0);
        }
        // Copies them if the TPF still holds them, as it does on PC
        let pixels = Arc::make_mut(&mut bytes).get_mut(start..).unwrap_or_default();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            match self {
                Self::OpaqueAlpha => pixel[3] = 0xFF,
                _ => pixel.rotate_left(1),
            }
        }
        (bytes, start)
    }
}

fn bgr5a1_to_rgba8(pixel: [u8; 2]) -> [u8; 4] {
    let pixel = u16::from_le_bytes(pixel);
    // As a card widens them: 31 becomes 255
    let channel = |shift: u32| {
        let value = (pixel >> shift & 0x1F) as u8;
        value << 3 | value >> 2
    };
    [channel(10), channel(5), channel(0), if pixel >> 15 == 0 { 0 } else { 0xFF }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_of_16_bits_become_rgba() {
        let pixels: Vec<u8> =
            [0x7C00u16, 0x03E0, 0x801F, 0xFFFF, 0x4210].iter().flat_map(|p| p.to_le_bytes()).collect();
        // A byte too many, as at the end of a file
        let bytes: Arc<[u8]> = [&[9], pixels.as_slice(), &[9]].concat().into();
        let (bytes, start) = Change::Bgr5A1ToRgba8.apply(bytes, 1);
        assert_eq!(start, 0);
        let expected = [[255, 0, 0, 0], [0, 255, 0, 0], [0, 0, 255, 255], [255; 4], [132, 132, 132, 0]];
        assert_eq!(bytes.as_chunks().0, expected);
    }
}
