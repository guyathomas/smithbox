//! What the tests share with the generator, and how they compare.

use std::path::PathBuf;
use std::sync::OnceLock;

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fbx").join(name)
}

pub fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

pub fn text(name: &str) -> String {
    String::from_utf8(bytes(name)).unwrap()
}

/// The generator's random numbers: SplitMix64.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = self.0;
        let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    pub fn float(&mut self, range: f32) -> f32 {
        ((self.next() >> 40) as i32 - 0x80_0000) as f32 / 8388608.0 * range
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

/// FNV-1a.
pub fn hash(data: &[u8]) -> String {
    let hash =
        data.iter().fold(0xCBF2_9CE4_8422_2325u64, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    format!("{hash:016X}")
}

/// Changes a file as the generator does.
pub fn damage(bytes: &[u8], seed: u64) -> Vec<u8> {
    const CHARACTERS: &[u8; 15] = b" ,:;*{}\"\n&a-1.|";
    let mut rng = Rng(seed);
    let mut data = bytes.to_vec();
    for _ in 0..1 + rng.below(3) {
        if data.is_empty() {
            break;
        }
        let at = rng.below(data.len());
        match rng.below(12) {
            0 => data.truncate(at),
            1 => {
                let count = (data.len() - at).min(1 + rng.below(4));
                data.drain(at..at + count);
            }
            2 => data.insert(at, CHARACTERS[rng.below(15)]),
            3 | 4 => data[at] ^= 1 << rng.below(8),
            5 | 6 => data[at] = CHARACTERS[rng.below(15)],
            7 | 8 => data[at] = rng.below(4) as u8,
            _ => data[at] = rng.next() as u8,
        }
    }
    data
}

/// A number as its bits, as the generator writes it.
pub fn parse_f32(token: &str) -> f32 {
    match token {
        "#NaN" => f32::NAN,
        _ => f32::from_bits(u32::from_str_radix(token.strip_prefix('#').unwrap(), 16).unwrap()),
    }
}

pub fn parse_f64(token: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(token.strip_prefix('$').unwrap(), 16).unwrap())
}

/// Whether sine, cosine and the arc tangent give the same bits here as where the fixtures were made. .NET and Rust both
/// use those of the system, so results that depend on them can only be compared exactly if they do. The hashes of such
/// results aren't compared at all otherwise.
pub fn has_same_math() -> bool {
    static SAME: OnceLock<bool> = OnceLock::new();
    *SAME.get_or_init(|| {
        let same = text("math_functions.txt").lines().all(|line| {
            let mut tokens = line.split(' ');
            if tokens.next() == Some("single") {
                let [angle, sin, cos] = [(); 3].map(|()| parse_f32(tokens.next().unwrap()));
                angle.sin_cos() == (sin, cos)
            } else {
                let [y, x, atan, sin, cos] = [(); 5].map(|()| parse_f64(tokens.next().unwrap()));
                y.atan2(x) == atan && atan.sin_cos() == (sin, cos)
            }
        });
        if !same {
            println!(
                "The math functions of this system differ from those of the fixtures: comparing with a tolerance."
            );
        }
        same
    })
}

/// Compares two texts with numbers. Where the system's math functions differ, floats may as well.
pub fn assert_same_text(name: &str, actual: &str, expected: &str) {
    let (mut actual_lines, mut expected_lines) = (actual.lines(), expected.lines());
    for number in 1.. {
        let (actual, expected) = (actual_lines.next(), expected_lines.next());
        if (actual, expected) == (None, None) {
            break;
        }
        let same = actual.zip(expected).is_some_and(|(a, b)| is_same_line(a, b));
        assert!(same, "{name}, line {number}:\n  is {actual:?}\n not {expected:?}");
    }
}

pub fn is_same_line(a: &str, b: &str) -> bool {
    if a == b || has_same_math() {
        return a == b;
    }
    let (a, b) = (a.split([' ', ',']), b.split([' ', ',']));
    a.clone().count() == b.clone().count()
        && a.zip(b).all(|(a, b)| a == b || (a.starts_with('#') && b.starts_with('#') && is_near(a, b)))
}

fn is_near(a: &str, b: &str) -> bool {
    let (a, b) = (parse_f32(a), parse_f32(b));
    (a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-4 * a.abs().max(1.0)
}
