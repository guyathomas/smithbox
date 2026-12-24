//! Textures as a screen shows them: RGBA with 8 bits a channel, whole, in part or as a small picture.

use std::ops::Range;

use crate::dds::Texture;
use crate::error::{CodecError, Result};
use crate::format::{is_compressed, rgba8_like};
use crate::image::Image;
use crate::{convert, decompress, resize};

/// The image with 8 bits a channel. The colours stay in the colour space they are stored in, which is what a screen shows.
pub fn to_rgba8(image: &Image) -> Result<Image> {
    let target = rgba8_like(image.format());
    match image.format() {
        format if format == target => Ok(image.clone()),
        format if is_compressed(format) => decompress(image, target),
        _ => convert(image, target),
    }
}

/// A part of the image with 8 bits a channel. It has to be inside the image. Of a compressed image only the blocks that the part
/// touches are decoded, so that a tile of a large sheet is quick.
pub fn part_to_rgba8(image: &Image, columns: Range<usize>, rows: Range<usize>) -> Result<Image> {
    let (width, height) = (image.width(), image.height());
    if columns.is_empty() || rows.is_empty() || columns.end > width || rows.end > height {
        return Err(CodecError::INVALID_ARGUMENT);
    }
    if !is_compressed(image.format()) || (columns.len(), rows.len()) == (width, height) {
        return to_rgba8(image)?.crop(columns, rows);
    }
    let blocks = |pixels: &Range<usize>| pixels.start / 4..pixels.end.div_ceil(4);
    let (across, down) = (blocks(&columns), blocks(&rows));
    let block = image.row_pitch() / width.div_ceil(4);
    let lines = image.pixels().chunks_exact(image.row_pitch()).skip(down.start).take(down.len());
    let pixels = lines.flat_map(|line| &line[across.start * block..across.end * block]).copied().collect();
    let (left, top) = (across.start * 4, down.start * 4);
    let part =
        Image::new(image.format(), (across.end * 4).min(width) - left, (down.end * 4).min(height) - top, pixels)?;
    to_rgba8(&part)?.crop(columns.start - left..columns.end - left, rows.start - top..rows.end - top)
}

/// A picture of the texture with 8 bits a channel, not larger than `size` pixels in either direction and never enlarged.
pub fn thumbnail(texture: &Texture, size: usize) -> Result<Image> {
    let (width, height) = (texture.metadata.width, texture.metadata.height);
    let scale = (size as f64 / width.max(height).max(1) as f64).min(1.0);
    let scaled = |length: usize| ((length as f64 * scale).round() as usize).max(1);
    let (small_width, small_height) = (scaled(width), scaled(height));

    // The smallest of its mip levels that is large enough, so that little has to be decoded
    let levels = texture.images.iter().filter(|image| image.width() >= small_width && image.height() >= small_height);
    let level = levels.min_by_key(|image| image.width() * image.height()).ok_or(CodecError::FAILED)?;
    let mut image = to_rgba8(level)?;
    while image.width() >= small_width * 2 && image.height() >= small_height * 2 {
        image = resize(&image, image.width() / 2, image.height() / 2)?;
    }
    if (image.width(), image.height()) != (small_width, small_height) {
        image = resize(&image, small_width, small_height)?;
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compress;
    use crate::dds::HeaderStyle;
    use crate::format::dxgi;
    use sb_assets::tpf::DxgiFormat;

    fn sample(width: usize, height: usize) -> Image {
        let pixel = |i: usize| [(i % width * 5) as u8, (i / width * 7) as u8, (i * 3) as u8, 255];
        Image::rgba8(width, height, (0..width * height).flat_map(pixel).collect()).unwrap()
    }

    #[test]
    fn a_part_is_the_same_as_that_of_the_whole() {
        for format in [dxgi::BC1_UNORM, dxgi::BC3_UNORM_SRGB, dxgi::BC7_UNORM, dxgi::R8G8B8A8_UNORM] {
            let image = sample(30, 22);
            let image = match format {
                dxgi::R8G8B8A8_UNORM => image,
                _ => compress(&image, DxgiFormat(format)).unwrap(),
            };
            let whole = to_rgba8(&image).unwrap();
            for (columns, rows) in [(0..30, 0..22), (3..9, 5..6), (27..30, 19..22), (4..8, 4..8)] {
                let part = part_to_rgba8(&image, columns.clone(), rows.clone()).unwrap();
                assert_eq!(part, whole.crop(columns, rows).unwrap(), "format {format}");
            }
            assert!(part_to_rgba8(&image, 0..31, 0..1).is_err());
            assert!(part_to_rgba8(&image, 4..4, 0..1).is_err());
        }
    }

    #[test]
    fn thumbnails_keep_the_proportions_and_arent_enlarged() {
        let texture = Texture::from_levels(vec![sample(64, 16)]).unwrap();
        assert!(texture.write_dds(HeaderStyle::Legacy).is_ok());
        let size = |image: Image| (image.width(), image.height());
        assert_eq!(size(thumbnail(&texture, 16).unwrap()), (16, 4));
        assert_eq!(size(thumbnail(&texture, 100).unwrap()), (64, 16));
        assert_eq!(size(thumbnail(&texture, 1).unwrap()), (1, 1));
    }
}
