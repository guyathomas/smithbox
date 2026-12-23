//! Reading TGA files. The `image` crate reads them as well, but drops the alpha of pixels with 16 bits.

use std::borrow::Cow;

use crate::image::{Image, MAX_SIZE};

const HEADER_SIZE: usize = 18;
const TOO_SHORT: &str = "the file ends too early";
const UNKNOWN: &str = "this kind of TGA file isn't supported";
const FROM_RIGHT: u8 = 0x10;
const FROM_TOP: u8 = 0x20;

/// TGA files have nothing at their start to know them by, so the header has to make sense instead.
pub(crate) fn is_targa(file: &[u8]) -> bool {
    let Some(header) = file.first_chunk::<HEADER_SIZE>() else {
        return false;
    };
    let (has_palette, kind) = (header[1], header[2]);
    has_palette <= 1
        && matches!(kind, 1..=3 | 9..=11)
        && (has_palette == 1 || header[3..8] == [0; 5])
        && header[12..14] != [0; 2]
        && header[14..16] != [0; 2]
}

/// Reads a TGA file as RGBA with 8 bits a channel.
pub(crate) fn decode(file: &[u8]) -> Result<Image, &'static str> {
    let (header, rest) = file.split_first_chunk::<HEADER_SIZE>().ok_or(TOO_SHORT)?;
    let word = |at: usize| usize::from(u16::from_le_bytes([header[at], header[at + 1]]));
    let (name_length, kind) = (usize::from(header[0]), header[2]);
    let (first_color, colors, color_bytes) = (word(3), word(5), usize::from(header[7].div_ceil(8)));
    let (width, height) = (word(12), word(14));
    let (pixel_bytes, flags) = (usize::from(header[16].div_ceil(8)), header[17]);
    if width > MAX_SIZE || height > MAX_SIZE {
        return Err("the image is too large");
    }
    let opaque = flags & 0xF == 0;
    let (palette, rest) =
        rest.get(name_length..).and_then(|rest| rest.split_at_checked(colors * color_bytes)).ok_or(TOO_SHORT)?;

    let stored = if kind & 8 == 0 {
        Cow::Borrowed(rest.get(..width * height * pixel_bytes).ok_or(TOO_SHORT)?)
    } else {
        Cow::Owned(expand(rest, pixel_bytes, width * height * pixel_bytes).ok_or(TOO_SHORT)?)
    };
    let mut pixels: Vec<[u8; 4]> = match (kind & 3, pixel_bytes) {
        (1, 1) => {
            let palette = if color_bytes == 0 { Vec::new() } else { decode_colors(palette, color_bytes, opaque)? };
            let find = |&index: &u8| palette.get(usize::from(index).checked_sub(first_color)?).copied();
            stored.iter().map(find).collect::<Option<_>>().ok_or("a pixel has a colour that isn't in the palette")?
        }
        (2, 2..=4) => decode_colors(&stored, pixel_bytes, opaque)?,
        (3, 1) => stored.iter().map(|&light| [light, light, light, 255]).collect(),
        (3, 2) => {
            let gray = |&[light, alpha]: &[u8; 2]| [light, light, light, if opaque { 255 } else { alpha }];
            stored.as_chunks().0.iter().map(gray).collect()
        }
        _ => return Err(UNKNOWN),
    };
    if flags & FROM_TOP == 0 {
        for y in 0..height / 2 {
            let (above, below) = pixels.split_at_mut((height - 1 - y) * width);
            above[y * width..][..width].swap_with_slice(&mut below[..width]);
        }
    }
    if flags & FROM_RIGHT != 0 {
        pixels.chunks_exact_mut(width).for_each(<[_]>::reverse);
    }
    Image::rgba8(width, height, pixels.into_flattened()).map_err(|_| "the image is empty")
}

fn decode_colors(colors: &[u8], bytes: usize, opaque: bool) -> Result<Vec<[u8; 4]>, &'static str> {
    match bytes {
        2 => {
            // From 0..31 to the nearest of 0..255.
            let wide = |bits: u16| ((u32::from(bits & 0x1F) * 255 + 15) / 31) as u8;
            let decode = |bytes: &[u8; 2]| {
                let color = u16::from_le_bytes(*bytes);
                let alpha = if opaque || color & 0x8000 != 0 { 255 } else { 0 };
                [wide(color >> 10), wide(color >> 5), wide(color), alpha]
            };
            Ok(colors.as_chunks().0.iter().map(decode).collect())
        }
        3 => Ok(colors.as_chunks().0.iter().map(|&[blue, green, red]| [red, green, blue, 255]).collect()),
        // Many programs don't say that the fourth channel is alpha, so it always counts as that.
        4 => Ok(colors.as_chunks().0.iter().map(|&[blue, green, red, alpha]| [red, green, blue, alpha]).collect()),
        _ => Err(UNKNOWN),
    }
}

/// Expands runs of equal pixels, up to `size` bytes. Gives nothing if there are fewer.
fn expand(mut packets: &[u8], pixel_bytes: usize, size: usize) -> Option<Vec<u8>> {
    let mut pixels = Vec::new();
    while pixels.len() < size {
        let (&packet, rest) = packets.split_first()?;
        let count = usize::from(packet & 0x7F) + 1;
        if packet & 0x80 != 0 {
            let (pixel, rest) = rest.split_at_checked(pixel_bytes)?;
            (0..count).for_each(|_| pixels.extend_from_slice(pixel));
            packets = rest;
        } else {
            let (run, rest) = rest.split_at_checked(count * pixel_bytes)?;
            pixels.extend_from_slice(run);
            packets = rest;
        }
    }
    pixels.truncate(size);
    Some(pixels)
}
