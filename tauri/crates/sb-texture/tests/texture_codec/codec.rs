//! What comes from DirectXTex: formats, DDS files, conversion, block compression, scaling.

use crate::common::{assert_bytes, assert_srgb_pixels, digest, Case, Random, Topic, BYTES, BYTES_SRGB, FLOAT};
use sb_assets::tpf::DxgiFormat;
use sb_texture::dds::{Dimension, HeaderStyle, Metadata, Texture};
use sb_texture::{
    bits_per_pixel, compress, compute_pitch, convert, decompress, full_mip_chain, generate_mipmaps, is_compressed,
    is_srgb, make_srgb, resize, CodecError, Image, Result,
};

#[test]
fn format_facts_match() {
    let topic = Topic::open("facts");
    for case in topic.cases() {
        let format = case.format(0);
        let facts = (bits_per_pixel(format), is_compressed(format), is_srgb(format), make_srgb(format));
        assert_eq!(facts, (case.number(1), case.flag(2), case.flag(3), case.format(4)), "{}", case.name());
        for (word, (width, height)) in [(5, (20, 12)), (7, (5, 3))] {
            let (row, slice) = match compute_pitch(format, width, height) {
                Ok(pitch) => (pitch.row.to_string(), pitch.slice),
                Err(error) => (format!("{:08X}", error.0), 0),
            };
            assert_eq!((row.as_str(), slice), (case.words[word], case.number(word + 1)), "{}", case.name());
        }
    }
}

/// The nine numbers DirectXTex describes a texture with.
fn describe(m: &Metadata) -> [usize; 9] {
    assert_eq!(m.misc_flags & 4, 0, "the flag for cubes is given apart");
    let flags = m.misc_flags as usize | if m.cube { 4 } else { 0 };
    let flags_2 = if m.premultiplied { 2 } else { 0 };
    let format = m.format.0 as usize;
    [m.width, m.height, m.depth, m.array_size, m.mip_levels, flags, flags_2, format, m.dimension as usize]
}

/// The same numbers of a case, from the given word on.
fn described(case: &Case, first: usize) -> [usize; 9] {
    let mut numbers: [usize; 9] = std::array::from_fn(|i| case.number(first + i));
    // Of the second flags only the kind of alpha is used, and only one kind makes a difference to anything
    numbers[6] = if numbers[6] & 7 == 2 { 2 } else { 0 };
    numbers
}

fn hex(error: CodecError) -> String {
    format!("{:08X}", error.0)
}

#[test]
fn dds_files_are_read_the_same() {
    let topic = Topic::open("read");
    for case in topic.cases() {
        let name = case.name();
        match (Texture::read_dds(case.blob(0)), case.error) {
            (Err(error), Some(wanted)) => assert_eq!(hex(error), wanted, "{name}"),
            (Ok(texture), None) => {
                assert_eq!(describe(&texture.metadata), described(&case, 1), "{name}");
                let pixels: Vec<u8> = texture.images.iter().flat_map(Image::pixels).copied().collect();
                assert_bytes(&pixels, case.blob(10), &name);
                assert_eq!(Metadata::read_dds(case.blob(0)), Ok(texture.metadata), "{name}");
            }
            (result, wanted) => panic!("{name}: {:?} instead of {wanted:?}", result.map(|texture| texture.metadata)),
        }
    }
}

#[test]
fn damaged_headers_are_refused_the_same() {
    let topic = Topic::open("damaged");
    for case in topic.cases() {
        let mut file = case.blob(0).to_vec();
        if case.words[1] == "cut" {
            file.truncate(case.number(2));
        } else {
            let offset: usize = case.number(1);
            file[offset..offset + 4].copy_from_slice(&case.number::<u32>(2).to_le_bytes());
        }
        let name = case.name();
        match Texture::read_dds(&file) {
            Ok(texture) if case.words.len() > 4 => {
                assert_eq!(describe(&texture.metadata), described(&case, 4), "{name}");
            }
            result => assert_eq!(result.map_or_else(hex, |_| hex(CodecError(0))), case.words[3], "{name}"),
        }
    }
}

#[test]
fn dds_files_are_written_the_same() {
    let topic = Topic::open("write");
    for case in topic.cases() {
        let flags: u32 = case.number(5);
        let metadata = Metadata {
            format: case.format(7),
            width: case.number(0),
            height: case.number(1),
            depth: case.number(2),
            array_size: case.number(3),
            mip_levels: case.number(4),
            dimension: match case.words[8] {
                "2" => Dimension::Texture1D,
                "3" => Dimension::Texture2D,
                _ => Dimension::Texture3D,
            },
            cube: flags & 4 != 0,
            premultiplied: case.number::<u32>(6) == 2,
            misc_flags: flags & !4,
        };
        let style = if case.flag(9) { HeaderStyle::Dx10 } else { HeaderStyle::Legacy };
        let mut images = Vec::new();
        for level in 0..metadata.mip_levels {
            let size = |full: usize| (full >> level).max(1);
            let image = Image::zeroed(metadata.format, size(metadata.width), size(metadata.height));
            images.extend(std::iter::repeat_n(image.unwrap(), size(metadata.depth)));
        }
        images = std::iter::repeat_n(images, metadata.array_size).flatten().collect();
        let texture = Texture { metadata, images };
        let file = texture.write_dds(style).unwrap();
        let wanted = case.blob(10);
        assert_eq!(&file[..wanted.len()], wanted, "{}", case.name());
        assert_eq!(file.len(), wanted.len() + texture.images.iter().map(|i| i.pixels().len()).sum::<usize>());
        assert_eq!(Texture::read_dds(&file).unwrap().images, texture.images, "{}", case.name());
    }
}

#[test]
fn only_textures_with_the_images_they_describe_are_written() {
    let level = |format, size| Image::zeroed(format, size, size).unwrap();
    let good = Texture::from_levels(vec![level(BYTES, 4), level(BYTES, 2)]).unwrap();
    assert!(good.write_dds(HeaderStyle::Legacy).is_ok());
    let changes: [fn(&mut Texture); 4] = [
        |texture| texture.images.truncate(1),
        |texture| texture.images.push(Image::zeroed(BYTES, 1, 1).unwrap()),
        |texture| texture.images[1] = Image::zeroed(BYTES, 1, 1).unwrap(),
        |texture| texture.images[1] = Image::zeroed(BYTES_SRGB, 2, 2).unwrap(),
    ];
    for change in changes {
        let mut texture = good.clone();
        change(&mut texture);
        assert_eq!(texture.write_dds(HeaderStyle::Legacy), Err(CodecError::FAILED));
    }
    assert_eq!(Texture::from_levels(Vec::new()), Err(CodecError::INVALID_ARGUMENT));
}

/// Runs a case that ends with the format, size and pixels of an image, then what comes of them.
fn check_image(case: &Case, run: impl Fn(Image) -> Result<Vec<Image>>, converted: impl Fn(DxgiFormat) -> bool) {
    let name = case.name();
    let count = case.words.len() - if case.error.is_some() { 4 } else { 5 };
    let (width, height) = (case.number(count + 1), case.number(count + 2));
    let source = Image::new(case.format(count), width, height, case.blob(count + 3).to_vec());
    let format = case.format(count);
    match (source.and_then(run), case.error) {
        (Err(error), Some(wanted)) => assert_eq!(hex(error), wanted, "{name}"),
        (Ok(images), None) => {
            let pixels: Vec<u8> = images.iter().flat_map(Image::pixels).copied().collect();
            let wanted = case.blob(count + 4);
            if converted(format) {
                assert_srgb_pixels(images[0].format(), &pixels, wanted, &name);
            } else {
                assert_bytes(&pixels, wanted, &name);
            }
        }
        (result, wanted) => panic!("{name}: {:?} instead of {wanted:?}", result.map(|images| images.len())),
    }
}

#[test]
fn conversions_match() {
    let topic = Topic::open("convert");
    for case in topic.cases() {
        let format = case.format(0);
        let converted = |source| is_srgb(source) != is_srgb(format);
        check_image(&case, |image| Ok(vec![convert(&image, format)?]), converted);
    }
}

#[test]
fn blocks_match() {
    let topic = Topic::open("compress");
    for case in topic.cases() {
        let (format, source) = (case.format(0), case.format(1));
        let converted = is_srgb(source) != is_srgb(format);
        let run = |image: Image| {
            Ok(vec![if is_compressed(format) { compress(&image, format)? } else { decompress(&image, format)? }])
        };
        check_image(&case, run, |_| converted);
    }
}

/// Blocks of two colours, with noise of 0 to 15 bits in each channel. In some, red or alpha of one colour is at an end
/// of its range. The generator of the fixtures makes the same.
fn contrasting_pixels(seed: u64, blocks: usize) -> Vec<u16> {
    let mut random = Random(seed);
    let mut pixels = Vec::with_capacity(blocks * 64);
    for _ in 0..blocks {
        let [mut first, second, kind] = [random.number(), random.number(), random.number()];
        match kind >> 32 & 7 {
            0 => first &= 0x0000_FFFF_FFFF_FFFF,
            1 => first |= 0xFFFF_0000_0000_0000,
            2 => first &= 0xFFFF_FFFF_FFFF_0000,
            3 => first |= 0x0000_0000_0000_FFFF,
            4 => first = first & 0xFFFF_FFFF_FFFF_0000 | 0x7FFF,
            5 => first = first & 0xFFFF_FFFF_FFFF_0000 | 0x8000,
            _ => {}
        }
        for _ in 0..16 {
            let noise = random.number();
            let color = if noise >> 62 == 0 && kind >> 40 & 1 == 0 { second } else { first };
            for channel in 0..4 {
                let bits = kind >> (4 * channel) & 15;
                let value = (color >> (16 * channel) & 0xFFFF) + (noise >> (15 * channel) & ((1 << bits) - 1));
                pixels.push(value.min(0xFFFF) as u16);
            }
        }
    }
    pixels
}

#[test]
fn blocks_of_any_contrast_are_encoded_the_same() {
    const BLOCKS: usize = 4096;
    let topic = Topic::open("contrasts");
    for case in topic.cases() {
        let source = case.format(1);
        let channels = contrasting_pixels(case.number(2), BLOCKS);
        let pixels = if source == BYTES {
            channels.iter().map(|value| (value >> 8) as u8).collect()
        } else {
            channels.into_iter().flat_map(u16::to_le_bytes).collect()
        };
        let image = Image::new(source, 4, BLOCKS * 4, pixels).unwrap();
        let blocks = compress(&image, case.format(0)).unwrap().into_pixels();
        let digests: Vec<String> = blocks.chunks(blocks.len() / 8).map(digest).collect();
        assert_eq!(digests, case.words[3..], "{} from {}", case.words[0], case.words[1]);
    }
}

#[test]
fn scaled_images_and_mipmaps_match() {
    let topic = Topic::open("scale");
    for case in topic.cases() {
        if case.words[0] == "mips" {
            check_image(&case, |image| generate_mipmaps(image, case.number(1)), is_srgb);
        } else {
            check_image(&case, |image| Ok(vec![resize(&image, case.number(0), case.number(1))?]), is_srgb);
        }
    }
}

/// DirectXTex reads memory it never set here, so there is nothing to compare with.
#[test]
fn mipmaps_of_a_single_row_average_two_pixels() {
    let pixels = [[0, 10, 20, 30], [10, 20, 30, 41], [100, 0, 0, 0], [50, 0, 255, 3]].concat();
    let levels = generate_mipmaps(Image::rgba8(4, 1, pixels).unwrap(), 0).unwrap();
    let pixels: Vec<&[u8]> = levels.iter().skip(1).map(Image::pixels).collect();
    assert_eq!(pixels, [&[5, 15, 25, 36, 75, 0, 128, 2][..], &[40, 8, 77, 19]]);
}

#[test]
fn a_mip_chain_ends_at_one_pixel() {
    for (width, height, levels) in [(1, 1, 1), (2, 1, 2), (4096, 2048, 13), (5, 3, 3), (1, 64, 7)] {
        assert_eq!(full_mip_chain(width, height), levels);
        let image = Image::rgba8(1, 1, vec![1, 2, 3, 4]).unwrap();
        assert_eq!(generate_mipmaps(image.clone(), 1), Ok(vec![image]));
    }
}

#[test]
fn the_number_of_threads_changes_nothing() {
    let image = Image::rgba8(70, 90, Random(1).bytes(70 * 90 * 4)).unwrap();
    let run = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let blocks = [71, 77, 83, 95, 98].map(|format| compress(&image, DxgiFormat(format)).unwrap());
            let srgb = image.clone().reinterpret(BYTES_SRGB).unwrap();
            (blocks, generate_mipmaps(srgb.clone(), 0).unwrap(), convert(&srgb, BYTES).unwrap())
        })
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn a_part_of_an_image_can_be_cut_out() {
    let image = Image::rgba8(3, 2, (0..24).collect()).unwrap();
    let part = image.crop(1..3, 1..2).unwrap();
    assert_eq!((part.width(), part.height(), part.pixels()), (2, 1, &[16, 17, 18, 19, 20, 21, 22, 23][..]));
    #[expect(clippy::reversed_empty_ranges)]
    for (columns, rows) in [(1..4, 0..1), (0..1, 1..3), (1..1, 0..1), (0..1, 2..2), (2..1, 0..1), (0..usize::MAX, 0..1)]
    {
        assert_eq!(image.crop(columns, rows), Err(CodecError::INVALID_ARGUMENT));
    }
    assert_eq!(Image::zeroed(FLOAT, 2, 2).unwrap().crop(0..1, 0..1), Err(CodecError::NOT_SUPPORTED));
}

#[test]
fn images_need_pixels_that_fit() {
    assert!(Image::rgba8(4, 4, vec![0; 63]).is_err());
    assert!(Image::rgba8(4, 4, vec![0; 65]).is_err());
    assert!(Image::rgba8(0, 4, Vec::new()).is_err());
    assert!(Image::zeroed(BYTES, 16385, 1).is_err());
    assert!(Image::zeroed(DxgiFormat(0), 4, 4).is_err());
    assert!(Image::zeroed(BYTES, 4, 4).unwrap().reinterpret(DxgiFormat(71)).is_err());
    // BC7 has 8 bits a pixel as well, but its rows are four times as long
    assert!(Image::zeroed(DxgiFormat(98), 16, 16).unwrap().reinterpret(DxgiFormat(61)).is_err());
    assert_eq!(Image::zeroed(DxgiFormat(113), 4, 4), Err(CodecError::NOT_SUPPORTED));
    let image = Image::zeroed(BYTES, 4, 4).unwrap();
    assert!(resize(&image, usize::MAX, 1).is_err());
    assert!(generate_mipmaps(image, 4).is_err());
}
