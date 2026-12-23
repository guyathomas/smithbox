//! BC6H and BC7. Decoding has one right result, but every encoder makes other blocks. So those that the C# application
//! makes are only compared in how near they come to the picture, and everything around them to the byte.

use crate::common::{
    assert_bytes, digest, squared_errors, without_negatives, Random, Topic, BYTES, BYTES_SRGB, FLOAT, HALF,
};
use crate::sheets::cells;
use crate::textures::request;
use sb_assets::tpf::DxgiFormat;
use sb_texture::dds::{HeaderStyle, Texture};
use sb_texture::{decompress, encode, generate_mipmaps, grow, patch, EncodeRequest, Image};

const BLOCKS: usize = 4096;
const BLOCKS_PER_DIGEST: usize = 512;

#[test]
fn blocks_of_all_modes_decode_to_the_same_pixels() {
    let topic = Topic::open("blocks");
    let mut count = 0;
    for case in topic.cases() {
        let (prefix, bits): (u8, u32) = (case.number(2), case.number(3));
        let mut blocks = Random(case.number(1)).bytes(BLOCKS * 16);
        for block in blocks.as_chunks_mut::<16>().0 {
            block[0] = (u32::from(block[0]) >> bits << bits) as u8 | prefix;
        }
        let samples = case.blob(4);
        assert_bytes(&blocks[..samples.len()], samples, &case.name());

        // One block below the other, so that their pixels follow each other
        let format = case.format(0);
        let image = Image::new(format, 4, BLOCKS * 4, blocks).unwrap();
        let pixels = decompress(&image, if format.0 == 98 { BYTES } else { FLOAT }).unwrap().into_pixels();
        assert_bytes(&pixels[..case.blob(5).len()], case.blob(5), &case.name());
        let digests: Vec<String> = pixels.chunks(pixels.len() * BLOCKS_PER_DIGEST / BLOCKS).map(digest).collect();
        assert_eq!(digests, case.words[6..], "format {} and prefix {prefix:#x}", format.0);
        count += 1;
    }
    assert_eq!(count, 9 + 2 * 18);
}

fn levels(dds: &[u8]) -> Vec<Image> {
    Texture::read_dds(dds).unwrap().images
}

/// The format to compare the pixels of a compressed one in.
fn plain_format(format: DxgiFormat) -> DxgiFormat {
    match format.0 {
        95 | 96 => HALF,
        99 => BYTES_SRGB,
        _ => BYTES,
    }
}

fn decoded(image: &Image) -> Image {
    decompress(image, plain_format(image.format())).unwrap()
}

/// What an encoder is given: the scaled image with its mip levels. That it is right is seen in formats that have only
/// one encoding.
fn picture(source: &[u8], extension: &str, request: &EncodeRequest) -> Vec<Image> {
    let format = plain_format(request.format);
    let uncompressed = EncodeRequest { format, four_cc: None, ..request.clone() };
    let mut levels = levels(&encode(source, extension, &uncompressed).unwrap().dds);
    if request.format.0 == 95 {
        levels = levels.into_iter().map(without_negatives).collect();
    }
    levels
}

#[test]
fn textures_are_encoded_as_well() {
    let topic = Topic::open("encode_large");
    for case in topic.cases() {
        let (name, request) = (case.name(), request(&case));
        let texture = encode(case.blob(0), case.words[1], &request).unwrap();
        let facts = (texture.width, texture.height, texture.mip_levels, texture.passed_through);
        assert_eq!(facts, (case.number(8), case.number(9), case.number(10), case.flag(11)), "{name}");
        let wanted = case.blob(12);
        assert_eq!(texture.dds.len(), wanted.len(), "{name}");
        assert_eq!(texture.dds[..148], wanted[..148], "{name}");

        let picture = picture(case.blob(0), case.words[1], &request);
        let error = |dds: &[u8]| -> f64 {
            let levels = levels(dds).into_iter().zip(&picture);
            let sums = levels.map(|(level, picture)| squared_errors(&decoded(&level), picture, |_| true));
            // BC6H has no alpha
            let channels = if picture[0].format() == HALF { 3 } else { 4 };
            sums.map(|sums| sums[..channels].iter().sum::<f64>()).sum()
        };
        let (ours, theirs) = (error(&texture.dds), error(wanted));
        assert!(ours <= theirs, "{name}: the squared error is {ours} and not {theirs}");
    }
}

#[test]
fn sheets_are_patched_as_well() {
    let topic = Topic::open("patch_large");
    for case in topic.cases() {
        let (name, sheet) = (case.name(), case.blob(0));
        let (patches, next) = cells(&case);
        let result = patch(sheet, &patches).unwrap();
        let wanted = case.blob(next + 1);
        assert_eq!(result.mip_levels, case.number::<usize>(next), "{name}");
        assert_eq!(result.dds.len(), wanted.len(), "{name}");
        assert_eq!(result.dds[..148], wanted[..148], "{name}");

        // What the cells are to look like. That it is right is seen in formats that have only one encoding
        let plain = Texture::from_levels(vec![decoded(&levels(sheet)[0])]).unwrap();
        let plain = patch(&plain.write_dds(HeaderStyle::Dx10).unwrap(), &patches).unwrap();
        let picture = generate_mipmaps(levels(&plain.dds).remove(0), result.mip_levels).unwrap();

        let (mut ours, mut theirs) = (0.0, 0.0);
        for (i, before) in levels(sheet).iter().enumerate() {
            let [our_level, their_level] = [&result.dds, wanted].map(|dds| levels(dds).remove(i));
            let changed = |after: &Image| -> Vec<bool> {
                let blocks = before.pixels().chunks(16).zip(after.pixels().chunks(16));
                blocks.map(|(before, after)| before != after).collect()
            };
            let touched = changed(&their_level);
            assert_eq!(changed(&our_level), touched, "{name}: level {i}");

            let width = before.width();
            let is_touched = |pixel: usize| touched[pixel / width / 4 * width.div_ceil(4) + pixel % width / 4];
            let error = |level| squared_errors(&decoded(level), &picture[i], is_touched).iter().sum::<f64>();
            ours += error(&our_level);
            theirs += error(&their_level);
        }
        assert!(ours <= theirs, "{name}: the squared error is {ours} and not {theirs}");
    }
}

#[test]
fn sheets_grow_by_empty_blocks() {
    let topic = Topic::open("grow_large");
    for case in topic.cases() {
        let (name, sheet, wanted) = (case.name(), case.blob(0), case.blob(3));
        let result = grow(sheet, case.number(1), case.number(2)).unwrap().dds;
        assert_eq!(result.len(), wanted.len(), "{name}");
        assert_eq!(result[..148], wanted[..148], "{name}");
        for (i, (ours, theirs)) in levels(&result).iter().zip(levels(wanted)).enumerate() {
            assert_bytes(decoded(ours).pixels(), decoded(&theirs).pixels(), &format!("{name}: level {i}"));
        }
    }
}
