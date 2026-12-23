//! How well BC6H and BC7 are encoded: at least as well as DirectXTex does it, on images like those in games.
//!
//! The images only need operations that give the same result on every platform.

use crate::common::{digest, squared_errors, without_negatives, Random, BYTES, FLOAT, HALF};
use sb_assets::tpf::DxgiFormat;
use sb_texture::{compress, convert, decompress, Image};

const BC6H: DxgiFormat = DxgiFormat(95);
const BC6H_SIGNED: DxgiFormat = DxgiFormat(96);
const BC7: DxgiFormat = DxgiFormat(98);

/// The width and height of the images.
const SIZE: usize = 64;

type Pixel = [f32; 4];

/// The pixel at a place, from the left and from the top.
type Picture = fn(f32, f32) -> Pixel;

/// A number from 0 to 1 that looks random, for each place and purpose.
fn random(x: f32, y: f32, seed: u64) -> f32 {
    let place = (x as i64 as u64) << 40 ^ (y as i64 as u64 & 0xFFFFF) << 16 ^ seed;
    (Random(place).number() >> 40) as f32 / 16777216.0
}

/// Smooth noise from 0 to 1 with finer and finer detail.
fn noise(x: f32, y: f32, seed: u64, octaves: u64) -> f32 {
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t * t * (3.0 - 2.0 * t);
    let (mut sum, mut total, mut scale) = (0.0, 0.0, 1.0);
    for octave in 0..octaves {
        let (x, y) = (x * scale, y * scale);
        let (left, top) = (x.floor(), y.floor());
        let row = |y| mix(random(left, y, seed + octave), random(left + 1.0, y, seed + octave), x - left);
        sum += mix(row(top), row(top + 1.0), y - top) / scale;
        total += 1.0 / scale;
        scale *= 2.0;
    }
    sum / total
}

/// How much of a pixel a shape covers.
fn coverage(x: f32, y: f32, inside: impl Fn(f32, f32) -> bool) -> f32 {
    let samples = (0..16).filter(|i| inside(x + (i % 4) as f32 / 4.0 + 0.125, y + (i / 4) as f32 / 4.0 + 0.125));
    samples.count() as f32 / 16.0
}

fn blend(under: [f32; 3], over: [f32; 3], amount: f32) -> [f32; 3] {
    std::array::from_fn(|c| under[c] + (over[c] - under[c]) * amount)
}

fn photo(x: f32, y: f32) -> [f32; 3] {
    let light = noise(x / 24.0, y / 24.0, 10, 5) + if noise(x / 30.0, y / 30.0, 20, 2) > 0.55 { 0.25 } else { 0.0 };
    let hue = noise(x / 40.0, y / 40.0, 30, 3);
    let grain = random(x, y, 40) * 0.05;
    [light * (0.6 + 0.5 * hue) + grain, light * 0.8 + grain, light * (1.1 - 0.7 * hue) + grain]
}

/// A round shield with a rim and a blade across, and nothing around it.
fn icon(x: f32, y: f32) -> Pixel {
    let distance = |x: f32, y: f32| ((x - 32.0) * (x - 32.0) + (y - 32.0) * (y - 32.0)).sqrt();
    let light = noise(x / 9.0, y / 9.0, 50, 3);
    let rim = coverage(x, y, |x, y| distance(x, y) > 22.0);
    let blade = coverage(x, y, |x, y| (x - y).abs() < 3.0 && distance(x, y) < 25.0);
    let color = blend([0.35 * light + 0.1, 0.1 + 0.1 * light, 0.12], [0.5 + 0.4 * light, 0.3 + 0.3 * light, 0.25], rim);
    let [r, g, b] = blend(color, [0.75 + 0.2 * light, 0.8, 0.88], blade);
    match coverage(x, y, |x, y| distance(x, y) < 27.0) {
        0.0 => [0.0; 4],
        alpha => [r, g, b, alpha],
    }
}

/// White letters that consist of random strokes, on transparent black.
fn text(x: f32, y: f32) -> Pixel {
    let alpha = coverage(x, y, |x, y| {
        let (column, line) = ((x / 9.0).floor(), (y / 13.0).floor());
        let (x, y) = (x - column * 9.0, y - line * 13.0);
        let has = |stroke: u64| random(column, line, 60 + stroke) > 0.5;
        (1.0..11.0).contains(&y)
            && (has(0) && (1.0..2.3).contains(&x)
                || has(1) && (6.0..7.3).contains(&x)
                || has(2) && (1.0..7.0).contains(&x) && y < 2.3
                || has(3) && (1.0..7.0).contains(&x) && (5.0..6.3).contains(&y)
                || has(4) && (x - y * 0.6).abs() < 0.8)
    });
    if alpha > 0.0 {
        [1.0, 1.0, 1.0, alpha]
    } else {
        [0.0; 4]
    }
}

fn gradient(x: f32, y: f32) -> Pixel {
    [x / 63.0, 0.2 + 0.4 * y / 63.0, 0.9 - 0.7 * (x + y) / 126.0, 1.0]
}

/// Light that fades out.
fn glow(x: f32, y: f32) -> Pixel {
    let distance = ((x - 32.0) * (x - 32.0) + (y - 32.0) * (y - 32.0)) / 900.0;
    let light = (1.0 - distance).max(0.0);
    [1.0, 0.5 + 0.4 * light, 0.2 + 0.5 * light * light, light * light]
}

fn normal_map(x: f32, y: f32) -> Pixel {
    let height = |x: f32, y: f32| 9.0 * noise(x / 14.0, y / 14.0, 70, 4);
    let (dx, dy) = (height(x, y + 1.0) - height(x + 2.0, y + 1.0), height(x + 1.0, y) - height(x + 1.0, y + 2.0));
    let length = (dx * dx + dy * dy + 4.0).sqrt();
    [dx / length * 0.5 + 0.5, dy / length * 0.5 + 0.5, 1.0 / length + 0.5, 1.0]
}

fn skin(x: f32, y: f32) -> Pixel {
    let light = noise(x / 30.0, y / 30.0, 80, 3) * 0.15 + noise(x / 2.5, y / 2.5, 90, 2) * 0.08;
    let red = noise(x / 12.0, y / 12.0, 100, 2) * 0.08;
    [0.68 + light + red, 0.48 + light, 0.38 + light * 0.9, 1.0]
}

/// Leaves, with their colour also where they are cut out.
fn mask(x: f32, y: f32) -> Pixel {
    let [r, g, b] = photo(x, y);
    let inside = noise(x / 10.0, y / 10.0, 110, 2) > 0.5;
    [r * 0.5, g, b * 0.3, if inside { 1.0 } else { 0.0 }]
}

fn pixel_art(x: f32, y: f32) -> Pixel {
    let [r, g, b, a] = match (noise(x / 7.0, y / 7.0, 120, 2) * 16.0) as u32 % 8 {
        0 => [20, 12, 28, 255],
        1 => [68, 36, 52, 255],
        2 => [48, 52, 109, 255],
        3 => [208, 70, 72, 255],
        4 => [52, 101, 36, 255],
        5 => [222, 238, 214, 255],
        6 => [218, 212, 94, 255],
        _ => [0, 0, 0, 0],
    };
    [r, g, b, a].map(|value| value as f32 / 255.0)
}

/// Red and green against each other, so that the line between them is at right angles to grey.
fn opposites(x: f32, y: f32) -> Pixel {
    let value = random((x / 4.0).floor(), (y / 4.0).floor(), 130);
    let value = if random(x, y, 140) > 0.5 { value } else { 1.0 - value };
    [value, 1.0 - value, 0.5, 1.0]
}

fn random_colors(x: f32, y: f32) -> Pixel {
    [random(x, y, 150), random(x, y, 151), random(x, y, 152), 1.0]
}

/// A sky with a sun many times as bright.
fn sky(x: f32, y: f32) -> Pixel {
    let distance = ((x - 40.0) * (x - 40.0) + (y - 20.0) * (y - 20.0)) / 4096.0;
    let sun = 1.0 / (0.002 + distance * 8.0);
    let height = y / 64.0;
    [0.2 + 0.3 * height + sun * 0.9, 0.35 + 0.25 * height + sun * 0.7, 0.8 - 0.2 * height + sun * 0.4, 1.0]
}

/// An evening sky, in which the colours of a block are only a few steps apart.
fn dusk(x: f32, y: f32) -> Pixel {
    let height = y / 64.0;
    [0.9 + 0.1 * height + x / 4000.0, 0.6 + 0.06 * height, 0.4 - 0.03 * height, 1.0]
}

/// A photo with lights and deep shadows.
fn lights(x: f32, y: f32) -> Pixel {
    let light = noise(x / 9.0, y / 9.0, 160, 2);
    let light = light * light * light * light * 200.0;
    let [r, g, b] = photo(x, y);
    [r * light, g * light, b * light, 1.0]
}

/// Directions, with some channels below 0.
fn directions(x: f32, y: f32) -> Pixel {
    let channel = |seed| (noise(x / 24.0, y / 24.0, seed, 3) - 0.4) * 4.0;
    [channel(170), channel(180), channel(190), 1.0]
}

fn opaque_photo(x: f32, y: f32) -> Pixel {
    let [r, g, b] = photo(x, y);
    [r, g, b, 1.0]
}

fn black_text(x: f32, y: f32) -> Pixel {
    let [r, g, b, alpha] = text(x, y);
    [r * 0.1, g * 0.1, b * 0.1, alpha]
}

const EXACT: f64 = f64::INFINITY;

/// The least peak signal-to-noise ratio of colour and alpha in dB. They are 0.1 below what was measured, and above
/// those of DirectXTex with `Bc7Use3Subsets`, which are behind.
#[rustfmt::skip]
const IMAGES: [(&str, Picture, [f64; 2]); 12] = [
    ("icon", icon, [44.1, 43.9]),                    // 43.0, 36.3
    ("text", text, [68.1, 38.1]),                    // 29.9, 16.1
    ("black_text", black_text, [47.9, 38.5]),        // 41.2, 33.8
    ("gradient", gradient, [50.2, EXACT]),           // 49.3, exact
    ("glow", glow, [53.7, 51.5]),                    // 50.8, 49.9
    ("photo", opaque_photo, [47.9, EXACT]),          // 47.5, 59.1
    ("normal_map", normal_map, [38.3, EXACT]),       // 35.5, exact
    ("skin", skin, [52.9, EXACT]),                   // 52.2, 64.2
    ("mask", mask, [47.7, EXACT]),                   // 46.8, 60.4
    ("pixel_art", pixel_art, [24.6, EXACT]),         // 22.8, 23.5
    ("opposites", opposites, [56.0, EXACT]),         // 52.9, exact
    ("random_colors", random_colors, [18.2, EXACT]), // 17.7, 45.1
];

/// For each image, the format it is encoded in and the highest root of the mean squared error, in steps from one
/// half float to the next. DirectXTex's are behind.
#[rustfmt::skip]
const HDR_IMAGES: [(&str, Picture, DxgiFormat, f64); 8] = [
    ("sky", sky, BC6H, 13.7),                          // 16.8
    ("sky", sky, BC6H_SIGNED, 14.1),                   // 17.8
    ("dusk", dusk, BC6H, 1.2),                         // 1.5
    ("dusk", dusk, BC6H_SIGNED, 2.26),                 // 2.33
    ("lights", lights, BC6H, 48.0),                    // 58.6
    ("lights", lights, BC6H_SIGNED, 48.0),             // 60.7
    ("directions", directions, BC6H, 240.0),           // 266.1
    ("directions", directions, BC6H_SIGNED, 440.0),    // 513.0
];

fn float_image(width: usize, height: usize, pixels: impl IntoIterator<Item = Pixel>) -> Image {
    let bytes = pixels.into_iter().flatten().flat_map(f32::to_le_bytes).collect();
    Image::new(FLOAT, width, height, bytes).unwrap()
}

fn draw(picture: Picture) -> Image {
    float_image(SIZE, SIZE, (0..SIZE * SIZE).map(|i| picture((i % SIZE) as f32, (i / SIZE) as f32)))
}

/// Compresses an image, and gives what becomes of it in its own format.
fn encode_and_decode(image: &Image, format: DxgiFormat) -> Image {
    decompress(&compress(image, format).unwrap(), image.format()).unwrap()
}

#[test]
fn bc7_is_encoded_at_least_as_well_as_by_directxtex() {
    for (name, picture, least) in IMAGES {
        let image = convert(&draw(picture), BYTES).unwrap();
        let decoded = encode_and_decode(&image, BC7);

        for (alpha, decoded) in image.pixels().iter().zip(decoded.pixels()).skip(3).step_by(4) {
            assert!(!matches!(alpha, 0 | 255) || alpha == decoded, "{name}: alpha {alpha} has become {decoded}");
        }

        let sums = squared_errors(&image, &decoded, |_| true);
        let ratio = |sum: f64, channels: usize| 10.0 * (255.0 * 255.0 * (SIZE * SIZE * channels) as f64 / sum).log10();
        let ratios = [ratio(sums[0] + sums[1] + sums[2], 3), ratio(sums[3], 1)];
        assert!(ratios[0] >= least[0] && ratios[1] >= least[1], "{name}: {ratios:.2?} instead of {least:?}");
    }
}

#[test]
fn bc6h_is_encoded_at_least_as_well_as_by_directxtex() {
    for (name, picture, format, highest) in HDR_IMAGES {
        let image = convert(&draw(picture), HALF).unwrap();
        let decoded = encode_and_decode(&image, format);

        let image = if format == BC6H { without_negatives(image) } else { image };
        let sums = squared_errors(&image, &decoded, |_| true);
        assert_eq!(sums[3], 0.0, "{name}: alpha is 1");
        let error = ((sums[0] + sums[1] + sums[2]) / (SIZE * SIZE * 3) as f64).sqrt();
        assert!(error <= highest, "{name} in {format:?}: {error:.2} instead of {highest}");
    }
}

/// Blocks one below the other, each of a single colour.
fn blocks_of<const N: usize>(format: DxgiFormat, colors: impl IntoIterator<Item = [u8; N]>) -> Image {
    let pixels: Vec<u8> = colors.into_iter().flat_map(|color| [color; 16]).flatten().collect();
    Image::new(format, 4, pixels.len() / N / 4, pixels).unwrap()
}

#[test]
fn single_colors_are_kept() {
    let colors = (0..=255u8).flat_map(|v| [[v, 255 - v, v ^ 0x5A, 255], [v ^ 0xA5, 0, 255, v]]);
    let image = blocks_of(BYTES, colors);
    assert_eq!(encode_and_decode(&image, BC7), image);

    // The bits of half floats up to the highest, each a colour of three far from each other
    for (format, sign) in [(BC6H, 0), (BC6H_SIGNED, 0x8000)] {
        let half = |bits: u16| bits % 0x7C00;
        let colors = (0..0x7C00).step_by(61).map(|v| [half(v), half(v + 0x2000) | sign, half(v + 0x4000), 0x3C00]);
        let colors = colors.chain([[0x7BFF, 0, 0x7BFF | sign, 0x3C00]]);
        let bytes = |color: [u16; 4]| -> [u8; 8] { std::array::from_fn(|i| color[i / 2].to_le_bytes()[i % 2]) };
        let image = blocks_of(HALF, colors.map(bytes));
        assert_eq!(encode_and_decode(&image, format), image, "{format:?}");
    }
}

/// No gain in colour makes up for a block that is not quite opaque or not quite clear any more. In these two there is
/// much to gain.
#[test]
fn alpha_is_exact_where_it_is_the_same_throughout() {
    const COLORS: [[u8; 3]; 4] = [[51, 173, 185], [86, 69, 193], [12, 78, 30], [240, 243, 156]];
    #[rustfmt::skip]
    const LINE: [[u8; 3]; 16] = [
        [156, 93, 156], [220, 39, 213], [144, 104, 141], [203, 56, 199],
        [34, 195, 37], [129, 114, 128], [4, 218, 7], [202, 57, 197],
        [222, 38, 215], [198, 56, 197], [132, 112, 131], [165, 83, 162],
        [160, 90, 157], [218, 42, 214], [50, 181, 53], [224, 36, 219],
    ];
    let clear = [0, 0, 1, 1, 2, 2, 1, 1, 2, 0, 1, 0, 3, 1, 1, 1].map(|color: usize| COLORS[color]);
    for (colors, alpha) in [(clear, 0), (LINE, 255)] {
        let pixels = colors.iter().flat_map(|[r, g, b]| [*r, *g, *b, alpha]).collect();
        let decoded = encode_and_decode(&Image::new(BYTES, 4, 4, pixels).unwrap(), BC7);
        assert!(decoded.pixels().iter().skip(3).step_by(4).all(|value| *value == alpha), "alpha {alpha}");
    }
}

#[test]
fn values_that_do_not_fit_are_limited() {
    const HIGHEST: f32 = 65504.0;
    let values =
        [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30, 65520.0, -2.0, -0.0, 1e-30, f32::MIN_POSITIVE];
    let unsigned = [0.0, HIGHEST, 0.0, HIGHEST, 0.0, HIGHEST, 0.0, 0.0, 0.0, 0.0];
    let signed = [0.0, HIGHEST, -HIGHEST, HIGHEST, -HIGHEST, HIGHEST, -2.0, 0.0, 0.0, 0.0];
    for (format, limited) in [(BC6H, unsigned), (BC6H_SIGNED, signed)] {
        let blocks = |values: [f32; 10]| {
            float_image(4, 40, values.into_iter().flat_map(|value| [[value, value, value, 1.0]; 16]))
        };
        assert_eq!(encode_and_decode(&blocks(values), format), blocks(limited), "{format:?}");

        // All of them in a block, in different places
        let mixed = (0..50).flat_map(|i| {
            (0..16).map(move |pixel| std::array::from_fn(|c| values[(pixel * (i % 7 + 1) + c * i + i) % 10]))
        });
        let decoded = encode_and_decode(&float_image(4, 200, mixed), format);
        assert!(decoded.pixels().as_chunks().0.iter().all(|bytes| f32::from_le_bytes(*bytes).is_finite()));
    }
}

/// These change with the encoder, but not from one kind of computer to another.
#[test]
fn the_same_is_encoded_everywhere() {
    let encode = |pictures: &[Picture], format| {
        let blocks: Vec<u8> =
            pictures.iter().flat_map(|picture| compress(&draw(*picture), format).unwrap().into_pixels()).collect();
        digest(&blocks)
    };
    let hdr = [sky, dusk, lights, directions];
    let digests = [encode(&IMAGES.map(|(_, picture, _)| picture), BC7), encode(&hdr, BC6H), encode(&hdr, BC6H_SIGNED)];
    assert_eq!(digests, ["8447adc34d494989", "779332c9086e9236", "3b370a1d9b1ed31d"]);
}
