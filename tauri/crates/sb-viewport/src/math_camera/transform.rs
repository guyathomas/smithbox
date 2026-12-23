use std::ops::Add;

use sb_io::{Matrix4x4, Quaternion, Vector3};

use super::euler::{euler_to_quaternion, euler_xzy_to_quaternion, matrix_to_euler_xzy, quaternion_to_euler};

/// A position, rotation and scale. C#: the struct `Transform`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub position: Vector3,
    pub rotation: Quaternion,
    pub scale: Vector3,
    /// `OverrideMatrixWorld`
    world: Option<Matrix4x4>,
}

impl Default for Transform {
    /// At the origin, not turned, scale 1.
    fn default() -> Self {
        Self::new(Vector3::ZERO, Quaternion::IDENTITY, Vector3::ONE)
    }
}

impl Transform {
    pub const fn new(position: Vector3, rotation: Quaternion, scale: Vector3) -> Self {
        Self { position, rotation, scale, world: None }
    }

    /// Angles in radians, about X, then Z, then Y. The scale is 1.
    pub fn from_euler(position: Vector3, euler: Vector3) -> Self {
        Self::new(position, euler_to_quaternion(euler), Vector3::ONE)
    }

    /// A transform whose [`world_matrix`](Self::world_matrix) is `world`. Position, rotation and scale know nothing of
    /// it.
    pub fn from_matrix(world: Matrix4x4) -> Self {
        Self { world: (world != Matrix4x4::IDENTITY).then_some(world), ..Self::default() }
    }

    /// `EulerRotation`, in radians
    pub fn euler(&self) -> Vector3 {
        quaternion_to_euler(self.rotation)
    }

    pub fn set_euler(&mut self, euler: Vector3) {
        self.rotation = euler_to_quaternion(euler);
    }

    /// `EulerRotationXZY`, in radians: the same angles as map files have them
    pub fn euler_xzy(&self) -> Vector3 {
        matrix_to_euler_xzy(&self.rotation_matrix())
    }

    pub fn set_euler_xzy(&mut self, euler: Vector3) {
        self.rotation = euler_xzy_to_quaternion(euler);
    }

    pub fn rotation_matrix(&self) -> Matrix4x4 {
        Matrix4x4::from_quaternion(self.rotation)
    }

    pub fn world_matrix(&self) -> Matrix4x4 {
        self.world.unwrap_or_else(|| {
            Matrix4x4::from_scale(self.scale) * self.rotation_matrix() * Matrix4x4::from_translation(self.position)
        })
    }

    /// The view matrix of a camera with this transform. C#: `CameraViewMatrixLH`.
    pub fn view_matrix(&self) -> Matrix4x4 {
        let look = (Vector3::UNIT_Z.transform(&self.world_matrix()) - self.position).normalize();
        let right = Vector3::UNIT_Y.rotate(self.rotation).cross(look).normalize();
        let up = look.cross(right).normalize();
        let row = |axis: Vector3| axis.extend(-axis.dot(self.position));
        Matrix4x4::from_rows([row(right), row(up), row(look), sb_io::Vector4::UNIT_W]).transpose()
    }
}

/// Moves it. The result has scale 1 and no matrix of its own, as in C#.
impl Add<Vector3> for Transform {
    type Output = Self;
    fn add(self, offset: Vector3) -> Self {
        Self::from_euler(self.position + offset, self.euler())
    }
}

/// Adds positions and Euler angles. The result has scale 1 and no matrix of its own, as in C#.
impl Add for Transform {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::from_euler(self.position + other.position, self.euler() + other.euler())
    }
}
