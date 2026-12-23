//! The matrix and quaternion arithmetic of `System.Numerics`, in the same order and with the same fused operations as
//! .NET 10 on x64, so that results have the same bits.

use sb_io::{Quaternion, Vector3};
use std::ops::{Mul, MulAssign};

type Row = [f32; 4];

/// A 4 x 4 matrix for row vectors, as in `System.Numerics`: translation is in the last row, and `a * b` applies `a`
/// first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix4x4 {
    pub rows: [Row; 4],
}

impl Matrix4x4 {
    pub const IDENTITY: Self = Self::from_scale(Vector3::new(1.0, 1.0, 1.0));

    pub const fn from_scale(scale: Vector3) -> Self {
        Self {
            rows: [[scale.x, 0.0, 0.0, 0.0], [0.0, scale.y, 0.0, 0.0], [0.0, 0.0, scale.z, 0.0], [0.0, 0.0, 0.0, 1.0]],
        }
    }

    pub const fn from_translation(position: Vector3) -> Self {
        let mut matrix = Self::IDENTITY;
        matrix.rows[3] = [position.x, position.y, position.z, 1.0];
        matrix
    }

    pub const fn from_rotation(rotation: Quaternion) -> Self {
        let Quaternion { x, y, z, w } = rotation;
        let (xx, yy, zz) = (x * x, y * y, z * z);
        let (xy, wz, xz, wy, yz, wx) = (x * y, z * w, z * x, y * w, y * z, x * w);
        Self {
            rows: [
                [1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy), 0.0],
                [2.0 * (xy - wz), 1.0 - 2.0 * (zz + xx), 2.0 * (yz + wx), 0.0],
                [2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (yy + xx), 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// The inverse, or a matrix of NaN if there is none.
    pub fn inverse(&self) -> Self {
        let columns: [Row; 4] = std::array::from_fn(|c| self.rows.map(|row| row[c]));
        let [first, second, third, fourth] = columns;
        let upper = Minors(first, second);
        let lower = Minors(third, fourth);
        let cofactors = [
            lower.cofactors(second, 0),
            lower.cofactors(first, 1),
            upper.cofactors(fourth, 0),
            upper.cofactors(third, 1),
        ];

        let determinant = dot(cofactors[0], first);
        if determinant == 0.0 {
            return Self { rows: [[f32::NAN; 4]; 4] };
        }
        let factor = 1.0 / determinant;
        Self { rows: cofactors.map(|row| row.map(|v| v * factor)) }
    }

    /// The numbers row by row.
    pub(crate) fn to_doubles(self) -> Vec<f64> {
        self.rows.into_iter().flatten().map(f64::from).collect()
    }
}

/// The determinants of the 2 x 2 parts of two rows.
struct Minors(Row, Row);

impl Minors {
    fn at(&self, i: usize, j: usize) -> f32 {
        (-self.0[j]).mul_add(self.1[i], self.0[i] * self.1[j])
    }

    /// The determinants of the 3 x 3 parts of `row` and the two rows. Those at places that are odd together with
    /// `parity` are negated.
    fn cofactors(&self, row: Row, parity: usize) -> Row {
        std::array::from_fn(|column| {
            let [i, j, k] = [[1, 2, 3], [0, 2, 3], [0, 1, 3], [0, 1, 2]][column];
            if (column + parity).is_multiple_of(2) {
                (-row[j]).mul_add(self.at(i, k), row[i] * self.at(j, k)) + row[k] * self.at(i, j)
            } else {
                (-row[k]).mul_add(self.at(i, j), row[j] * self.at(i, k)) - row[i] * self.at(j, k)
            }
        })
    }
}

impl Mul for Matrix4x4 {
    type Output = Self;

    fn mul(self, right: Self) -> Self {
        let [x, y, z, w] = right.rows;
        Self {
            rows: self.rows.map(|row| {
                std::array::from_fn(|c| row[3].mul_add(w[c], row[2].mul_add(z[c], row[1].mul_add(y[c], x[c] * row[0]))))
            }),
        }
    }
}

impl MulAssign for Matrix4x4 {
    fn mul_assign(&mut self, right: Self) {
        *self = *self * right;
    }
}

fn dot(a: Row, b: Row) -> f32 {
    (a[0] * b[0] + a[1] * b[1]) + (a[2] * b[2] + a[3] * b[3])
}

/// `a * b`, which applies `b` first, unlike with matrices.
pub fn multiply(a: Quaternion, b: Quaternion) -> Quaternion {
    Quaternion {
        x: b.x * a.w + b.w * a.x + b.z * a.y - b.y * a.z,
        y: b.y * a.w - b.z * a.x + b.w * a.y + b.x * a.z,
        z: b.z * a.w + b.y * a.x - b.x * a.y + b.w * a.z,
        w: b.w * a.w - b.x * a.x - b.y * a.y - b.z * a.z,
    }
}

pub fn normalize(q: Quaternion) -> Quaternion {
    let row = [q.x, q.y, q.z, q.w];
    let length = dot(row, row).sqrt();
    Quaternion::new(q.x / length, q.y / length, q.z / length, q.w / length)
}

pub fn conjugate(q: Quaternion) -> Quaternion {
    Quaternion::new(-q.x, -q.y, -q.z, q.w)
}

pub fn negate(v: Vector3) -> Vector3 {
    Vector3::new(-v.x, -v.y, -v.z)
}

pub fn distance_squared(a: Vector3, b: Vector3) -> f32 {
    let (x, y, z) = (a.x - b.x, a.y - b.y, a.z - b.z);
    x * x + y * y + z * z
}
