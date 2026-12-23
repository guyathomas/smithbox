//! Compares `sb_io::numerics` with what .NET calculates (tauri/parity, NumericsFixtures.cs), bit for bit.

use std::collections::BTreeMap;

use sb_io::numerics::Plane;
use sb_io::{Matrix4x4, Quaternion, Vector2, Vector3, Vector4};

struct Outputs<'a> {
    expected: std::slice::Iter<'a, f32>,
    case: usize,
    wrong: BTreeMap<&'static str, Vec<String>>,
}

impl Outputs<'_> {
    fn check(&mut self, name: &'static str, actual: &[f32], tolerance: f32) {
        let expected: Vec<f32> = self.expected.by_ref().take(actual.len()).copied().collect();
        assert_eq!(expected.len(), actual.len(), "{name}: the fixture is too short");
        let same = actual.iter().zip(&expected).all(|(a, e)| {
            a.to_bits() == e.to_bits() || (a.is_nan() && e.is_nan()) || (a - e).abs() <= tolerance * e.abs().max(1.0)
        });
        if !same {
            let text = format!("case {}: {expected:?} in .NET, {actual:?} here", self.case);
            self.wrong.entry(name).or_default().push(text);
        }
    }

    fn exact(&mut self, name: &'static str, actual: impl Floats) {
        self.check(name, &actual.floats(), 0.0);
    }

    fn close(&mut self, name: &'static str, actual: impl Floats) {
        self.check(name, &actual.floats(), 1e-5);
    }
}

trait Floats {
    fn floats(&self) -> Vec<f32>;
}

impl Floats for f32 {
    fn floats(&self) -> Vec<f32> {
        vec![*self]
    }
}

impl Floats for bool {
    fn floats(&self) -> Vec<f32> {
        vec![f32::from(u8::from(*self))]
    }
}

impl Floats for Vector2 {
    fn floats(&self) -> Vec<f32> {
        vec![self.x, self.y]
    }
}

impl Floats for Vector3 {
    fn floats(&self) -> Vec<f32> {
        vec![self.x, self.y, self.z]
    }
}

impl Floats for Vector4 {
    fn floats(&self) -> Vec<f32> {
        vec![self.x, self.y, self.z, self.w]
    }
}

impl Floats for Quaternion {
    fn floats(&self) -> Vec<f32> {
        Vector4::from(*self).floats()
    }
}

impl Floats for Matrix4x4 {
    fn floats(&self) -> Vec<f32> {
        self.rows().iter().flat_map(Floats::floats).collect()
    }
}

fn vector4(f: &[f32]) -> Vector4 {
    Vector4::new(f[0], f[1], f[2], f[3])
}

fn matrix(f: &[f32]) -> Matrix4x4 {
    Matrix4x4::from_rows([vector4(f), vector4(&f[4..]), vector4(&f[8..]), vector4(&f[12..])])
}

#[test]
fn matches_dotnet() {
    let data = std::fs::read(format!("{}/tests/fixtures/numerics.bin", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let words = data.as_chunks::<4>().0;
    let [cases, inputs, outputs] = [0, 1, 2].map(|i| u32::from_le_bytes(words[i]) as usize);
    let floats: Vec<f32> = words[3..].iter().map(|&w| f32::from_le_bytes(w)).collect();
    assert_eq!(floats.len(), cases * (inputs + outputs));

    let mut out = Outputs { expected: [].iter(), case: 0, wrong: BTreeMap::new() };
    for (case, values) in floats.chunks_exact(inputs + outputs).enumerate() {
        let (f, expected) = values.split_at(inputs);
        (out.case, out.expected) = (case, expected.iter());

        let (a4, b4) = (vector4(f), vector4(&f[4..]));
        let (a3, b3) = (vector4(&f[8..]).xyz(), vector4(&f[12..]).xyz());
        let (a2, b2) = (Vector2::new(f[0], f[1]), Vector2::new(f[4], f[5]));
        let (m, n) = (matrix(&f[16..]), matrix(&f[32..]));
        let (p, q) = (Quaternion::from(vector4(&f[48..])), Quaternion::from(vector4(&f[52..])));
        let t = f[56];

        out.exact("Vector3.Dot", a3.dot(b3));
        out.exact("Vector3.Cross", a3.cross(b3));
        out.exact("Vector3.Length", a3.length());
        out.exact("Vector3.LengthSquared", a3.length_squared());
        out.exact("Vector3.Normalize", a3.normalize());
        out.exact("Vector3.Distance", a3.distance(b3));
        out.exact("Vector3.DistanceSquared", a3.distance_squared(b3));
        out.exact("Vector3.Min", a3.min(b3));
        out.exact("Vector3.Max", a3.max(b3));
        out.exact("Vector3.Clamp", a3.clamp(b3, Vector3::ONE));
        out.exact("Vector3.Abs", a3.abs());
        out.exact("Vector3.Lerp", a3.lerp(b3, t));
        out.exact("Vector3.Transform", a3.transform(&m));
        out.exact("Vector3.TransformNormal", a3.transform_normal(&m));
        out.exact("Vector3.Transform by a rotation", a3.rotate(p));
        out.exact("Vector3.Reflect", a3.reflect(b3));
        out.exact("Vector3 +", a3 + b3);
        out.exact("Vector3 -", a3 - b3);
        out.exact("Vector3 *", a3 * b3);
        out.exact("Vector3 /", a3 / b3);
        out.exact("Vector3 * float", a3 * t);
        out.exact("Vector3 / float", a3 / t);
        out.exact("-Vector3", -a3);
        out.exact("Vector4.Transform of a Vector3", a3.transform_to_4(&m));

        out.exact("Vector2.Dot", a2.dot(b2));
        out.exact("Vector2.Cross", a2.cross(b2));
        out.exact("Vector2.Length", a2.length());
        out.exact("Vector2.Normalize", a2.normalize());
        out.exact("Vector2.Distance", a2.distance(b2));
        out.exact("Vector2.Min", a2.min(b2));
        out.exact("Vector2.Max", a2.max(b2));
        out.exact("Vector2.Lerp", a2.lerp(b2, t));
        out.exact("Vector2.Transform", a2.transform(&m));

        out.exact("Vector4.Dot", a4.dot(b4));
        out.exact("Vector4.Length", a4.length());
        out.exact("Vector4.Normalize", a4.normalize());
        out.exact("Vector4.Lerp", a4.lerp(b4, t));
        out.exact("Vector4.Transform", a4.transform(&m));
        out.exact("Vector4.Transform by a rotation", a4.rotate(p));

        out.exact("Quaternion.Dot", p.dot(q));
        out.exact("Quaternion.Normalize", p.normalize());
        out.exact("Quaternion.Conjugate", p.conjugate());
        out.exact("Quaternion.Inverse", p.inverse());
        out.exact("Quaternion *", p * q);
        out.exact("Quaternion.Concatenate", p.concatenate(q));
        out.exact("Quaternion.Lerp", p.lerp(q, t));
        out.exact("Quaternion.CreateFromYawPitchRoll", Quaternion::from_yaw_pitch_roll(a3.x, a3.y, a3.z));
        out.exact(
            "Quaternion.CreateFromYawPitchRoll of small angles",
            Quaternion::from_yaw_pitch_roll(t * 0.001, t * 0.002, 0.0),
        );
        out.exact("Quaternion.CreateFromRotationMatrix", Quaternion::from_rotation_matrix(&m));

        out.exact("Matrix4x4 *", m * n);
        out.exact("Matrix4x4.CreateFromQuaternion", Matrix4x4::from_quaternion(p));
        out.exact("Matrix4x4.CreateTranslation", Matrix4x4::from_translation(a3));
        out.exact("Matrix4x4.CreateScale", Matrix4x4::from_scale(a3));
        out.exact("Matrix4x4.Transpose", m.transpose());
        out.exact("Matrix4x4.GetDeterminant", m.determinant());
        let inverse = m.invert();
        out.exact("Matrix4x4.Invert succeeds", inverse.is_some());
        out.exact("Matrix4x4.Invert", inverse.unwrap_or(Matrix4x4::from_rows([Vector4::splat(f32::NAN); 4])));
        let parts = m.decompose();
        out.exact("Matrix4x4.Decompose succeeds", parts.rotation.is_some());
        out.exact("Matrix4x4.Decompose scale", parts.scale);
        out.exact("Matrix4x4.Decompose rotation", parts.rotation.unwrap_or(Quaternion::IDENTITY));
        out.exact("Matrix4x4.Decompose translation", parts.translation);

        out.close("Quaternion.Slerp", p.slerp(q, t));
        out.close("Quaternion.CreateFromAxisAngle", Quaternion::from_axis_angle(a3.normalize(), t));
        out.close("Matrix4x4.CreateRotationX", Matrix4x4::from_rotation_x(t));
        out.close("Matrix4x4.CreateRotationY", Matrix4x4::from_rotation_y(t));
        out.close("Matrix4x4.CreateRotationZ", Matrix4x4::from_rotation_z(t));
        out.close("Matrix4x4.CreateFromAxisAngle", Matrix4x4::from_axis_angle(Vector3::UNIT_Y, t));
        assert_eq!(out.expected.len(), 0, "the fixture has more outputs than this test checks");
    }

    let report: Vec<String> =
        out.wrong.iter().map(|(name, cases)| format!("{name}: {} cases, {}", cases.len(), cases[0])).collect();
    assert!(report.is_empty(), "{} functions differ:\n{}", report.len(), report.join("\n"));
}

/// NumericsPlaneFixtures.cs
#[test]
fn planes_match_dotnet() {
    let data = std::fs::read(format!("{}/tests/fixtures/numerics_plane.bin", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let floats: Vec<f32> = data.as_chunks::<4>().0.iter().map(|&w| f32::from_le_bytes(w)).collect();

    let mut out = Outputs { expected: [].iter(), case: 0, wrong: BTreeMap::new() };
    let cases = floats.as_chunks::<13>().0;
    assert_eq!(cases.len(), 160);
    for (case, values) in cases.iter().enumerate() {
        let (f, expected) = values.split_at(7);
        (out.case, out.expected) = (case, expected.iter());

        let (plane, point) = (Plane::new(vector4(f).xyz(), f[3]), Vector3::new(f[4], f[5], f[6]));
        let normalized = plane.normalize();
        out.exact("Plane.Normalize", normalized.normal.extend(normalized.d));
        out.exact("Plane.DotCoordinate", plane.dot_coordinate(point));
        out.exact("Plane.DotCoordinate, normalized", normalized.dot_coordinate(point));
    }
    assert!(out.wrong.is_empty(), "{:#?}", out.wrong);
}
