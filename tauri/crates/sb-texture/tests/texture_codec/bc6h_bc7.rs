//! BC6H and BC7. Decoding has one right result, but every encoder makes other blocks, so those are only compared in how
//! near they come to the picture.

use crate::common::{assert_bytes, average_difference, Topic, BYTES, BYTES_SRGB};
use crate::damaged::{damage, exercise};
use sb_assets::tpf::DxgiFormat;
use sb_texture::dds::{HeaderStyle, Metadata, Texture};
use sb_texture::{
    compress, decode_dds, decode_image_file, decompress, encode, grow, is_srgb, patch, CellImage, CellPatch,
    EncodeRequest, Image,
};

#[test]
fn large_blocks_decode_to_the_same_pixels() {
    let topic = Topic::open("bc6h_bc7");
    for case in topic.cases().filter(|case| case.words[0] == "decode") {
        let image = decode_dds(case.blob(1)).unwrap();
        assert_eq!((image.width(), image.height()), (case.number(2), case.number(3)), "{}", case.name());
        assert_bytes(image.pixels(), case.blob(4), &case.name());
    }
}

#[test]
fn large_blocks_are_encoded_as_well() {
    let topic = Topic::open("bc6h_bc7");
    for case in topic.cases().filter(|case| case.words[0] == "encode") {
        let name = case.name();
        let request = EncodeRequest {
            format: case.format(2),
            header: if case.flag(3) { HeaderStyle::Dx10 } else { HeaderStyle::Legacy },
            mip_levels: case.number(4),
            ..Default::default()
        };
        let result = encode(case.blob(1), ".png", &request).unwrap();
        let facts = (result.width, result.height, result.mip_levels);
        assert_eq!(facts, (case.number(5), case.number(6), case.number(7)), "{name}");
        assert_eq!(result.dds.len(), case.blob(8).len(), "{name}");
        assert_eq!(result.dds[..148], case.blob(8)[..148], "{name}");

        let picture = decode_image_file(case.blob(1)).unwrap();
        // BC6H has no alpha.
        let visible = |pixels: &[u8]| -> Vec<u8> {
            let alpha = |pixel: &[u8; 4]| if request.format.0 == 95 { 255 } else { pixel[3] };
            pixels.as_chunks().0.iter().flat_map(|pixel| [pixel[0], pixel[1], pixel[2], alpha(pixel)]).collect()
        };
        let original = visible(picture.pixels());
        let ours = average_difference(decode_dds(&result.dds).unwrap().pixels(), &original);
        let theirs = average_difference(case.blob(9), &original);
        assert!(ours <= theirs, "{name}: off by {ours:.2} on average, not {theirs:.2}");
    }
}

/// An image larger than what an encoder gets at once has all its blocks in their places.
#[test]
fn large_images_keep_the_order_of_blocks() {
    let (width, height) = (12, 600);
    let color = |i: usize| [(i / 48) as u8, (i / 48 / 256 * 100) as u8, (i / 4 % 3 * 80) as u8, 255];
    let pixels: Vec<u8> = (0..width * height).flat_map(|i| color(i / width / 4 * 48 + i % width / 4 * 4)).collect();
    let image = Image::rgba8(width, height, pixels).unwrap();
    for format in [98, 95] {
        let blocks = compress(&image, DxgiFormat(format)).unwrap();
        let decoded = decompress(&blocks, BYTES).unwrap();
        let largest = crate::common::largest_difference(decoded.pixels(), image.pixels());
        assert!(largest <= 1, "{format}: off by {largest}");
    }
}

#[test]
fn bc7_sheets_can_be_patched_and_grow() {
    for format in [98, 99] {
        let picture = Image::rgba8(32, 32, (0..32 * 32 * 4).map(|i| (i / 40) as u8).collect()).unwrap();
        let picture = picture.reinterpret(if format == 99 { BYTES_SRGB } else { BYTES }).unwrap();
        let sheet = compress(&picture, DxgiFormat(format)).unwrap();
        let sheet = Texture::from_levels(vec![sheet]).unwrap().write_dds(HeaderStyle::Legacy).unwrap();
        let icon = Image::rgba8(8, 8, [250, 20, 90, 255].repeat(64)).unwrap();
        let cell = CellPatch { name: "cell".into(), x: 9, y: 8, width: 7, height: 8, image: CellImage::Pixels(icon) };
        let patched = patch(&sheet, &[cell]).unwrap().dds;
        assert_eq!(is_srgb(Metadata::read_dds(&patched).unwrap().format), format == 99);
        for (i, (before, after)) in sheet[148..].chunks(16).zip(patched[148..].chunks(16)).enumerate() {
            let touched = (2..4).contains(&(i % 8)) && (2..4).contains(&(i / 8));
            assert_eq!(before != after, touched, "block {i}");
        }
        let decoded = decode_dds(&patched).unwrap();
        for y in 8..16 {
            for x in 9..16 {
                let pixel = &decoded.pixels()[(y * 32 + x) * 4..][..4];
                assert!(crate::common::largest_difference(pixel, &[250, 20, 90, 255]) <= 6, "{pixel:?} at {x} {y}");
            }
        }

        let grown = decode_dds(&grow(&sheet, 40, 32).unwrap().dds).unwrap();
        let old = decode_dds(&sheet).unwrap();
        for (new, old) in grown.pixels().chunks_exact(grown.row_pitch()).zip(old.pixels().chunks_exact(old.row_pitch()))
        {
            assert_eq!((&new[..32 * 4], &new[32 * 4..]), (old, &[0; 32][..]));
        }
    }
}

#[test]
fn damaged_large_blocks_do_no_harm() {
    let topic = Topic::open("bc6h_bc7");
    let small = topic.cases().filter(|case| case.words[0] == "decode").skip(1).step_by(2);
    for case in small {
        damage(case.blob(1), 148, exercise);
    }
}
