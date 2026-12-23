//! Replacing cells of sheets, and making sheets larger.

use crate::common::{assert_bytes, Case, Random, Topic, BYTES, BYTES_SRGB};
use sb_assets::tpf::DxgiFormat;
use sb_texture::dds::{HeaderStyle, Metadata, Texture};
use sb_texture::{
    bits_per_pixel, compute_pitch, convert, decode_dds, encode_image, grow, is_compressed, patch, CellImage, CellPatch,
    EncodeRequest, Image,
};

fn picture(width: usize, height: usize, seed: u64) -> Image {
    Image::rgba8(width, height, Random(seed).bytes(width * height * 4)).unwrap()
}

fn sheet(format: u32, width: usize, height: usize, mip_levels: usize) -> Vec<u8> {
    let request = EncodeRequest { format: DxgiFormat(format), mip_levels, ..Default::default() };
    encode_image(picture(width, height, 11), &request).unwrap().dds
}

fn cell(x: i32, y: i32, width: i32, height: i32, image: Image) -> CellPatch {
    CellPatch { name: "cell".into(), x, y, width, height, image: CellImage::Pixels(image) }
}

/// The cells of a case. The word after them is the next.
pub fn cells(case: &Case) -> (Vec<CellPatch>, usize) {
    let count: usize = case.number(1);
    let cell = |word: usize| CellPatch {
        name: case.words[word].into(),
        x: case.number(word + 1),
        y: case.number(word + 2),
        width: case.number(word + 3),
        height: case.number(word + 4),
        image: CellImage::File { bytes: case.blob(word + 5).to_vec(), extension: case.words[word + 6].into() },
    };
    ((0..count).map(|i| cell(2 + i * 7)).collect(), 2 + count * 7)
}

#[test]
fn patched_sheets_match() {
    let topic = Topic::open("patch");
    for case in topic.cases() {
        let name = case.name();
        let sheet = case.blob(0);
        let (patches, next) = cells(&case);
        match (patch(sheet, &patches), case.error) {
            (Err(error), Some(wanted)) => assert_eq!(error.0, wanted, "{name}"),
            (Ok(result), None) => {
                assert_eq!(result.mip_levels, case.number::<usize>(next), "{name}");
                assert_bytes(&result.dds, case.blob(next + 1), &name);
                assert_untouched(sheet, &result.dds, &patches, &name);
            }
            (result, wanted) => panic!("{name}: {:?} instead of {wanted:?}", result.map(|result| result.format)),
        }
    }
}

/// Checks that every byte outside the blocks that the cells touch is as it was, on every mip level.
fn assert_untouched(before: &[u8], after: &[u8], patches: &[CellPatch], name: &str) {
    assert_eq!(before.len(), after.len(), "{name}");
    let metadata = Metadata::read_dds(before).unwrap();
    let format = metadata.format;
    let (side, bytes) = match bits_per_pixel(format) as usize {
        bits if is_compressed(format) => (4, bits * 2),
        bits => (1, bits / 8),
    };
    let mut offset = if &before[0x54..0x58] == b"DX10" { 148 } else { 128 };
    assert_eq!(before[..offset], after[..offset], "{name}");
    for level in 0..metadata.mip_levels {
        let (width, height) = ((metadata.width >> level).max(1), (metadata.height >> level).max(1));
        let pitch = compute_pitch(format, width, height).unwrap();
        for (i, (before, after)) in before[offset..]
            .chunks_exact(bytes)
            .zip(after[offset..].chunks_exact(bytes))
            .take(pitch.slice / bytes)
            .enumerate()
        {
            // The block's place on the largest level, compared with the cells there
            let scale = (side << level) as i64;
            let (x, y) = ((i % (pitch.row / bytes)) as i64 * scale, (i / (pitch.row / bytes)) as i64 * scale);
            let touched = patches.iter().any(|patch| {
                let overlaps = |start: i64, first: i32, length: i32| {
                    start < i64::from(first) + i64::from(length) && start + scale > i64::from(first)
                };
                overlaps(x, patch.x, patch.width) && overlaps(y, patch.y, patch.height)
            });
            assert!(touched || before == after, "{name}: block {i} of level {level} has changed");
        }
        offset += pitch.slice;
    }
    assert_eq!(before[offset..], after[offset..], "{name}");
}

#[test]
fn a_patch_leaves_all_other_blocks_alone() {
    for format in [71, 74, 77, 78, 80, 83, 98, 99, 28, 29, 87] {
        let before = sheet(format, 64, 32, 0);
        for (x, y, width, height) in [(16, 8, 16, 16), (17, 9, 13, 3), (-5, 20, 20, 40), (63, 0, 1, 1), (0, 0, 64, 32)]
        {
            let patches = [cell(x, y, width, height, picture(8, 8, 99))];
            let after = patch(&before, &patches).unwrap().dds;
            assert_ne!(before, after);
            assert_untouched(&before, &after, &patches, &format!("{format} at {x} {y}"));
        }
    }
}

/// The C# application can't do this: DirectXTex refuses to convert a format to itself.
#[test]
fn sheets_that_are_rgba_already_can_be_patched() {
    let patches = [cell(3, 5, 20, 9, picture(7, 7, 5)), cell(-2, 25, 9, 40, picture(9, 40, 6))];
    for (format, swapped) in [(28, 87), (29, 91)] {
        let result = patch(&sheet(format, 32, 32, 0), &patches).unwrap();
        // The same sheet with red and blue swapped, which the fixtures cover
        let other = patch(&sheet(swapped, 32, 32, 0), &patches).unwrap();
        let header = if format == 28 { 128 } else { 148 };
        let mut pixels = other.dds[header..].to_vec();
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        assert_eq!(result.dds[header..], pixels, "{format}");
    }
}

/// The C# application writes these pixels to the wrong places.
#[test]
fn formats_with_shared_colours_are_patched_in_pairs() {
    for format in [68, 69, 107] {
        let format = DxgiFormat(format);
        let old = convert(&picture(17, 8, 3), format).unwrap();
        let before = Texture::from_levels(vec![old]).unwrap().write_dds(HeaderStyle::Dx10).unwrap();
        let after = patch(&before, &[cell(5, 2, 4, 3, picture(4, 3, 4))]).unwrap().dds;
        let mut expected = decode_dds(&before).unwrap();
        for y in 0..3 {
            let start = ((y + 2) * 17 + 5) * 4;
            let row = picture(4, 3, 4).pixels()[y * 16..][..16].to_vec();
            expected.pixels_mut()[start..start + 16].copy_from_slice(&row);
        }
        let expected = convert(&expected, format).unwrap();
        let after_pixels = &after[148..];
        for (i, pair) in after_pixels.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (i % 9 * 2, i / 9);
            let touched = (4..10).contains(&x) && (2..5).contains(&y);
            let wanted = if touched { expected.pixels() } else { &before[148..] };
            assert_eq!(pair, &wanted[i * 4..][..4], "{format:?} at {x} {y}");
        }
    }
}

#[test]
fn cells_far_outside_or_far_too_large_are_cut_off() {
    let before = sheet(71, 16, 16, 0);
    let image = || picture(5, 5, 1);
    for (x, y, width, height) in [
        (i32::MIN, 0, 4, 4),
        (i32::MAX, i32::MAX, i32::MAX, i32::MAX),
        (0, i32::MIN, i32::MAX, i32::MAX),
        (-20, 0, 20, 16),
        (64, 0, 1, 1),
    ] {
        assert_eq!(patch(&before, &[cell(x, y, width, height, image())]).unwrap().dds, before, "{x} {y}");
    }
    // Only one pixel of the image is large enough to be seen
    let center = Image::rgba8(1, 1, vec![200, 100, 40, 255]).unwrap();
    let huge = patch(&before, &[cell(-1 << 30, -1 << 30, i32::MAX, i32::MAX, center.clone())]).unwrap().dds;
    assert_eq!(huge, patch(&before, &[cell(0, 0, 16, 16, center)]).unwrap().dds);

    // A part of a scaled image is the same as if all of it had been scaled
    let whole = patch(&sheet(28, 64, 64, 1), &[cell(0, 0, 60, 50, image())]).unwrap();
    let part = patch(&sheet(28, 24, 16, 1), &[cell(-17, -30, 60, 50, image())]).unwrap();
    let (whole, part) = (decode_dds(&whole.dds).unwrap(), decode_dds(&part.dds).unwrap());
    for (y, row) in part.pixels().chunks_exact(part.row_pitch()).enumerate() {
        assert_eq!(row, &whole.pixels()[((y + 30) * 64 + 17) * 4..][..24 * 4]);
    }
}

#[test]
fn icons_are_scaled_as_imagesharp_does() {
    let topic = Topic::open("resample");
    for case in topic.cases() {
        let (width, height) = (case.number(2), case.number(3));
        let image = Image::rgba8(case.number(0), case.number(1), case.blob(4).to_vec()).unwrap();
        for format in [BYTES, BYTES_SRGB] {
            let empty = Image::zeroed(format, width, height).unwrap();
            let sheet = Texture::from_levels(vec![empty]).unwrap().write_dds(HeaderStyle::Dx10).unwrap();
            let result = patch(&sheet, &[cell(0, 0, width as i32, height as i32, image.clone())]).unwrap();
            assert_bytes(&result.dds[148..], case.blob(5), &case.name());
        }
    }
}

/// Old files keep some formats otherwise than they are in memory, and the C# application writes the wrong colours
/// there.
#[test]
fn old_formats_that_are_converted_cannot_be_edited() {
    let file = |bits: u32, masks: [u32; 4]| {
        let mut file = sheet(87, 16, 16, 1);
        let words = [0x41, 0, bits, masks[0], masks[1], masks[2], masks[3]];
        file[0x50..0x6C].copy_from_slice(words.map(u32::to_le_bytes).as_flattened());
        file
    };
    let patches = [cell(0, 0, 4, 4, picture(4, 4, 1))];
    let swapped = file(32, [0x3FF, 0xF_FC00, 0x3FF0_0000, 0xC000_0000]);
    let refused = "Cells can't be replaced in a DDS file of such an old format";
    assert_eq!(patch(&swapped, &patches).unwrap_err().0, refused);
    assert!(grow(&swapped, 32, 32).is_ok());
    let expanded = file(16, [0xE0, 0x1C, 3, 0xFF00]);
    assert_eq!(patch(&expanded, &patches).unwrap_err().0, refused);
    assert_eq!(grow(&expanded, 32, 32).unwrap_err().0, "A DDS file of such an old format can't grow");
}

#[test]
fn larger_sheets_match() {
    let topic = Topic::open("grow");
    for case in topic.cases() {
        let name = case.name();
        let (width, height) = (case.number(1), case.number(2));
        match (grow(case.blob(0), width, height), case.error) {
            (Err(error), Some(wanted)) => assert_eq!(error.0, wanted, "{name}"),
            (Ok(result), None) => {
                assert_bytes(&result.dds, case.blob(3), &name);
                assert_eq!((result.width, result.height), (width, height), "{name}");
                assert!(Texture::read_dds(&result.dds).is_ok(), "{name}");
            }
            (result, wanted) => panic!("{name}: {:?} instead of {wanted:?}", result.map(|result| result.format)),
        }
    }
}

#[test]
fn sheets_have_a_largest_size() {
    let small = sheet(71, 16, 16, 1);
    assert_eq!(grow(&small, 16385, 16).unwrap_err().0, "A sheet can't be larger than 16384x16384");
    assert!(grow(&small, 16, 16384).is_ok());
}

/// Video formats with their colours in a plane of their own, which the C# application puts in the wrong place.
#[test]
fn planar_sheets_cannot_grow() {
    for format in [103, 104, 105, 106, 110, 118, 119, 120, 130, 131, 132] {
        let image = Image::zeroed(DxgiFormat(format), 8, 8).unwrap();
        let sheet = Texture::from_levels(vec![image]).unwrap().write_dds(HeaderStyle::Dx10).unwrap();
        assert_eq!(grow(&sheet, 16, 16).unwrap_err().0, format!("DXGI format {format} can't grow"));
    }
}

#[test]
fn cells_need_rgba_pixels() {
    let image = Image::zeroed(DxgiFormat(71), 4, 4).unwrap();
    let error = patch(&sheet(71, 16, 16, 1), &[cell(0, 0, 4, 4, image)]).unwrap_err();
    assert_eq!(error.0, "cell: the image has DXGI format 71 and not RGBA");
}
