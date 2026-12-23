//! Compares with fixtures written by the C# application (tauri/parity-app/Generators/HavokAnimCodec.cs).

mod damaged;
mod documents;
mod encoded;
mod motion;
mod numbers;
mod quantized;
mod spline;
mod transforms;

use sb_anim::QsTransform;
use sb_io::{Quaternion, Vector3};
use serde_json::Value;
use std::path::PathBuf;

fn fixture(name: &str) -> Vec<u8> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "anim_codec", name].iter().collect();
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn json(name: &str) -> Value {
    serde_json::from_slice(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The generator writes what JSON has no number for as text.
fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or_else(|| value.as_str().unwrap().parse().unwrap())
}

fn list(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

/// The items of a file that has the size of each before it.
fn items(name: &str) -> Vec<Vec<u8>> {
    let data = fixture(name);
    let mut rest = Values(&data);
    let mut items = Vec::new();
    while !rest.0.is_empty() {
        items.push(rest.bytes().to_vec());
    }
    items
}

/// Little-endian values, taken from the front.
struct Values<'a>(&'a [u8]);

impl<'a> Values<'a> {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let (value, rest) = self.0.split_first_chunk().unwrap();
        self.0 = rest;
        *value
    }

    fn byte(&mut self) -> u8 {
        self.take::<1>()[0]
    }

    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take())
    }

    fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.take())
    }

    fn f32(&mut self) -> f32 {
        f32::from_le_bytes(self.take())
    }

    fn transform(&mut self) -> QsTransform {
        let [x, y, z, qx, qy, qz, qw, sx, sy, sz] = std::array::from_fn(|_| self.f32());
        QsTransform {
            translation: Vector3::new(x, y, z),
            rotation: Quaternion { x: qx, y: qy, z: qz, w: qw },
            scale: Vector3::new(sx, sy, sz),
        }
    }

    /// After their count.
    fn bytes(&mut self) -> &'a [u8] {
        let count = self.u32() as usize;
        let (bytes, rest) = self.0.split_at(count);
        self.0 = rest;
        bytes
    }

    /// After their count.
    fn u32s(&mut self) -> Vec<u32> {
        (0..self.u32()).map(|_| self.u32()).collect()
    }
}

fn floats(transform: &QsTransform) -> [f32; 10] {
    let QsTransform { translation: t, rotation: q, scale: s } = transform;
    [t.x, t.y, t.z, q.x, q.y, q.z, q.w, s.x, s.y, s.z]
}

/// The same bits, except that any NaN is as good as another.
fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
}

#[track_caller]
fn assert_same(expected: &[f32], actual: &[f32], what: &str) {
    let equal = expected.len() == actual.len() && expected.iter().zip(actual).all(|(&a, &b)| same(a, b));
    assert!(equal, "{what}: {expected:?} in C#, {actual:?} here");
}

fn append(bytes: &mut Vec<u8>, floats: impl IntoIterator<Item = f32>) {
    bytes.extend(floats.into_iter().flat_map(f32::to_le_bytes));
}

/// As the generator's: FNV-1a over 32-bit words, with NaNs made the same first.
fn hash(data: &[u8]) -> u32 {
    let (words, rest) = data.as_chunks();
    let words = words.iter().map(|&word| match f32::from_le_bytes(word).is_nan() {
        true => f32::NAN.to_bits(),
        false => u32::from_le_bytes(word),
    });
    words.chain(rest.iter().map(|&byte| byte.into())).fold(0x811C_9DC5, |hash, v| (hash ^ v).wrapping_mul(0x0100_0193))
}
