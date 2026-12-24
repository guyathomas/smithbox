//! Reading TIFF files. The `image` crate does most of it, but drops alpha that the file doesn't call by this name,
//! leaves colours multiplied by their alpha, and knows no palettes. The tags at the start of the file say what it is.

use std::borrow::Cow;
use std::ops::Range;

use image::{DynamicImage, ImageFormat, RgbaImage};

use crate::files::decode as decode_with_image;
use crate::image::MAX_SIZE;
use crate::resample::store;

const WIDTH: usize = 256;
const HEIGHT: usize = 257;
const BITS_PER_CHANNEL: usize = 258;
const PHOTOMETRIC: usize = 262;
const BLACK_IS_ZERO: usize = 1;
const PALETTE_COLOR: usize = 3;
const PLANES: usize = 284;
const COLORS: usize = 320;
const TILES: usize = 324;
const EXTRA_CHANNEL: usize = 338;
const PREMULTIPLIED_ALPHA: usize = 1;
const ALPHA: usize = 2;

/// Reads the first image of a TIFF file as RGBA with 8 bits a channel.
pub(crate) fn decode(file: &[u8]) -> Result<RgbaImage, String> {
    // The `tiff` crate calculates with any size before it is limited, and takes the wrong size for some tiles of images
    // with their channels apart. It panics in both cases
    if [WIDTH, HEIGHT].iter().any(|&name| value(file, name).is_none_or(|size| size > MAX_SIZE)) {
        return Err("the image has no size or is too large".into());
    }
    if find(file, TILES).is_some() && find(file, PLANES).is_some() && value(file, PLANES) != Some(1) {
        return Err("TIFF files with a tile for each channel aren't supported".into());
    }

    let mut changed = Cow::Borrowed(file);
    let extra = value(file, EXTRA_CHANNEL);
    if extra.is_some_and(|extra| extra != PREMULTIPLIED_ALPHA) {
        // Many programs say that they don't know what the fourth channel is
        set_value(changed.to_mut(), EXTRA_CHANNEL, ALPHA);
    }
    let palette = (value(file, PHOTOMETRIC) == Some(PALETTE_COLOR) && value(file, BITS_PER_CHANNEL) == Some(8))
        .then(|| read_palette(file).ok_or("the palette is too short"))
        .transpose()?;
    if palette.is_some() {
        // As a grey image, the brightness of a pixel is the number of its colour
        set_value(changed.to_mut(), PHOTOMETRIC, BLACK_IS_ZERO);
    }

    let image = decode_with_image(&changed, ImageFormat::Tiff).map_err(|e| e.to_string())?;
    if let Some(palette) = palette {
        let mut pixels = image.into_rgba8();
        pixels.pixels_mut().for_each(|pixel| pixel.0 = palette[usize::from(pixel.0[0])]);
        return Ok(pixels);
    }
    let (width, height) = (image.width(), image.height());
    let pixels = match (extra, &image) {
        (Some(PREMULTIPLIED_ALPHA), DynamicImage::ImageRgba8(image)) => divide(image, f32::from(u8::MAX)),
        (Some(PREMULTIPLIED_ALPHA), DynamicImage::ImageRgba16(image)) => divide(image, f32::from(u16::MAX)),
        (Some(PREMULTIPLIED_ALPHA), DynamicImage::ImageRgba32F(image)) => divide(image, 1.0),
        _ => return Ok(image.into_rgba8()),
    };
    RgbaImage::from_raw(width, height, pixels).ok_or("the image has the wrong size".into())
}

/// Divides the colours by their alpha. `largest` is the number that stands for 1.
fn divide<T: Copy + Into<f32>>(channels: &[T], largest: f32) -> Vec<u8> {
    channels.as_chunks::<4>().0.iter().flat_map(|pixel| store(pixel.map(|value| value.into() / largest))).collect()
}

/// The 256 colours of a palette, which has all reds first and then the others, with 16 bits each.
fn read_palette(file: &[u8]) -> Option<[[u8; 4]; 256]> {
    let tag = find(file, COLORS)?;
    if number(file, tag + 4..tag + 8)? != 3 * 256 {
        return None;
    }
    let start = number(file, tag + 8..tag + 12)?;
    let mut values = [0; 3 * 256];
    for (i, value) in values.iter_mut().enumerate() {
        *value = number(file, start + i * 2..start + i * 2 + 2)?;
    }
    // Some programs write 8 bits, as if they were 16
    let small = values.iter().all(|&value| value < 256);
    let byte = |i: usize| (if small { values[i] } else { (values[i] + 128) / 257 }) as u8;
    Some(std::array::from_fn(|i| [byte(i), byte(256 + i), byte(512 + i), 255]))
}

/// Where a tag is in the file's first directory. It has 12 bytes: name, kind and count, and then the value or, if that
/// is longer than 4 bytes, where it is. The last tag of a name counts, as for the `tiff` crate.
fn find(file: &[u8], name: usize) -> Option<usize> {
    let directory = number(file, 4..8)?;
    let count = number(file, directory..directory + 2)?;
    (0..count).rev().map(|i| directory + 2 + i * 12).find(|&tag| number(file, tag..tag + 2) == Some(name))
}

/// Where the value of a tag is, if it has a single one of 16 or 32 bits.
fn find_value(file: &[u8], name: usize) -> Option<Range<usize>> {
    let tag = find(file, name)?;
    let length = match number(file, tag + 2..tag + 4)? {
        3 => 2,
        4 => 4,
        _ => return None,
    };
    (number(file, tag + 4..tag + 8)? == 1).then_some(tag + 8..tag + 8 + length)
}

fn value(file: &[u8], name: usize) -> Option<usize> {
    number(file, find_value(file, name)?)
}

fn set_value(file: &mut [u8], name: usize, value: usize) {
    let little_endian = !is_big_endian(file);
    if let Some(bytes) = find_value(file, name).and_then(|place| file.get_mut(place)) {
        bytes.fill(0);
        let lowest = if little_endian { 0 } else { bytes.len() - 1 };
        bytes[lowest] = value as u8;
    }
}

fn number(file: &[u8], place: Range<usize>) -> Option<usize> {
    let bytes = file.get(place)?;
    let add = |number: usize, byte: &u8| number << 8 | usize::from(*byte);
    Some(if is_big_endian(file) { bytes.iter().fold(0, add) } else { bytes.iter().rev().fold(0, add) })
}

fn is_big_endian(file: &[u8]) -> bool {
    file.starts_with(b"MM")
}
