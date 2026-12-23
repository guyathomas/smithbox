//! Turning image files into DDS files that the games read.

use sb_assets::tpf::DxgiFormat;

use crate::dds::{HeaderStyle, Texture, FOUR_CC_OFFSET};
use crate::error::TextureError;
use crate::files::{decode_image_file, is_dds};
use crate::format::{dxgi, full_mip_chain, is_compressed, is_srgb};
use crate::image::Image;
use crate::{compress, convert, decompress, generate_mipmaps, resize};

/// What an image is turned into.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EncodeRequest {
    pub format: DxgiFormat,
    pub header: HeaderStyle,
    /// The FourCC to write if the header has one that means the same. Without it BC4 is called "BC4U", which many games
    /// don't know, and BC5 "ATI2", which they do.
    pub four_cc: Option<String>,
    /// How many mip levels to make, 0 for all.
    pub mip_levels: usize,
    /// The size to scale the image to. Without it, or if one of the two is 0, the image keeps its own.
    pub size: Option<(usize, usize)>,
}

/// A finished DDS file and what it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedTexture {
    pub dds: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub mip_levels: usize,
    pub format: DxgiFormat,
    /// Whether the source already was what was asked for, and so has been kept.
    pub passed_through: bool,
}

/// Encodes an image file. The extension, with its dot, tells DDS files from the others. A DDS file that already has the
/// format, size and number of mip levels is kept to the byte.
pub fn encode(source: &[u8], extension: &str, request: &EncodeRequest) -> Result<EncodedTexture, TextureError> {
    if !is_dds(extension) {
        return encode_image(decode_image_file(source)?, request);
    }
    let texture = Texture::read_dds(source).map_err(|e| TextureError(format!("Failed to read the DDS file ({e})")))?;
    let metadata = texture.metadata;
    let (width, height) = (metadata.width, metadata.height);
    let single = metadata.array_size == 1 && metadata.depth == 1;
    let same_size = wanted_size(request).is_none_or(|size| size == (width, height));
    let same_levels = metadata.mip_levels == wanted_levels(request, width, height);
    if metadata.format == request.format && same_size && same_levels && single {
        return Ok(EncodedTexture {
            dds: with_game_four_cc(source.to_vec()),
            width,
            height,
            mip_levels: metadata.mip_levels,
            format: request.format,
            passed_through: true,
        });
    }
    let top = texture.images.into_iter().next().filter(|_| single).ok_or_else(|| {
        TextureError(
            "Cubemaps, arrays and volume textures can only be imported as a DDS file already in the texture's format, \
             size and mip count"
                .into(),
        )
    })?;

    let format = top.format();
    let working = working_format(request.format);
    let top = if format == working {
        top
    } else {
        let decoded = if is_compressed(format) { decompress(&top, working) } else { convert(&top, working) };
        decoded.map_err(|e| TextureError(format!("Failed to decode the DDS file's format {} ({e})", format.0)))?
    };
    encode_working(top, request)
}

/// Encodes an RGBA image with 8 bits a channel. The colours are taken to be in the colour space of the wanted format,
/// whatever the image's format says.
pub fn encode_image(image: Image, request: &EncodeRequest) -> Result<EncodedTexture, TextureError> {
    let bytes = if is_srgb(request.format) { dxgi::R8G8B8A8_UNORM_SRGB } else { dxgi::R8G8B8A8_UNORM };
    let format = image.format();
    let mut image = image
        .reinterpret(DxgiFormat(bytes))
        .map_err(|e| TextureError(format!("Failed to encode an image of DXGI format {} ({e})", format.0)))?;
    let working = working_format(request.format);
    if image.format() != working {
        image = convert(&image, working)
            .map_err(|e| TextureError(format!("Failed to convert the image to floating point ({e})")))?;
    }
    encode_working(image, request)
}

/// The format in which images are scaled: 8 bits a channel in the colour space of the result, so that colours aren't
/// converted on the way, or floating point for results with more range than that.
fn working_format(format: DxgiFormat) -> DxgiFormat {
    DxgiFormat(match format.0 {
        dxgi::BC6H_UF16 | dxgi::BC6H_SF16 | dxgi::R16G16B16A16_FLOAT | dxgi::R32G32B32A32_FLOAT => {
            dxgi::R32G32B32A32_FLOAT
        }
        _ if is_srgb(format) => dxgi::R8G8B8A8_UNORM_SRGB,
        _ => dxgi::R8G8B8A8_UNORM,
    })
}

fn wanted_size(request: &EncodeRequest) -> Option<(usize, usize)> {
    request.size.filter(|&(width, height)| width > 0 && height > 0)
}

fn wanted_levels(request: &EncodeRequest, width: usize, height: usize) -> usize {
    if request.mip_levels == 0 {
        full_mip_chain(width, height)
    } else {
        request.mip_levels
    }
}

/// Scales and encodes an image that has the working format.
fn encode_working(mut image: Image, request: &EncodeRequest) -> Result<EncodedTexture, TextureError> {
    let format = request.format;
    if let Some((width, height)) = wanted_size(request).filter(|&size| size != (image.width(), image.height())) {
        image = resize(&image, width, height)
            .map_err(|e| TextureError(format!("Failed to resize to {width}x{height} ({e})")))?;
    }
    let (width, height) = (image.width(), image.height());
    if is_compressed(format) && !(width.is_multiple_of(4) && height.is_multiple_of(4)) {
        return Err(TextureError(format!(
            "Block compressed textures need a width and height divisible by 4 ({width}x{height})"
        )));
    }

    let mip_levels = wanted_levels(request, width, height).min(full_mip_chain(width, height));
    let mut levels =
        generate_mipmaps(image, mip_levels).map_err(|e| TextureError(format!("Failed to generate mipmaps ({e})")))?;
    if is_compressed(format) {
        levels = levels
            .iter()
            .map(|level| compress(level, format))
            .collect::<Result<_, _>>()
            .map_err(|e| TextureError(format!("Failed to compress to DXGI format {} ({e})", format.0)))?;
    } else if working_format(format) != format {
        levels = levels
            .iter()
            .map(|level| convert(level, format))
            .collect::<Result<_, _>>()
            .map_err(|e| TextureError(format!("Failed to convert to DXGI format {} ({e})", format.0)))?;
    }

    let mut dds = Texture::from_levels(levels)
        .and_then(|texture| texture.write_dds(request.header))
        .map_err(|e| TextureError(format!("Failed to write the DDS file ({e})")))?;
    if let Some(name) = request.four_cc.as_deref().filter(|_| request.header == HeaderStyle::Legacy) {
        let written = &mut dds[FOUR_CC_OFFSET..FOUR_CC_OFFSET + 4];
        if written != b"DX10" && name.len() == 4 && compression(written) == compression(name.as_bytes()) {
            written.copy_from_slice(name.as_bytes());
        }
    }
    Ok(EncodedTexture { dds: with_game_four_cc(dds), width, height, mip_levels, format, passed_through: false })
}

/// The first of the FourCCs that name the same compression.
fn compression(four_cc: &[u8]) -> &[u8] {
    match four_cc {
        b"ATI1" => b"BC4U",
        b"ATI2" => b"BC5U",
        other => other,
    }
}

/// The DDS file with BC5 called as the games call it: Elden Ring reads "ATI2", but not "BC5U", which other tools write
/// for the same data. It loses such a texture and those after it in the TPF.
pub fn with_game_four_cc(mut dds: Vec<u8>) -> Vec<u8> {
    if let Some(four_cc) = dds.get_mut(FOUR_CC_OFFSET..FOUR_CC_OFFSET + 4) {
        if four_cc == b"BC5U" {
            four_cc.copy_from_slice(b"ATI2");
        }
    }
    dds
}
