//! BC6H and BC7: decoded as DirectXTex does, and encoded at least as well.

use std::collections::BTreeMap;

use half::f16;
use sb_texture::block::{bc6h, bc7, Block};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/bc7");

/// As many as the generator makes for each mode and for each digest.
const BLOCKS_PER_MODE: usize = 4096;
const BLOCKS_PER_DIGEST: usize = 512;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{FIXTURES}/{name}")).unwrap()
}

/// The generator's random numbers.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
        let z = (z ^ z >> 27).wrapping_mul(0x94D049BB133111EB);
        z ^ z >> 31
    }

    fn block(&mut self) -> [u8; 16] {
        let low = u128::from(self.next());
        (low | u128::from(self.next()) << 64).to_le_bytes()
    }
}

/// Random blocks whose lowest bits are the prefix.
fn random_blocks(seed: u64, prefix: u8, bits: u32) -> Vec<[u8; 16]> {
    let mut random = SplitMix64(seed);
    let mut blocks: Vec<_> = (0..BLOCKS_PER_MODE).map(|_| random.block()).collect();
    for block in &mut blocks {
        block[0] = (u32::from(block[0]) >> bits << bits) as u8 | prefix;
    }
    blocks
}

/// FNV-1a.
fn digest(bytes: impl IntoIterator<Item = u8>) -> String {
    let hash = bytes
        .into_iter()
        .fold(0xCBF29CE484222325, |hash: u64, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100000001B3));
    format!("{hash:016x}")
}

/// The digests of the pixels of every 512 blocks.
fn digests(blocks: &[[u8; 16]], pixels: impl Fn(&[u8; 16]) -> Vec<u8>) -> Vec<String> {
    blocks.chunks(BLOCKS_PER_DIGEST).map(|blocks| digest(blocks.iter().flat_map(&pixels))).collect()
}

fn expected_digests() -> BTreeMap<String, Vec<String>> {
    serde_json::from_slice(&fixture("digests.json")).unwrap()
}

#[test]
fn decodes_bc7_as_directxtex() {
    for sample in fixture("bc7.bin").as_chunks::<{ 16 + 64 }>().0 {
        let (block, pixels) = sample.split_first_chunk().unwrap();
        assert_eq!(bc7::decode(block).as_flattened(), pixels, "{block:02x?}");
    }

    let expected = expected_digests();
    for mode in 0..=8 {
        // The mode is the number of zero bits before the first one. Eight of them are reserved
        let blocks = random_blocks(mode, (1u32 << mode) as u8, 8.min(mode as u32 + 1));
        let digests = digests(&blocks, |block| bc7::decode(block).as_flattened().to_vec());
        assert_eq!(digests, expected[&format!("bc7 {mode}")], "mode {mode}");
    }
}

#[test]
fn decodes_bc6h_as_directxtex() {
    let bytes = |pixels: Block<f32>| -> Vec<u8> { pixels.iter().flatten().flat_map(|v| v.to_le_bytes()).collect() };
    let expected = expected_digests();

    for (signed, name) in [(false, "unsigned"), (true, "signed")] {
        for sample in fixture(&format!("bc6h_{name}.bin")).as_chunks::<{ 16 + 256 }>().0 {
            let (block, pixels) = sample.split_first_chunk().unwrap();
            assert_eq!(bytes(bc6h::decode(block, signed)), pixels, "{name} {block:02x?}");
        }

        // 00 and 01 are whole prefixes. The others have 5 bits
        for prefix in (0..32).filter(|prefix| prefix & 3 >= 2 || *prefix < 2) {
            let blocks = random_blocks(100 + u64::from(prefix), prefix, if prefix < 2 { 2 } else { 5 });
            let digests = digests(&blocks, |block| bytes(bc6h::decode(block, signed)));
            assert_eq!(digests, expected[&format!("bc6h {name} {prefix}")], "{name} {prefix:#04x}");
        }
    }
}

// Images like those in games. They only need operations that give the same result on every platform

/// The width and height of the images.
const SIZE: usize = 64;

type Pixel = [f32; 4];

/// The pixel at a place, from the left and from the top.
type Image = fn(f32, f32) -> Pixel;

/// A number from 0 to 1 that looks random, for each place and purpose.
fn random(x: f32, y: f32, seed: u64) -> f32 {
    let place = (x as i64 as u64) << 40 ^ (y as i64 as u64 & 0xFFFFF) << 16 ^ seed;
    (SplitMix64(place).next() >> 40) as f32 / 16777216.0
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

/// The blocks of an image, row by row.
fn blocks(image: Image) -> Vec<Block<f32>> {
    let block = |i: usize| {
        let (left, top) = (i % (SIZE / 4) * 4, i / (SIZE / 4) * 4);
        std::array::from_fn(|i| image((left + i % 4) as f32, (top + i / 4) as f32))
    };
    (0..SIZE * SIZE / 16).map(block).collect()
}

fn blocks_rgba8(image: Image) -> Vec<Block<u8>> {
    let byte = |value: f32| (value * 255.0 + 0.5) as u8;
    blocks(image).iter().map(|block| block.map(|pixel| pixel.map(byte))).collect()
}

/// A sky with a sun many times as bright.
fn sky(x: f32, y: f32) -> Pixel {
    let distance = ((x - 40.0) * (x - 40.0) + (y - 20.0) * (y - 20.0)) / 4096.0;
    let sun = 1.0 / (0.002 + distance * 8.0);
    let height = y / 64.0;
    [0.2 + 0.3 * height + sun * 0.9, 0.35 + 0.25 * height + sun * 0.7, 0.8 - 0.2 * height + sun * 0.4, 1.0]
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
const IMAGES: [(&str, Image, [f64; 2]); 12] = [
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

/// For each image, whether it is encoded as signed and the highest root of the mean squared error, in steps from one
/// half float to the next. DirectXTex's are behind.
#[rustfmt::skip]
const HDR_IMAGES: [(&str, Image, bool, f64); 6] = [
    ("sky", sky, false, 13.7),                  // 16.8
    ("sky", sky, true, 14.1),                   // 17.8
    ("lights", lights, false, 48.0),            // 58.6
    ("lights", lights, true, 48.0),             // 60.7
    ("directions", directions, false, 240.0),   // 266.1
    ("directions", directions, true, 440.0),    // 513.0
];

#[test]
fn encodes_bc7_at_least_as_well_as_directxtex() {
    for (name, image, least) in IMAGES {
        let blocks = blocks_rgba8(image);
        let encoded = bc7::encode(&blocks);

        let mut sums = [0.0; 4];
        for (block, encoded) in blocks.iter().zip(&encoded) {
            for (pixel, decoded) in block.iter().zip(bc7::decode(encoded)) {
                for c in 0..4 {
                    sums[c] += f64::from(pixel[c].abs_diff(decoded[c])).powi(2);
                }
                if matches!(pixel[3], 0 | 255) {
                    assert_eq!(decoded[3], pixel[3], "opaque and transparent pixels stay so: {name} {block:?}");
                }
            }
        }

        let ratio = |sum: f64, channels: usize| 10.0 * (255.0 * 255.0 * (SIZE * SIZE * channels) as f64 / sum).log10();
        let ratios = [ratio(sums[0] + sums[1] + sums[2], 3), ratio(sums[3], 1)];
        assert!(ratios[0] >= least[0] && ratios[1] >= least[1], "{name}: {ratios:.2?} instead of {least:?}");
    }
}

/// The bits of a half float as a number, negative for a negative one.
fn half_steps(value: f32) -> i32 {
    let bits = i32::from(f16::from_f32(value).to_bits());
    if bits & 0x8000 == 0 {
        bits
    } else {
        0x8000 - bits
    }
}

#[test]
fn encodes_bc6h_at_least_as_well_as_directxtex() {
    for (name, image, signed, highest) in HDR_IMAGES {
        let blocks = blocks(image);
        let encoded = bc6h::encode(&blocks, signed);

        let mut sum = 0.0;
        for (block, encoded) in blocks.iter().zip(&encoded) {
            for (pixel, decoded) in block.iter().zip(bc6h::decode(encoded, signed)) {
                for c in 0..3 {
                    // Unsigned blocks can't have values below 0
                    let wanted = if signed { pixel[c] } else { pixel[c].max(0.0) };
                    sum += f64::from(half_steps(wanted) - half_steps(decoded[c])).powi(2);
                }
                assert_eq!(decoded[3], 1.0);
            }
        }
        let error = (sum / (SIZE * SIZE * 3) as f64).sqrt();
        assert!(error <= highest, "{name}, signed {signed}: {error:.2} instead of {highest}");
    }
}

#[test]
fn keeps_single_colors() {
    let values = 0..=255u8;
    let colors: Vec<_> = values.flat_map(|v| [[v, 255 - v, v ^ 0x5A, 255], [v ^ 0xA5, 0, 255, v]]).collect();
    let encoded = bc7::encode(&colors.iter().map(|color| [*color; 16]).collect::<Vec<_>>());
    for (color, encoded) in colors.iter().zip(&encoded) {
        assert_eq!(bc7::decode(encoded), [*color; 16]);
    }

    // The bits of half floats up to the highest, each a colour of three far from each other
    for signed in [false, true] {
        let half = |bits: u16| f16::from_bits(bits % 0x7C00).to_f32();
        let sign = if signed { -1.0 } else { 1.0 };
        let colors = (0..0x7C00).step_by(61).map(|v| [half(v), half(v + 0x2000) * sign, half(v + 0x4000), 1.0]);
        let colors: Vec<_> = colors.chain([[half(0x7BFF), 0.0, half(0x7BFF) * sign, 1.0]]).collect();
        let encoded = bc6h::encode(&colors.iter().map(|color| [*color; 16]).collect::<Vec<_>>(), signed);
        for (color, encoded) in colors.iter().zip(&encoded) {
            assert_eq!(bc6h::decode(encoded, signed), [*color; 16], "signed {signed}");
        }
    }
}

#[test]
fn encodes_values_that_do_not_fit() {
    let values =
        [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30, 65520.0, -2.0, -0.0, 1e-30, f32::MIN_POSITIVE];
    let highest = f16::MAX.to_f32();
    let unsigned = [0.0, highest, 0.0, highest, 0.0, highest, 0.0, 0.0, 0.0, 0.0];
    let signed = [0.0, highest, -highest, highest, -highest, highest, -2.0, 0.0, 0.0, 0.0];
    for (is_signed, expected) in [(false, unsigned), (true, signed)] {
        for (value, expected) in values.iter().zip(expected) {
            let encoded = bc6h::encode(&[[[*value; 4]; 16]], is_signed);
            assert_eq!(bc6h::decode(&encoded[0], is_signed), [[expected, expected, expected, 1.0]; 16], "{value}");
        }

        // All of them in a block, in different places
        let mixed: Vec<Block<f32>> = (0..50)
            .map(|i| {
                std::array::from_fn(|pixel| std::array::from_fn(|c| values[(pixel * (i % 7 + 1) + c * i + i) % 10]))
            })
            .collect();
        for encoded in bc6h::encode(&mixed, is_signed) {
            assert!(bc6h::decode(&encoded, is_signed).as_flattened().iter().all(|value| value.is_finite()));
        }
    }
}

#[test]
fn encodes_the_same_everywhere() {
    let ldr: Vec<_> = IMAGES.iter().flat_map(|(_, image, _)| blocks_rgba8(*image).into_iter().step_by(5)).collect();
    let hdr: Vec<_> = HDR_IMAGES.iter().flat_map(|(_, image, ..)| blocks(*image).into_iter().step_by(5)).collect();
    let encode = || [bc7::encode(&ldr), bc6h::encode(&hdr, false), bc6h::encode(&hdr, true)];

    let with_threads = |count| rayon::ThreadPoolBuilder::new().num_threads(count).build().unwrap().install(encode);
    let encoded = with_threads(1);
    assert!(with_threads(3) == encoded, "the number of threads makes a difference");

    let in_batches: Vec<_> = ldr.chunks(7).flat_map(bc7::encode).collect();
    assert!(in_batches == encoded[0], "the size of a batch makes a difference");
    assert!(bc7::encode(&[]).is_empty() && bc6h::encode(&[], true).is_empty());

    // They change with the encoder, but not from one kind of computer to another
    let digests = encoded.map(|blocks| digest(blocks.into_iter().flatten()));
    assert_eq!(digests, ["7bff4e4ac6acb98b", "c88e30fe1c6c36cd", "e0657a7a3ef5c051"]);
}
