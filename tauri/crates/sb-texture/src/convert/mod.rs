//! Converting pixels from one format to another.

mod load;
pub(crate) mod pixel;
mod store;
mod yuv;

use rayon::prelude::*;
use sb_assets::tpf::DxgiFormat;

pub(crate) use load::load_row;
pub(crate) use store::store_row;

use crate::error::{CodecError, Result};
use crate::format::{dxgi, is_compressed, is_palettized, is_planar, is_srgb, is_typeless, is_valid};
use crate::image::Image;
use pixel::{limit_number, linear_to_srgb, map_color, saturate, srgb_to_linear, Pixel};

/// The alpha above which a format with a single bit of alpha is opaque.
pub(crate) const ALPHA_THRESHOLD: f32 = 0.5;

/// Converts an image to another uncompressed format. Colours are converted between sRGB and linear if only one of the
/// formats is sRGB. Red alone becomes grey, and colours become the grey they look like.
pub fn convert(image: &Image, format: DxgiFormat) -> Result<Image> {
    if image.format() == format || !is_valid(format) {
        return Err(CodecError::INVALID_ARGUMENT);
    }
    for format in [image.format(), format] {
        if is_compressed(format) || is_planar(format) || is_palettized(format) || is_typeless(format) {
            return Err(CodecError::NOT_SUPPORTED);
        }
    }
    let mut result = Image::zeroed(format, image.width(), image.height())?;
    let (from, to) = (row_bytes(image)?, row_bytes(&result)?);
    let sources = image.pixels().par_chunks_exact(from);
    (sources.zip(result.pixels_mut().par_chunks_exact_mut(to))).try_for_each_init(
        || vec![[0.0; 4]; image.width()],
        |row, (source, out)| {
            load_row(image.format(), source, row)?;
            convert_row(image.format(), format, false, row)?;
            store_row(format, row, out, ALPHA_THRESHOLD)
        },
    )?;
    Ok(result)
}

/// The bytes of a row, which are never 0: a format whose size isn't known has no conversion.
pub(crate) fn row_bytes(image: &Image) -> Result<usize> {
    if image.row_pitch() == 0 {
        return Err(CodecError::NOT_SUPPORTED);
    }
    Ok(image.row_pitch())
}

/// What the numbers of a format mean.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Number {
    Float,
    /// From 0 to 1.
    Unorm,
    /// From -1 to 1.
    Snorm,
    Integer,
}

/// The channels of a format as bits.
const RED: u8 = 1;
const RED_GREEN: u8 = 3;
const RGB: u8 = 7;
const ALPHA: u8 = 8;
const RGBA: u8 = 15;

#[derive(Clone, Copy)]
struct Kind {
    number: Number,
    /// None for depth.
    channels: u8,
    stencil: bool,
}

impl Kind {
    fn is_depth(self) -> bool {
        self.channels == 0
    }

    fn has_alpha(self) -> bool {
        self.channels & ALPHA != 0
    }

    fn rgb(self) -> u8 {
        self.channels & RGB
    }

    /// Whether red, green and blue are light, which can be made grey.
    fn is_color(self) -> bool {
        self.number == Number::Unorm && self.rgb() == RGB
    }
}

fn kind(format: DxgiFormat) -> Option<Kind> {
    use Number::{Float, Integer, Snorm, Unorm};
    let (number, channels) = match format.0 {
        dxgi::R32G32B32A32_FLOAT
        | dxgi::R16G16B16A16_FLOAT
        | dxgi::BC6H_UF16
        | dxgi::BC6H_SF16
        | dxgi::R10G10B10_7E3_A2_FLOAT
        | dxgi::R10G10B10_6E4_A2_FLOAT => (Float, RGBA),
        dxgi::R32G32B32_FLOAT | dxgi::R11G11B10_FLOAT | dxgi::R9G9B9E5_SHAREDEXP => (Float, RGB),
        dxgi::R32G32_FLOAT | dxgi::R16G16_FLOAT => (Float, RED_GREEN),
        dxgi::R32_FLOAT | dxgi::R16_FLOAT => (Float, RED),
        dxgi::D32_FLOAT | dxgi::D32_FLOAT_S8X24_UINT => (Float, 0),

        dxgi::R16G16B16A16_UNORM
        | dxgi::R10G10B10A2_UNORM
        | dxgi::R8G8B8A8_UNORM
        | dxgi::R8G8B8A8_UNORM_SRGB
        | dxgi::BC1_UNORM
        | dxgi::BC1_UNORM_SRGB
        | dxgi::BC2_UNORM
        | dxgi::BC2_UNORM_SRGB
        | dxgi::BC3_UNORM
        | dxgi::BC3_UNORM_SRGB
        | dxgi::BC7_UNORM
        | dxgi::BC7_UNORM_SRGB
        | dxgi::B5G5R5A1_UNORM
        | dxgi::B8G8R8A8_UNORM
        | dxgi::B8G8R8A8_UNORM_SRGB
        | dxgi::R10G10B10_XR_BIAS_A2_UNORM
        | dxgi::AYUV
        | dxgi::Y410
        | dxgi::Y416
        | dxgi::B4G4R4A4_UNORM
        | dxgi::A4B4G4R4_UNORM => (Unorm, RGBA),
        dxgi::R8G8_B8G8_UNORM
        | dxgi::G8R8_G8B8_UNORM
        | dxgi::B5G6R5_UNORM
        | dxgi::B8G8R8X8_UNORM
        | dxgi::B8G8R8X8_UNORM_SRGB
        | dxgi::YUY2
        | dxgi::Y210
        | dxgi::Y216 => (Unorm, RGB),
        dxgi::R16G16_UNORM | dxgi::R8G8_UNORM | dxgi::BC5_UNORM | dxgi::R4G4_UNORM => (Unorm, RED_GREEN),
        dxgi::R16_UNORM | dxgi::R8_UNORM | dxgi::R1_UNORM | dxgi::BC4_UNORM => (Unorm, RED),
        dxgi::A8_UNORM => (Unorm, ALPHA),
        dxgi::D24_UNORM_S8_UINT | dxgi::D16_UNORM => (Unorm, 0),

        dxgi::R16G16B16A16_SNORM | dxgi::R8G8B8A8_SNORM | dxgi::R10G10B10_SNORM_A2_UNORM => (Snorm, RGBA),
        dxgi::R16G16_SNORM | dxgi::R8G8_SNORM | dxgi::BC5_SNORM => (Snorm, RED_GREEN),
        dxgi::R16_SNORM | dxgi::R8_SNORM | dxgi::BC4_SNORM => (Snorm, RED),

        dxgi::R32G32B32A32_UINT
        | dxgi::R32G32B32A32_SINT
        | dxgi::R16G16B16A16_UINT
        | dxgi::R16G16B16A16_SINT
        | dxgi::R10G10B10A2_UINT
        | dxgi::R8G8B8A8_UINT
        | dxgi::R8G8B8A8_SINT => (Integer, RGBA),
        dxgi::R32G32B32_UINT | dxgi::R32G32B32_SINT => (Integer, RGB),
        dxgi::R32G32_UINT
        | dxgi::R32G32_SINT
        | dxgi::R16G16_UINT
        | dxgi::R16G16_SINT
        | dxgi::R8G8_UINT
        | dxgi::R8G8_SINT => (Integer, RED_GREEN),
        dxgi::R32_UINT | dxgi::R32_SINT | dxgi::R16_UINT | dxgi::R16_SINT | dxgi::R8_UINT | dxgi::R8_SINT => {
            (Integer, RED)
        }
        _ => return None,
    };
    let stencil = matches!(format.0, dxgi::D32_FLOAT_S8X24_UINT | dxgi::D24_UNORM_S8_UINT);
    Some(Kind { number, channels, stencil })
}

/// Changes pixels loaded from one format to what storing them in the other expects. With `copy_red`, a format with red
/// alone gets the red of the pixels instead of their grey.
pub(crate) fn convert_row(from: DxgiFormat, to: DxgiFormat, copy_red: bool, row: &mut [Pixel]) -> Result<()> {
    let (Some(source), Some(target)) = (kind(from), kind(to)) else {
        return Err(CodecError::NOT_SUPPORTED);
    };

    if is_srgb(from) && !is_srgb(to) {
        each(row, |pixel| map_color(pixel, srgb_to_linear));
    }

    match (source.is_depth(), target.is_depth()) {
        (true, false) => each(row, |pixel| depth_to_color(source, target, pixel)),
        (false, true) => each(row, |pixel| color_to_depth(source, target, pixel)),
        (true, true) => {
            if source.number == Number::Float && target.number == Number::Unorm {
                each(row, |&[depth, stencil, blue, alpha]| [saturate(depth), stencil, blue, alpha]);
            }
        }
        (false, false) => match (source.number, target.number) {
            (Number::Snorm, Number::Unorm) => each(row, |pixel| pixel.map(|value| value * 0.5 + 0.5)),
            (Number::Float, Number::Unorm) => each(row, |pixel| pixel.map(saturate)),
            (Number::Unorm, Number::Snorm) => each(row, |pixel| pixel.map(|value| value * 2.0 - 1.0)),
            (Number::Float, Number::Snorm) => each(row, |pixel| pixel.map(|value| limit_number(value, -1.0, 1.0))),
            _ => {}
        },
    }

    if target.channels == ALPHA && !source.has_alpha() {
        if source.is_color() {
            each(row, |pixel| [gray(pixel); 4]);
        } else {
            each(row, |pixel| [pixel[0]; 4]);
        }
    } else if source.channels == ALPHA && !target.has_alpha() {
        each(row, |pixel| [pixel[3]; 4]);
    } else if source.rgb() == RED && target.rgb() == RGB {
        each(row, |&[red, _, _, alpha]| [red, red, red, alpha]);
    } else if source.rgb() == RED && target.rgb() == RED_GREEN {
        each(row, |&[red, _, blue, alpha]| [red, red, blue, alpha]);
    } else if source.is_color() && target.rgb() == RED && !copy_red {
        each(row, |pixel| {
            let gray = gray(pixel);
            [gray, gray, gray, pixel[3]]
        });
    }

    if is_srgb(to) && !is_srgb(from) {
        each(row, |pixel| map_color(pixel, linear_to_srgb));
    }
    Ok(())
}

fn gray(&[red, green, blue, _]: &Pixel) -> f32 {
    red * 0.2125 + green * 0.7154 + blue * 0.0721
}

/// Depth becomes grey and stencil becomes alpha.
fn depth_to_color(source: Kind, target: Kind, &[depth, stencil, _, alpha]: &Pixel) -> Pixel {
    let alpha = match target.number {
        _ if !source.stencil => alpha,
        Number::Unorm => limit_number(stencil, 0.0, 255.0) / 255.0,
        Number::Snorm => limit_number(stencil, 0.0, 255.0) / 255.0 * 2.0 - 1.0,
        Number::Float | Number::Integer => stencil,
    };
    let depth = match (source.number, target.number) {
        (Number::Float, Number::Unorm) => saturate(depth),
        (Number::Unorm, Number::Snorm) => depth * 2.0 - 1.0,
        (Number::Float, Number::Snorm) => limit_number(depth, -1.0, 1.0),
        _ => depth,
    };
    [depth, depth, depth, alpha]
}

/// Grey, or red if the pixels aren't light, becomes depth, and alpha becomes stencil.
fn color_to_depth(source: Kind, target: Kind, pixel: &Pixel) -> Pixel {
    let [red, green, blue, alpha] = *pixel;
    let depth = if source.is_color() { gray(pixel) } else { red };
    let depth = match (source.number, target.number) {
        (Number::Snorm, Number::Unorm) => depth * 0.5 + 0.5,
        (Number::Float, Number::Unorm) => saturate(depth),
        _ => depth,
    };
    let stencil = match source.number {
        _ if !target.stencil => green,
        Number::Unorm => alpha * 255.0,
        Number::Snorm => (alpha * 0.5 + 0.5) * 255.0,
        Number::Float | Number::Integer => alpha,
    };
    [depth, stencil, blue, alpha]
}

fn each(row: &mut [Pixel], map: impl Fn(&Pixel) -> Pixel) {
    for pixel in row {
        *pixel = map(pixel);
    }
}
