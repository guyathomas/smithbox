//! Image files other than DDS, compared with ImageSharp.

use crate::common::{average_difference, largest_difference, Topic, BYTES};
use sb_texture::dds::{HeaderStyle, Texture};
use sb_texture::{decode_dds, decode_image_file, export, is_image_file, write_image_file, ExportFormat, Image};

/// How far the pixels of a file may be off, at most and on average. Most formats leave no choice.
fn tolerance(name: &str) -> (u8, f64) {
    match name {
        // 5 bits become 8 by rounding here, but by repeating bits in ImageSharp.
        "bmp_bit16" => (1, 0.1),
        // The colours are stored at a lower resolution. They are interpolated here, but repeated in ImageSharp, and the
        // picture is full of hard edges. 74 and 7.2 were measured.
        "jpeg_ycbcrratio420" | "jpeg_ycbcrratio422" => (80, 7.5),
        // Decoders may round as they like, also from one processor to the next: 2 and 0.32 were measured on x86-64.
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
                // The file is nearer to the original than that of ImageSharp, which stores less of the colours.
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
    assert!(decode_image_file(&targa).is_err());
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
