//! Compares with what C# reads from the same files (`parity-app/Generators/RendererAnimationData.cs`), then what the C#
//! can't show: damaged files, threads and sharing.

mod allocations;
mod clips;
mod damaged;
mod models;
mod packages;
mod poses;
mod scenes;
mod sibcam;

use sb_containers::ReadOptions;
use sb_contract::ProjectType;
use sb_io::numerics::Matrix4x4;
use sb_io::Vector4;
use sb_resources::animation_data::{AnimationReader, QsTransform};
use serde_json::Value;
use std::path::PathBuf;

const OPTIONS: ReadOptions = ReadOptions { ignore_asserts: false, dcx_fallback: None };

fn path(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "animation_data", name].iter().collect()
}

fn file(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// A file without its DCX.
fn unpacked(name: &str) -> Vec<u8> {
    sb_containers::unwrap_dcx(&file(name), &OPTIONS).unwrap().0.into_owned()
}

fn json(name: &str) -> Value {
    serde_json::from_slice(&file(name)).unwrap()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn integer(value: &Value) -> i64 {
    value.as_i64().unwrap()
}

/// Numbers with a space between them.
fn floats(value: &Value) -> Vec<f32> {
    text(value).split_whitespace().map(|number| number.parse().unwrap()).collect()
}

fn float(value: &Value) -> f32 {
    // Values that aren't finite are texts
    value.as_f64().map_or_else(|| text(value).parse().unwrap(), |value| value as f32)
}

fn game(value: &Value) -> ProjectType {
    text(value).parse().unwrap()
}

fn reader(game: ProjectType) -> AnimationReader {
    AnimationReader::new(game, OPTIONS).unwrap()
}

/// `None` as the -1 it is in C#.
fn number(index: Option<usize>) -> i64 {
    index.map_or(-1, |index| index as i64)
}

fn numbers(indices: impl IntoIterator<Item = Option<usize>>) -> String {
    indices.into_iter().map(|index| number(index).to_string()).collect::<Vec<_>>().join(" ")
}

/// How far a number may be from that of the C#. The C runtimes of Windows and Linux round sines differently, in Rust as
/// in C#, and the fixtures are from Linux.
#[derive(Clone, Copy)]
enum Match {
    Exact,
    Sines,
}

fn assert_same(actual: &[f32], expected: &[f32], how: Match, what: impl Fn() -> String) {
    let tolerance = match how {
        Match::Sines if !cfg!(target_os = "linux") => 1e-4,
        _ => 0.0,
    };
    let is_same = |(a, e): (&f32, &f32)| {
        a.to_bits() == e.to_bits() || (a.is_nan() && e.is_nan()) || (a - e).abs() <= tolerance * e.abs().max(1.0)
    };
    assert_eq!(actual.len(), expected.len(), "{}", what());
    assert!(actual.iter().zip(expected).all(is_same), "{}\n  is {actual:?}\n not {expected:?}", what());
}

/// The numbers of a .bin fixture, which the tests ask for in the order in which the generator wrote them.
struct Values {
    numbers: Vec<f32>,
    at: usize,
}

impl Values {
    fn read(name: &str) -> Self {
        let bytes = file(name);
        Self { numbers: bytes.as_chunks().0.iter().map(|&bytes| f32::from_le_bytes(bytes)).collect(), at: 0 }
    }

    fn check(&mut self, actual: &[f32], how: Match, what: impl Fn() -> String) {
        let expected = &self.numbers[self.at..self.at + actual.len()];
        self.at += actual.len();
        assert_same(actual, expected, how, what);
    }

    fn check_matrix(&mut self, actual: &Matrix4x4, how: Match, what: impl Fn() -> String) {
        self.check(&actual.rows().map(|r| [r.x, r.y, r.z, r.w]).concat(), how, what);
    }

    fn finish(self) {
        assert_eq!(self.at, self.numbers.len(), "Not everything was compared.");
    }
}

fn vector(v: Vector4) -> [f32; 4] {
    [v.x, v.y, v.z, v.w]
}

fn transform(t: &QsTransform) -> [f32; 10] {
    let QsTransform { translation: t, rotation: r, scale: s } = *t;
    [t.x, t.y, t.z, r.x, r.y, r.z, r.w, s.x, s.y, s.z]
}
