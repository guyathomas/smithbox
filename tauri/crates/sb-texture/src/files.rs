//! Image files, read and written as the C# application does it with ImageSharp.

use std::io::Cursor;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::webp::WebPEncoder;
use image::codecs::{bmp::BmpEncoder, jpeg::JpegEncoder, tga::TgaEncoder, tiff::TiffEncoder};
use image::{DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, ImageReader, ImageResult, Limits};

use crate::compress::uncompressed;
use crate::dds::{HeaderStyle, Texture};
use crate::error::TextureError;
use crate::format::rgba8_like;
use crate::image::{Image, MAX_SIZE};
use crate::targa::{self, is_targa};
use crate::tiff;

/// The quality ImageSharp writes JPEG files with.
const JPEG_QUALITY: u8 = 75;
/// Hardly larger files than with the usual 6, in a third of the time.
const PNG_LEVEL: CompressionType = CompressionType::Level(3);

/// A kind of file that a texture can be exported as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Dds,
    Png,
    Bmp,
    Tga,
    Tiff,
    Jpeg,
    Webp,
}

impl ExportFormat {
    /// All of them, in the order they are offered.
    pub const ALL: [Self; 7] = [Self::Dds, Self::Png, Self::Bmp, Self::Tga, Self::Tiff, Self::Jpeg, Self::Webp];

    /// What the file's name ends with, with the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Dds => ".dds",
            Self::Png => ".png",
            Self::Bmp => ".bmp",
            Self::Tga => ".tga",
            Self::Tiff => ".tiff",
            Self::Jpeg => ".jpeg",
            Self::Webp => ".webp",
        }
    }
}

/// What the names of files that can be imported end with, without the dot, for dialogs that open files.
pub const IMAGE_EXTENSIONS: [&str; 9] = ["dds", "png", "tga", "tif", "tiff", "bmp", "jpg", "jpeg", "webp"];

/// Whether the name ends as one of the files that can be imported does.
pub fn is_image_file(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| IMAGE_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(extension)))
}

/// Reads the first image of a DDS file as RGBA with 8 bits a channel. The colours stay in the colour space they are
/// stored in, so the pixels of an sRGB texture are sRGB as well, and the image's format says so.
pub fn decode_dds(dds: &[u8]) -> Result<Image, TextureError> {
    let texture = Texture::read_dds(dds).map_err(|e| TextureError(format!("Failed to read DDS ({e})")))?;
    let image = texture.images.into_iter().next().ok_or_else(|| TextureError("DDS has no image".into()))?;
    let format = image.format();
    uncompressed(image, rgba8_like(format))
        .map_err(|e| TextureError(format!("Failed to decode DDS format {} ({e})", format.0)))
}

/// Reads a PNG, TGA, TIFF, BMP, JPEG or WEBP file as RGBA with 8 bits a channel. The content says which one it is.
pub fn decode_image_file(file: &[u8]) -> Result<Image, TextureError> {
    let failed = |error: String| TextureError(format!("Failed to read the image ({error})"));
    let format = match image::guess_format(file) {
        Ok(format) => format,
        Err(_) if is_targa(file) => return targa::decode(file).map_err(|e| failed(e.into())),
        Err(e) => return Err(failed(e.to_string())),
    };
    let mut pixels = match format {
        ImageFormat::Tiff => tiff::decode(file).map_err(failed)?,
        _ => decode(file, format).map_err(|e| failed(e.to_string()))?.into_rgba8(),
    };
    if format == ImageFormat::Bmp {
        restore_bitmap_alpha(file, &mut pixels);
    }
    let (width, height) = (pixels.width() as usize, pixels.height() as usize);
    Image::rgba8(width, height, pixels.into_raw())
        .map_err(|e| TextureError(format!("Failed to allocate a {width}x{height} image ({e})")))
}

/// The width and height of an image file of any kind. Most say it at their start, so that this is quicker than reading it.
pub fn image_file_size(file: &[u8], extension: &str) -> Result<(usize, usize), TextureError> {
    let is_plain = |format: &ImageFormat| *format != ImageFormat::Tiff;
    if let Some(format) = image::guess_format(file).ok().filter(is_plain).filter(|_| !is_dds(extension)) {
        if let Ok((width, height)) = ImageReader::with_format(Cursor::new(file), format).into_dimensions() {
            return Ok((width as usize, height as usize));
        }
    }
    decode_any(file, extension).map(|image| (image.width(), image.height()))
}

/// Reads a file of either kind. The extension only tells DDS files from the others.
pub(crate) fn decode_any(file: &[u8], extension: &str) -> Result<Image, TextureError> {
    if is_dds(extension) {
        decode_dds(file)
    } else {
        decode_image_file(file)
    }
}

/// Whether the extension, with its dot, is that of a DDS file.
pub(crate) fn is_dds(extension: &str) -> bool {
    extension.eq_ignore_ascii_case(".dds")
}

pub(crate) fn decode(file: &[u8], format: ImageFormat) -> ImageResult<DynamicImage> {
    let mut reader = ImageReader::with_format(Cursor::new(file), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIZE as u32);
    limits.max_image_height = Some(MAX_SIZE as u32);
    // The largest image with 16 bits a channel
    limits.max_alloc = Some((MAX_SIZE * MAX_SIZE * 8) as u64);
    reader.limits(limits);
    reader.decode()
}

/// Bitmaps with 32 bits a pixel have a byte that usually means nothing, but some programs write alpha there. It counts
/// as alpha unless it is 0 in every pixel.
fn restore_bitmap_alpha(file: &[u8], pixels: &mut image::RgbaImage) {
    const PLAIN: [u8; 4] = [0; 4];
    let Some(header) = file.first_chunk::<54>() else {
        return;
    };
    if header[0x1C..0x1E] != [32, 0] || header[0x1E..0x22] != PLAIN {
        return;
    }
    let word = |at: usize| u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
    let row_bytes = pixels.width() as usize * 4;
    let Some(stored) = file.get(word(0x0A) as usize..).filter(|stored| stored.len() >= pixels.as_raw().len()) else {
        return;
    };
    let stored = &stored[..pixels.as_raw().len()];
    if stored.iter().skip(3).step_by(4).all(|&alpha| alpha == 0) {
        return;
    }
    let from_top = (word(0x16) as i32) < 0;
    let last = pixels.height() as usize - 1;
    for (y, row) in pixels.chunks_exact_mut(row_bytes).enumerate() {
        let from = (if from_top { y } else { last - y }) * row_bytes;
        for (pixel, stored) in row.as_chunks_mut::<4>().0.iter_mut().zip(stored[from..].as_chunks::<4>().0) {
            pixel[3] = stored[3];
        }
    }
}

/// The bytes of a texture, given as a DDS file, in the wanted format. A DDS file stays as it is.
pub fn export(dds: &[u8], format: ExportFormat) -> Result<Vec<u8>, TextureError> {
    if format == ExportFormat::Dds {
        return Ok(dds.to_vec());
    }
    write_image_file(&decode_dds(dds)?, format)
}

/// Writes an RGBA image with 8 bits a channel. As with ImageSharp, only PNG and WEBP files get the alpha: the others
/// have the colours alone, also those of transparent pixels.
pub fn write_image_file(image: &Image, format: ExportFormat) -> Result<Vec<u8>, TextureError> {
    let failed = |error: String| TextureError(format!("Failed to write the image ({error})"));
    if image.format() != rgba8_like(image.format()) {
        return Err(failed(format!("DXGI format {}", image.format().0)));
    }
    let mut file = Vec::new();
    let out = Cursor::new(&mut file);
    let result = match format {
        ExportFormat::Dds => {
            let texture = Texture::from_levels(vec![image.clone()]);
            return texture.and_then(|t| t.write_dds(HeaderStyle::Legacy)).map_err(|e| failed(e.to_string()));
        }
        ExportFormat::Png => write(PngEncoder::new_with_quality(out, PNG_LEVEL, FilterType::Adaptive), image, true),
        ExportFormat::Webp => write(WebPEncoder::new_lossless(out), image, true),
        ExportFormat::Bmp => write(BmpEncoder::new(&mut { out }), image, false),
        ExportFormat::Tga => write(TgaEncoder::new(out), image, false),
        ExportFormat::Tiff => write(TiffEncoder::new(out), image, false),
        ExportFormat::Jpeg => write(JpegEncoder::new_with_quality(out, JPEG_QUALITY), image, false),
    };
    result.map_err(|e| failed(e.to_string()))?;
    Ok(file)
}

fn write(encoder: impl ImageEncoder, image: &Image, alpha: bool) -> ImageResult<()> {
    let (width, height) = (image.width() as u32, image.height() as u32);
    if alpha {
        return encoder.write_image(image.pixels(), width, height, ExtendedColorType::Rgba8);
    }
    let colors: Vec<u8> =
        image.pixels().as_chunks::<4>().0.iter().flat_map(|[red, green, blue, _]| [*red, *green, *blue]).collect();
    encoder.write_image(&colors, width, height, ExtendedColorType::Rgb8)
}
