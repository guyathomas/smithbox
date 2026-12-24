//! The fixtures: each topic has a text with a case per line and the bytes that the cases name by number.

use sb_assets::tpf::DxgiFormat;
use sb_texture::Image;
use std::path::Path;

pub const BYTES: DxgiFormat = DxgiFormat(28);
pub const BYTES_SRGB: DxgiFormat = DxgiFormat(29);
pub const FLOAT: DxgiFormat = DxgiFormat(2);
pub const HALF: DxgiFormat = DxgiFormat(10);

pub struct Topic {
    text: String,
    blobs: Vec<Vec<u8>>,
}

pub struct Case<'a> {
    pub words: Vec<&'a str>,
    /// What the C# application says went wrong.
    pub error: Option<&'a str>,
    topic: &'a Topic,
}

impl Topic {
    pub fn open(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/texture_codec");
        let text = std::fs::read_to_string(folder.join(format!("{name}.txt"))).unwrap();
        let data = std::fs::read(folder.join(format!("{name}.bin"))).unwrap_or_default();
        let mut blobs = Vec::new();
        let mut rest = data.as_slice();
        while let Some((length, after)) = rest.split_first_chunk() {
            let (blob, after) = after.split_at(u32::from_le_bytes(*length) as usize);
            blobs.push(blob.to_vec());
            rest = after;
        }
        Self { text, blobs }
    }

    pub fn cases(&self) -> impl Iterator<Item = Case<'_>> {
        self.text.lines().map(|line| {
            let (words, error) = line.split_once(" | ").map_or((line, None), |(words, error)| (words, Some(error)));
            Case { words: words.split(' ').collect(), error, topic: self }
        })
    }
}

impl Case<'_> {
    pub fn number<T: std::str::FromStr<Err: std::fmt::Debug>>(&self, word: usize) -> T {
        self.words[word].parse().unwrap()
    }

    pub fn format(&self, word: usize) -> DxgiFormat {
        DxgiFormat(self.number(word))
    }

    pub fn flag(&self, word: usize) -> bool {
        self.words[word] == "1"
    }

    pub fn blob(&self, word: usize) -> &[u8] {
        &self.topic.blobs[self.number::<usize>(word)]
    }

    pub fn name(&self) -> String {
        self.words.join(" ")
    }
}

/// Random numbers that are the same in every run, and in the generator of the fixtures (SplitMix64).
pub struct Random(pub u64);

impl Random {
    pub fn number(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
        let z = (z ^ z >> 27).wrapping_mul(0x94D049BB133111EB);
        z ^ z >> 31
    }

    pub fn bytes(&mut self, length: usize) -> Vec<u8> {
        std::iter::repeat_with(|| self.number().to_le_bytes()).flatten().take(length).collect()
    }
}

/// FNV-1a.
pub fn digest(bytes: &[u8]) -> String {
    let hash =
        bytes.iter().fold(0xCBF29CE484222325, |hash: u64, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100000001B3));
    format!("{hash:016x}")
}

/// Compares bytes, with a short message.
pub fn assert_bytes(got: &[u8], want: &[u8], name: &str) {
    assert!(got == want, "{name}: {}", difference(got, want));
}

/// Compares pixels of which the colours were converted to or from sRGB. That takes `pow`, whose last bit depends on the
/// C library. Such a bit is only visible in floating point: with all results moved by two of the smallest steps, the
/// others stayed as they are in the fixtures.
pub fn assert_srgb_pixels(format: DxgiFormat, got: &[u8], want: &[u8], name: &str) {
    if format != FLOAT || got.len() != want.len() {
        return assert_bytes(got, want, name);
    }
    let number = |bytes: &[u8; 4]| f32::from_le_bytes(*bytes);
    for (got, want) in got.as_chunks().0.iter().map(number).zip(want.as_chunks().0.iter().map(number)) {
        assert!((got - want).abs() <= want.abs() * 3e-7, "{name}: {got} instead of {want}");
    }
}

pub fn largest_difference(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0)
}

/// The average difference of all bytes.
pub fn average_difference(a: &[u8], b: &[u8]) -> f64 {
    a.iter().zip(b).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / a.len() as f64
}

/// The pixels in steps from one number that the format can store to the next. Half floats are negative below 0.
pub fn steps(image: &Image) -> Vec<[i32; 4]> {
    if image.format() != HALF {
        return image.pixels().as_chunks::<4>().0.iter().map(|pixel| pixel.map(i32::from)).collect();
    }
    let half = |bytes: [u8; 2]| match i32::from(u16::from_le_bytes(bytes)) {
        bits @ 0..0x8000 => bits,
        bits => 0x8000 - bits,
    };
    let pixels = image.pixels().as_chunks::<8>().0;
    pixels.iter().map(|pixel| std::array::from_fn(|c| half([pixel[c * 2], pixel[c * 2 + 1]]))).collect()
}

/// The sums of the squared differences of two images in each channel, for the pixels that `counts` is true for.
pub fn squared_errors(a: &Image, b: &Image, counts: impl Fn(usize) -> bool) -> [f64; 4] {
    let mut sums = [0.0; 4];
    for (_, (a, b)) in steps(a).iter().zip(steps(b)).enumerate().filter(|(i, _)| counts(*i)) {
        for c in 0..4 {
            sums[c] += f64::from(a[c] - b[c]).powi(2);
        }
    }
    sums
}

/// Half floats with 0 in place of all that are below it, which is what BC6H without a sign can store.
pub fn without_negatives(mut image: Image) -> Image {
    assert_eq!(image.format(), HALF);
    for half in image.pixels_mut().as_chunks_mut::<2>().0.iter_mut().filter(|half| half[1] >= 0x80) {
        *half = [0; 2];
    }
    image
}

fn difference(got: &[u8], want: &[u8]) -> String {
    if got.len() != want.len() {
        return format!("{} bytes instead of {}", got.len(), want.len());
    }
    let count = got.iter().zip(want).filter(|(a, b)| a != b).count();
    let first = got.iter().zip(want).position(|(a, b)| a != b).unwrap_or(0);
    format!("{count} of {} bytes differ, by up to {}, the first at {first}", got.len(), largest_difference(got, want))
}
