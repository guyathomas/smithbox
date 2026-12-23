//! Projection matrices for a left-handed view with reversed depth: near is 1, far is 0. C#: `ViewportUtils`, without
//! the devices whose clip space has Y down.

use std::f32::consts::PI;

use sb_io::{Matrix4x4, Vector3, Vector4};

/// `fov` is the vertical field of view in radians. Values that make no projection give the identity.
/// C#: `CreatePerspective`.
pub fn perspective(fov: f32, aspect_ratio: f32, near: f32, far: f32) -> Matrix4x4 {
    if fov <= 0.0 || fov >= PI || near <= 0.0 || far <= 0.0 {
        return Matrix4x4::IDENTITY;
    }
    let y_scale = 1.0 / (f64::from(fov) * 0.5).tan() as f32;
    // Near and far are swapped, which reverses the depth
    let range = if near == f32::INFINITY { -1.0 } else { near / (far - near) };
    Matrix4x4::from_rows([
        Vector4::new(y_scale / aspect_ratio, 0.0, 0.0, 0.0),
        Vector4::new(0.0, y_scale, 0.0, 0.0),
        Vector4::new(0.0, 0.0, -range, 1.0),
        Vector4::new(0.0, 0.0, far * range, 0.0),
    ])
}

/// `width` and `height` are the size of the view in the world. `near` can be negative, which shows what is behind the
/// camera. Values that make no projection give the identity. C#: `CreateOrthographic`.
pub fn orthographic(width: f32, height: f32, near: f32, far: f32) -> Matrix4x4 {
    if width <= 0.0 || height <= 0.0 || far == near {
        return Matrix4x4::IDENTITY;
    }
    let range = near - far;
    Matrix4x4::from_rows([
        Vector4::new(1.0 / (width * 0.5), 0.0, 0.0, 0.0),
        Vector4::new(0.0, 1.0 / (height * 0.5), 0.0, 0.0),
        Vector4::new(0.0, 0.0, 1.0 / range, 0.0),
        Vector4::new(0.0, 0.0, -far / range, 1.0),
    ])
}

/// An orthographic projection in which depth goes `angle` (in radians) across the screen, `scaling` times as long. What
/// is at `focus`, a distance from the camera, stays where the orthographic projection has it. C#: `CreateOblique`.
pub fn oblique(orthographic: &Matrix4x4, angle: f32, scaling: f32, focus: f32) -> Matrix4x4 {
    let x = -scaling * f64::from(angle).cos() as f32;
    let y = -scaling * f64::from(angle).sin() as f32;
    let shear = Matrix4x4::from_rows([
        Vector4::UNIT_X,
        Vector4::UNIT_Y,
        Vector4::new(x, y, 1.0, 0.0),
        Vector4::new(-x * focus, -y * focus, 0.0, 1.0),
    ]);
    shear * *orthographic
}

/// Splits off the scale: the lengths of the first three rows, and the matrix with rows of length 1. C#: `ExtractScale`.
pub fn extract_scale(matrix: &Matrix4x4) -> (Vector3, Matrix4x4) {
    let [x, y, z, translation] = matrix.rows();
    let scale = Vector3::new(x.xyz().length(), y.xyz().length(), z.xyz().length());
    let row = |row: Vector4, length: f32| (row.xyz() / length).extend(row.w);
    (scale, Matrix4x4::from_rows([row(x, scale.x), row(y, scale.y), row(z, scale.z), translation]))
}

/// The corners of the screen as x, y, u, v: top left, top right, bottom right, bottom left. C#:
/// `GetFullScreenQuadVerts`.
pub const FULL_SCREEN_QUAD: [[f32; 4]; 4] =
    [[-1.0, 1.0, 0.0, 0.0], [1.0, 1.0, 1.0, 0.0], [1.0, -1.0, 1.0, 1.0], [-1.0, -1.0, 0.0, 1.0]];
