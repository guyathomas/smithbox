//! Image files other than DDS, compared with ImageSharp.

use crate::common::{average_difference, largest_difference, Topic, BYTES};
use sb_texture::dds::{HeaderStyle, Texture};
use sb_texture::{
    decode_dds, decode_image_file, export, is_image_file, write_image_file, ExportFormat, Image, IMAGE_EXTENSIONS,
};

/// How far the pixels of a file may be off, at most and on average. Most formats leave no choice.
fn tolerance(name: &str) -> (u8, f64) {
    match name {
        // 5 bits become 8 by rounding here, but by repeating bits in ImageSharp
        "bmp_bit16" => (1, 0.1),
        // The colours are stored at a lower resolution. They are interpolated here, but repeated in ImageSharp, and the
        // picture is full of hard edges. 74 and 7.2 were measured
        "jpeg_ycbcrratio420" | "jpeg_ycbcrratio422" => (80, 7.5),
        // Decoders may round as they like, also from one processor to the next: 2 and 0.32 were measured on x86-64
        _ if name.starts_with("jpeg") => (3, 0.4),
        _ => (0, 0.0),
    }
}

#[test]
fn image_files_are_read_the_same() {
    let topic = Topic::open("images");
    for case in topic.cases().filter(|case| case.words[0] == "read") {
        let name = case.words[1];
        let image = decode_image_file(case.blob(2)).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!((image.width(), image.height(), image.format()), (case.number(3), case.number(4), BYTES), "{name}");
        let largest = largest_difference(image.pixels(), case.blob(5));
        let average = average_difference(image.pixels(), case.blob(5));
        let (most, usual) = tolerance(name);
        assert!(largest <= most && average <= usual, "{name}: off by up to {largest}, {average:.2} on average");
    }
}

#[test]
fn exports_hold_the_same_pixels() {
    let topic = Topic::open("images");
    let mut count = 0;
    for case in topic.cases().filter(|case| case.words[0] == "export") {
        let extension = case.words[1];
        let format = ExportFormat::ALL.into_iter().find(|format| format.extension() == extension).unwrap();
        let image = Image::rgba8(case.number(2), case.number(3), case.blob(4).to_vec()).unwrap();
        let dds = Texture::from_levels(vec![image.clone()]).unwrap().write_dds(HeaderStyle::Legacy).unwrap();
        let file = export(&dds, format).unwrap();
        assert_eq!(file, write_image_file(&image, format).unwrap());
        let written = decode_image_file(&file).unwrap();
        assert_eq!((written.width(), written.height()), (image.width(), image.height()));
        match format {
            // Without loss here, but with loss in ImageSharp
            ExportFormat::Webp => assert_eq!(written, image),
            ExportFormat::Jpeg => {
                // How coarse the finest details of the brightness are with quality 75
                assert!(file.windows(7).any(|bytes| bytes == [56, 50, 60, 46, 51, 52, 50]));
                // The file is nearer to the original than that of ImageSharp, which stores less of the colours
                let opaque = |pixels: &[u8]| -> Vec<u8> {
                    pixels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .flat_map(|&[red, green, blue, _]| [red, green, blue, 255])
                        .collect()
                };
                let original = opaque(image.pixels());
                let ours = average_difference(written.pixels(), &original);
                let theirs = average_difference(case.blob(5), &original);
                assert!(ours <= theirs, "{ours} is worse than {theirs}");
                assert_eq!(opaque(written.pixels()), written.pixels());
            }
            _ => assert_eq!(written.pixels(), case.blob(5), "{extension}"),
        }
        count += 1;
    }
    assert_eq!(count, 18);
}

#[test]
fn a_dds_export_is_the_file_itself() {
    assert_eq!(export(b"anything", ExportFormat::Dds).unwrap(), b"anything");
    assert_eq!(export(b"anything", ExportFormat::Png).unwrap_err().0, "Failed to read DDS (0x8007000D)");
    let image = Image::rgba8(3, 2, (0..24).collect()).unwrap();
    assert_eq!(decode_dds(&write_image_file(&image, ExportFormat::Dds).unwrap()).unwrap(), image);
}

#[test]
fn image_files_are_known_by_their_name() {
    for name in ["a.dds", "A.PNG", "x/y.z/b.tga", "c.tif", "c.TIFF", "d.bmp", "e.jpg", "e.jpeg", "f.webp", ".png"] {
        assert!(is_image_file(name), "{name}");
    }
    for name in ["", "png", "a.gif", "a.png/b", "a.png\\b", "a.png.", "a.dds.dcx"] {
        assert!(!is_image_file(name), "{name}");
    }
    assert!(IMAGE_EXTENSIONS.iter().all(|extension| is_image_file(&format!("a.{extension}"))));
}

#[test]
fn other_files_are_refused() {
    for file in [&b""[..], b"GIF89a", b"text that is long enough for the header of a TGA file", &[0; 100]] {
        assert!(decode_image_file(file).is_err());
    }
    // Too large, but with a header that makes sense
    let mut targa = vec![0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 32, 8];
    targa.extend([0xFF; 5000]);
    assert!(decode_image_file(&targa).is_err());
    targa[13] = 0x40;
    targa[15] = 0x40;
    assert_eq!(decode_image_file(&targa).unwrap_err().0, "Failed to read the image (the image is too large)");
    // The `image` crate is told the largest size, so that it doesn't read the pixels first
    for (width, height) in [(16385, 1), (1, 16385)] {
        let header = [0, 0, 54, 40, width, height, 1 | 24 << 16, 0, 0, 0, 0, 0, 0];
        let mut bitmap = [b"BM", header.map(u32::to_le_bytes).as_flattened()].concat();
        bitmap.resize(54 + 4 * 16385, 0);
        let error = decode_image_file(&bitmap).unwrap_err().0;
        assert!(error.starts_with("Failed to read the image ("), "{error}");
    }
}

#[test]
fn targa_files_are_known_by_their_header() {
    // A grey pixel, and the first bytes of the header that no such file has
    let file = |start: [u8; 8]| [&start[..], &[0, 0, 0, 0, 1, 0, 1, 0, 8, 0, 7]].concat();
    assert_eq!(decode_image_file(&file([0, 0, 3, 0, 0, 0, 0, 0])).unwrap().pixels(), [7, 7, 7, 255]);
    for start in [[0, 2, 3, 0, 0, 0, 0, 0], [0, 0, 4, 0, 0, 0, 0, 0], [0, 0, 3, 0, 0, 0, 0, 24]] {
        assert!(decode_image_file(&file(start)).is_err(), "{start:?}");
    }
}

/// The C# application takes the second byte of the first of these for alpha, makes the second black and clear, and
/// fails on the last.
#[test]
fn targa_files_that_imagesharp_misreads() {
    let file =
        |start: [u8; 8], bits: u8, data: &[u8]| [&start[..], &[0, 0, 0, 0, 2, 0, 1, 0, bits, 0x20], data].concat();
    let pixels = |file: Vec<u8>| decode_image_file(&file).unwrap().into_pixels();
    let gray = file([0, 0, 3, 0, 0, 0, 0, 0], 16, &[10, 0, 20, 99]);
    assert_eq!(pixels(gray), [10, 10, 10, 255, 20, 20, 20, 255]);
    let small_colors = file([0, 1, 1, 0, 0, 2, 0, 15], 8, &[0x1F, 0, 0, 0x7C, 1, 0]);
    assert_eq!(pixels(small_colors), [255, 0, 0, 255, 0, 0, 255, 255]);
    let long_run = file([0, 0, 11, 0, 0, 0, 0, 0], 8, &[0x84, 9]);
    assert_eq!(pixels(long_run), [9, 9, 9, 255, 9, 9, 9, 255]);
}

#[test]
fn the_palette_of_a_targa_file_may_start_later() {
    let file = |first: u8, index: u8| {
        let header = [0, 1, 1, first, 0, 2, 0, 24, 0, 0, 0, 0, 2, 0, 1, 0, 8, 0x20];
        [&header[..], &[1, 2, 3, 4, 5, 6], &[first, index]].concat()
    };
    let image = decode_image_file(&file(5, 6)).unwrap();
    assert_eq!(image.pixels(), [3, 2, 1, 255, 6, 5, 4, 255]);
    assert!(decode_image_file(&file(5, 4)).is_err());
    assert!(decode_image_file(&file(5, 7)).is_err());
}

/// A TIFF file from its data and its tags: name, count, and the value or where the values are, all with 16 bits.
fn tiff(data: &[u8], tags: &[(u16, u32, u32)]) -> Vec<u8> {
    let mut file = b"II*\0".to_vec();
    file.extend((8 + data.len() as u32).to_le_bytes());
    file.extend(data);
    file.extend((tags.len() as u16).to_le_bytes());
    for (name, count, value) in tags {
        file.extend([name.to_le_bytes(), [3, 0]].as_flattened());
        file.extend([count.to_le_bytes(), value.to_le_bytes()].as_flattened());
    }
    file.extend([0; 4]);
    file
}

#[test]
fn tiff_files_have_tiles_or_their_channels_apart() {
    // Each pixel is stored as the difference to the one before
    let shorts = [8u16, 8, 8, 8, 11, 14, 3, 3, 3].map(u16::to_le_bytes);
    let data = [&[10, 1, 1, 20, 2, 2, 30, 3, 3], shorts.as_flattened()].concat();
    let size = [(256, 1, 3), (257, 1, 1), (258, 3, 17), (259, 1, 1), (262, 1, 2)];
    let layout = [(273, 3, 23), (277, 1, 3), (278, 1, 1), (279, 3, 29), (284, 1, 2), (317, 1, 2)];
    let image = decode_image_file(&tiff(&data, &[&size[..], &layout].concat())).unwrap();
    assert_eq!(image.pixels(), [10, 20, 30, 255, 11, 22, 33, 255, 12, 24, 36, 255]);

    // A tile of 16x16 pixels, of which the image has only two
    let tags = [(256, 1, 2), (257, 1, 1), (258, 1, 8), (259, 1, 1), (262, 1, 1)];
    let tiles = [(322, 1, 16), (323, 1, 16), (324, 1, 8), (325, 1, 256)];
    let image = decode_image_file(&tiff(&[5, 6].repeat(128), &[&tags[..], &tiles].concat())).unwrap();
    assert_eq!(image.pixels(), [5, 5, 5, 255, 6, 6, 6, 255]);
    // Four such tiles for each channel
    let data = [[8, 0].repeat(12), [0, 1].repeat(12), vec![0; 512]].concat();
    let size = [(256, 1, 20), (257, 1, 20), (258, 3, 8), (259, 1, 1), (262, 1, 2), (277, 1, 3)];
    let layout = [(284, 1, 2), (322, 1, 16), (323, 1, 16), (324, 12, 32), (325, 12, 32)];
    let mut file = tiff(&data, &[&size[..], &layout].concat());
    assert!(decode_image_file(&file).is_err());
    // The same, but with 8 bits for the tag that says so
    file[8 + data.len() + 2 + size.len() * 12 + 2] = 1;
    assert!(decode_image_file(&file).is_err());
}

#[test]
fn the_palette_of_a_tiff_file_needs_256_colours() {
    let tags = |colors| {
        [(256, 1, 1), (257, 1, 1), (258, 1, 8), (259, 1, 1), (262, 1, 3), (273, 1, 8), (279, 1, 1), (320, colors, 8)]
    };
    let mut data = [0; 1536];
    data[0] = 2;
    data[2 * 2 + 1] = 77;
    let read = |colors, data: &[u8]| decode_image_file(&tiff(data, &tags(colors)));
    assert_eq!(read(768, &data).unwrap().pixels(), [77, 0, 0, 255]);
    assert!(read(767, &data).is_err());
    assert!(read(768, &data[..1300]).is_err());
}

#[test]
fn a_tiff_file_with_an_absurd_size_is_refused() {
    let read = |width, height| {
        // Of two tags with the same name the last counts
        let size = [(256, 1, width), (257, 1, 1), (257, 1, height), (258, 3, 8), (259, 1, 1), (262, 1, 2)];
        let layout = [(273, 3, 8), (277, 1, 3), (278, 1, 1), (279, 3, 8), (284, 1, 2)];
        // Sizes have 32 bits here, unlike the other tags
        let mut file = tiff(&[8, 0].repeat(32), &[&size[..], &layout].concat());
        for tag in [0, 2] {
            file[8 + 64 + 2 + tag * 12 + 2] = 4;
        }
        decode_image_file(&file)
    };
    for (width, height) in [(1, u32::MAX), (u32::MAX, 1), (u32::MAX, u32::MAX), (1, 16385), (0, 1), (1, 0)] {
        assert!(read(width, height).is_err(), "{width}x{height}");
    }
}
