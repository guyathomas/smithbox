//! The fixtures: each topic has a text with a case per line and the bytes that the cases name by number.

use sb_assets::tpf::DxgiFormat;
use std::path::Path;

pub const BYTES: DxgiFormat = DxgiFormat(28);
pub const BYTES_SRGB: DxgiFormat = DxgiFormat(29);
pub const FLOAT: DxgiFormat = DxgiFormat(2);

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

fn difference(got: &[u8], want: &[u8]) -> String {
    if got.len() != want.len() {
        return format!("{} bytes instead of {}", got.len(), want.len());
    }
    let count = got.iter().zip(want).filter(|(a, b)| a != b).count();
    let first = got.iter().zip(want).position(|(a, b)| a != b).unwrap_or(0);
    format!("{count} of {} bytes differ, by up to {}, the first at {first}", got.len(), largest_difference(got, want))
}
