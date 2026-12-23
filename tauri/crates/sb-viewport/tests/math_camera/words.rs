//! Reads the files of `RendererMathCamera.cs`, and compares.

use sb_io::{Matrix4x4, Quaternion, Vector2, Vector3, Vector4};
use sb_viewport::BoundingBox;

use crate::LIBRARY;

pub struct Words {
    words: std::vec::IntoIter<u32>,
    pub case: String,
    wrong: Vec<String>,
}

impl Words {
    pub fn open(name: &str) -> Self {
        let path = format!("{}/tests/fixtures/math_camera/{name}.bin", env!("CARGO_MANIFEST_DIR"));
        let data = std::fs::read(path).unwrap();
        let words: Vec<u32> = data.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        Self { words: words.into_iter(), case: String::new(), wrong: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.words.len() == 0
    }

    pub fn word(&mut self) -> u32 {
        self.words.next().expect("the fixture is too short")
    }

    pub fn int(&mut self) -> i32 {
        self.word() as i32
    }

    pub fn flag(&mut self) -> bool {
        self.word() != 0
    }

    pub fn float(&mut self) -> f32 {
        f32::from_bits(self.word())
    }

    pub fn floats<const N: usize>(&mut self) -> [f32; N] {
        std::array::from_fn(|_| self.float())
    }

    pub fn vector2(&mut self) -> Vector2 {
        let [x, y] = self.floats();
        Vector2::new(x, y)
    }

    pub fn vector3(&mut self) -> Vector3 {
        let [x, y, z] = self.floats();
        Vector3::new(x, y, z)
    }

    pub fn quaternion(&mut self) -> Quaternion {
        let [x, y, z, w] = self.floats();
        Quaternion::new(x, y, z, w)
    }

    pub fn matrix(&mut self) -> Matrix4x4 {
        Matrix4x4::from_rows(std::array::from_fn(|_| {
            let [x, y, z, w] = self.floats();
            Vector4::new(x, y, z, w)
        }))
    }

    pub fn bounds(&mut self) -> BoundingBox {
        BoundingBox::new(self.vector3(), self.vector3())
    }

    /// Reads what C# has and compares it bit for bit.
    pub fn exact(&mut self, name: &str, actual: impl Floats) {
        self.close(name, actual, 0.0);
    }

    /// Reads what C# has. It may differ by `tolerance`, and by that part of numbers over 1.
    pub fn close(&mut self, name: &str, actual: impl Floats, tolerance: f32) {
        let actual = actual.list();
        let expected: Vec<f32> = actual.iter().map(|_| self.float()).collect();
        self.compare(name, &actual, &expected, tolerance);
    }

    /// A quaternion and its opposite are the same rotation. Which one it is can hang on the last bit.
    pub fn rotation(&mut self, name: &str, actual: Quaternion, tolerance: f32) {
        let expected = self.quaternion();
        self.compare(name, &same_side(actual, expected).list(), &expected.list(), tolerance);
    }

    /// Angles: half a turn to the left and to the right are the same.
    pub fn angles(&mut self, name: &str, actual: Vector3) {
        let expected = self.vector3();
        let turn = |a: f32, e: f32| if (a - e).abs() > 6.0 { a - std::f32::consts::TAU.copysign(a) } else { a };
        let actual = Vector3::new(turn(actual.x, expected.x), turn(actual.y, expected.y), turn(actual.z, expected.z));
        self.compare(name, &actual.list(), &expected.list(), LIBRARY);
    }

    pub fn compare(&mut self, name: &str, actual: &[f32], expected: &[f32], tolerance: f32) {
        let is_same = |(a, e): (&f32, &f32)| {
            a.to_bits() == e.to_bits()
                || (a.is_nan() && e.is_nan())
                || (tolerance > 0.0 && (a - e).abs() <= tolerance * e.abs().max(1.0))
        };
        if !actual.iter().zip(expected).all(is_same) {
            self.wrong.push(format!("{name}, case {}: {expected:?} in C#, {actual:?} here", self.case));
        }
    }

    pub fn same<T: PartialEq + std::fmt::Debug>(&mut self, name: &str, actual: T, expected: T) {
        if actual != expected {
            self.wrong.push(format!("{name}, case {}: {expected:?} in C#, {actual:?} here", self.case));
        }
    }

    pub fn finish(self) {
        let first: Vec<&String> = self.wrong.iter().take(20).collect();
        assert!(first.is_empty(), "{} differences:\n{first:#?}", self.wrong.len());
        assert!(self.is_empty(), "the fixture has more than the test reads");
    }
}

pub fn same_side(actual: Quaternion, expected: Quaternion) -> Quaternion {
    let [a, e] = [actual, expected].map(sb_io::Vector4::from);
    if a.dot(e) < 0.0 {
        -actual
    } else {
        actual
    }
}

pub trait Floats {
    fn list(&self) -> Vec<f32>;
}

impl Floats for f32 {
    fn list(&self) -> Vec<f32> {
        vec![*self]
    }
}

impl Floats for Vector2 {
    fn list(&self) -> Vec<f32> {
        vec![self.x, self.y]
    }
}

impl Floats for Vector3 {
    fn list(&self) -> Vec<f32> {
        vec![self.x, self.y, self.z]
    }
}

impl Floats for Quaternion {
    fn list(&self) -> Vec<f32> {
        vec![self.x, self.y, self.z, self.w]
    }
}

impl Floats for Matrix4x4 {
    fn list(&self) -> Vec<f32> {
        self.rows().iter().flat_map(|row| [row.x, row.y, row.z, row.w]).collect()
    }
}

impl Floats for BoundingBox {
    fn list(&self) -> Vec<f32> {
        [self.min.list(), self.max.list()].concat()
    }
}
