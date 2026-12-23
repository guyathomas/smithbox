//! Where nodes, dummies and meshes are, and what a drag of the gizmo makes of that (`ModelEntity.cs`).
//!
//! The model can be shown turned (`ModelContainer.DisplayRotation`). That rotation, `display` here, is never saved; the
//! viewport and the gizmo work in the turned space. Materials and the skeleton set have no place.
//!
//! A chain of parents ends before one that doesn't exist or that it has passed already. The C# app fails or never returns
//! there.

use std::collections::HashSet;

use sb_assets::flver::flver2::Flver2;
use sb_assets::flver::{Dummy, Node};
use sb_io::{Matrix4x4, Quaternion, Vector3, Vector4};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub position: Vector3,
    pub rotation: Quaternion,
    pub scale: Vector3,
}

impl Pose {
    pub const IDENTITY: Self = Self { position: Vector3::ZERO, rotation: Quaternion::IDENTITY, scale: Vector3::ONE };

    pub fn matrix(&self) -> Matrix4x4 {
        Matrix4x4::from_scale(self.scale)
            * Matrix4x4::from_quaternion(self.rotation)
            * Matrix4x4::from_translation(self.position)
    }

    fn of_node(node: &Node) -> Self {
        // A node of no size couldn't be seen or picked
        let scale = if node.scale == Vector3::ZERO { Vector3::splat(0.1) } else { node.scale };
        Self { position: node.translation, rotation: euler_xzy_to_quaternion(node.rotation), scale }
    }

    fn of_dummy(dummy: &Dummy) -> Self {
        Self { position: dummy.position, rotation: look_rotation(dummy.forward, dummy.upward), scale: Vector3::ONE }
    }

    fn of_display(display: Quaternion) -> Self {
        Self { rotation: display, ..Self::IDENTITY }
    }

    fn is_finite(&self) -> bool {
        is_finite(self.position) && is_finite(self.scale) && self.rotation.length_squared().is_finite()
    }
}

/// Something with a pose of its own, by its index in the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Placed {
    Node(usize),
    Dummy(usize),
}

impl Placed {
    /// In the space of the parent node. `None` if there is no such node or dummy.
    pub fn local_pose(self, flver: &Flver2) -> Option<Pose> {
        match self {
            Self::Node(index) => flver.nodes.get(index).map(Pose::of_node),
            Self::Dummy(index) => flver.dummies.get(index).map(Pose::of_dummy),
        }
    }

    /// The nodes above, from the parent on.
    fn parents(self, flver: &Flver2) -> Vec<Pose> {
        let nodes = &flver.nodes;
        let (parent, itself) = match self {
            Self::Node(index) => (nodes.get(index).map_or(-1, |n| n.parent_index), Some(index)),
            Self::Dummy(index) => (flver.dummies.get(index).map_or(-1, |d| d.parent_bone_index), None),
        };
        ancestors(nodes, parent, itself).map(|index| Pose::of_node(&nodes[index])).collect()
    }

    /// Where it is drawn.
    pub fn world_matrix(self, flver: &Flver2, display: Quaternion) -> Option<Matrix4x4> {
        let local = self.local_pose(flver)?.matrix();
        let world = self.parents(flver).iter().fold(local, |world, parent| world * parent.matrix());
        Some(world * Matrix4x4::from_quaternion(display))
    }

    fn parent_matrix(self, flver: &Flver2, display: Quaternion) -> Matrix4x4 {
        let parents = self.parents(flver);
        let nodes = parents.iter().fold(Matrix4x4::IDENTITY, |world, parent| world * parent.matrix());
        nodes * Pose::of_display(display).matrix()
    }

    /// Where the gizmo sits.
    pub fn gizmo_pose(self, flver: &Flver2, display: Quaternion) -> Option<Pose> {
        let world = (self.local_pose(flver)?.matrix() * self.parent_matrix(flver, display)).decompose();
        let rotation = world.rotation.unwrap_or(Quaternion::IDENTITY);
        Some(Pose { position: world.translation, rotation, scale: Vector3::ONE })
    }

    /// The new local pose when the gizmo is dragged from one pose to another, in the space of the viewport.
    pub fn dragged(self, flver: &Flver2, display: Quaternion, from: &Pose, to: &Pose) -> Option<Pose> {
        let local = self.local_pose(flver)?;
        let parent = self.parent_matrix(flver, display);
        let (Some(to_gizmo), Some(to_parent)) = (from.matrix().invert(), invert(&parent)) else {
            return Some(self.dragged_by_parts(flver, display, local, from, to));
        };
        let drag = to_gizmo * to.matrix();
        let matrix = local.matrix() * parent * drag * to_parent;
        let parts = matrix.decompose();
        // A sheared matrix has no rotation and scale
        let Some(rotation) = parts.rotation else {
            return Some(Pose { position: matrix.translation(), ..local });
        };
        let (rotation, scale) = with_signs_of(local.scale, rotation, parts.scale);
        Some(Pose { position: parts.translation, rotation, scale })
    }

    /// For parents that flatten what is in them, so that there is no way back into their space
    /// (`Entity.ProjectGizmoDelta`).
    fn dragged_by_parts(self, flver: &Flver2, display: Quaternion, local: Pose, from: &Pose, to: &Pose) -> Pose {
        let (mut root_position, mut root_rotation) = (Vector3::ZERO, euler_to_quaternion(Vector3::ZERO));
        for parent in self.parents(flver).iter().chain([&Pose::of_display(display)]) {
            root_position += parent.position;
            root_rotation =
                euler_to_quaternion(quaternion_to_euler(root_rotation) + quaternion_to_euler(parent.rotation));
        }
        let turn = to.rotation * from.rotation.inverse();
        let step = (to.position - from.position).rotate(root_rotation.inverse());
        let center = root_position.rotate(root_rotation);
        let offset = (local.position - from.position + center).rotate(from.rotation.conjugate()).rotate(to.rotation);
        Pose {
            position: from.position + offset + (step - center),
            rotation: turn * local.rotation,
            scale: local.scale * (to.scale / from.scale),
        }
    }
}

/// Where the gizmo of a mesh sits: in the middle of its geometry, which
/// [`drawn_center`](crate::model_edits::mesh_transform::drawn_center) finds (zero for a mesh without vertices).
pub fn mesh_gizmo_pose(center: Vector3, display: Quaternion) -> Pose {
    let parent = display_matrix(display);
    let rotation = parent.decompose().rotation.unwrap_or(Quaternion::IDENTITY);
    Pose { position: center.transform(&parent), rotation, scale: Vector3::ONE }
}

/// What a drag of the gizmo does to a mesh, in model space, for [`apply`](crate::model_edits::mesh_transform::apply). It
/// is the same for all meshes. `None` for a drag that isn't a proper one.
pub fn mesh_movement(display: Quaternion, from: &Pose, to: &Pose) -> Option<Matrix4x4> {
    let parent = display_matrix(display);
    let drag = from.matrix().invert()? * to.matrix();
    let movement = parent * drag * parent.invert()?;
    movement.rows().iter().all(|row| is_finite(row.xyz()) && row.w.is_finite()).then_some(movement)
}

/// As the last of the parents.
fn display_matrix(display: Quaternion) -> Matrix4x4 {
    Matrix4x4::IDENTITY * Pose::of_display(display).matrix()
}

/// The new values of a node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodeChange {
    pub translation: Vector3,
    /// `None` for what stays, so that a move doesn't add rounding noise to it.
    pub rotation: Option<Vector3>,
    pub scale: Option<Vector3>,
}

impl NodeChange {
    /// The scale is only taken from the pose when asked for. `None` if the pose has a number that isn't finite.
    pub fn new(node: &Node, pose: &Pose, with_scale: bool) -> Option<Self> {
        let rotation = (!is_same_rotation(Pose::of_node(node).rotation, pose.rotation))
            .then(|| matrix_to_euler_xzy(&Matrix4x4::from_quaternion(pose.rotation)));
        let scale = (with_scale && node.scale.distance_squared(pose.scale) > 1e-12).then_some(pose.scale);
        pose.is_finite().then_some(Self { translation: pose.position, rotation, scale })
    }
}

/// The new values of a dummy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DummyChange {
    pub position: Vector3,
    /// Forward and upward, if it was turned. They keep their lengths and the angle between them, which needn't be a right
    /// one.
    pub directions: Option<(Vector3, Vector3)>,
}

impl DummyChange {
    /// `None` if the pose has a number that isn't finite.
    pub fn new(dummy: &Dummy, pose: &Pose) -> Option<Self> {
        let old = Pose::of_dummy(dummy).rotation;
        let directions = (!is_same_rotation(old, pose.rotation)).then(|| {
            let turn = Matrix4x4::from_quaternion(old.inverse()) * Matrix4x4::from_quaternion(pose.rotation);
            (dummy.forward.transform_normal(&turn), dummy.upward.transform_normal(&turn))
        });
        pose.is_finite().then_some(Self { position: pose.position, directions })
    }
}

/// The transform from the space of each node to that of the model, without the display rotation
/// (`Utils.GetBoneWorldMatrix`). Unlike a [`Pose`] it takes the values of the nodes as they are.
pub fn bone_world_matrices(nodes: &[Node]) -> Vec<Matrix4x4> {
    let locals: Vec<_> = nodes.iter().map(local_matrix).collect();
    let world = |(index, node): (usize, &Node)| {
        ancestors(nodes, node.parent_index, Some(index)).fold(locals[index], |world, parent| world * locals[parent])
    };
    nodes.iter().enumerate().map(world).collect()
}

fn local_matrix(node: &Node) -> Matrix4x4 {
    Matrix4x4::from_scale(node.scale)
        * Matrix4x4::from_rotation_x(node.rotation.x)
        * Matrix4x4::from_rotation_z(node.rotation.z)
        * Matrix4x4::from_rotation_y(node.rotation.y)
        * Matrix4x4::from_translation(node.translation)
}

/// `None` for a matrix that flattens everything to a plane. In C# that is only so if its determinant is exactly zero;
/// what rounding often leaves of it instead makes an inverse, and then positions, of nothing but noise.
pub(crate) fn invert(matrix: &Matrix4x4) -> Option<Matrix4x4> {
    let [a, b, c] = [0, 1, 2].map(|i| matrix.rows()[i].xyz());
    let is_flat = a.cross(b).dot(c).abs() <= 1e-6 * a.length() * b.length() * c.length();
    if is_flat {
        None
    } else {
        matrix.invert()
    }
}

/// From a parent up, until one that doesn't exist or was there before.
fn ancestors(nodes: &[Node], parent: i16, itself: Option<usize>) -> impl Iterator<Item = usize> + '_ {
    let mut visited: HashSet<usize> = itself.into_iter().collect();
    let mut next = parent;
    std::iter::from_fn(move || {
        let index = usize::try_from(next).ok().filter(|&index| index < nodes.len() && visited.insert(index))?;
        next = nodes[index].parent_index;
        Some(index)
    })
}

fn is_finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn is_same_rotation(a: Quaternion, b: Quaternion) -> bool {
    a.normalize().dot(b.normalize()).abs() > 1.0 - 1e-7
}

/// `Decompose` makes all scales positive, or one of them negative for a mirrored matrix, and turns the rotation to suit.
/// Without the scale being taken over, that would turn a node with other negative scales around, or one with a scale of
/// zero, where either sign can come out. So the signs the node has are kept: two that differ are a half turn.
fn with_signs_of(old: Vector3, rotation: Quaternion, scale: Vector3) -> (Quaternion, Vector3) {
    let old = [old.x, old.y, old.z];
    let new = [scale.x, scale.y, scale.z];
    let mut flipped = [0, 1, 2].map(|i| old[i] * new[i] < 0.0);
    if flipped.iter().filter(|flipped| **flipped).count() == 1 {
        // The sign of a zero is free
        if let Some(zero) = (0..3).find(|&i| old[i] == 0.0) {
            flipped[zero] = true;
        }
    }
    let axis = match flipped {
        [false, true, true] => Vector3::UNIT_X,
        [true, false, true] => Vector3::UNIT_Y,
        [true, true, false] => Vector3::UNIT_Z,
        // The same signs, or the drag mirrored the node
        _ => return (rotation, scale),
    };
    let half_turn = Quaternion::new(axis.x, axis.y, axis.z, 0.0);
    (rotation * half_turn, scale * (axis * 2.0 - Vector3::ONE))
}

/// Directions that make no rotation, such as an upward vector of zero, count as not turned. In C# the rotation is NaN
/// then, and a drag writes that into the dummy.
fn look_rotation(forward: Vector3, upward: Vector3) -> Quaternion {
    let forward = forward.normalize();
    let right = upward.normalize().cross(forward).normalize();
    let up = forward.cross(right);
    let matrix = [right.extend(0.0), up.extend(0.0), forward.extend(0.0), Vector4::UNIT_W];
    let rotation = Quaternion::from_rotation_matrix(&matrix.into());
    if rotation.length_squared().is_finite() {
        rotation
    } else {
        Quaternion::IDENTITY
    }
}

// The part of `Transform.cs` and `EulerUtils.cs` that is needed here. Angles are in radians.

/// `EulerToQuaternionXZY`
fn euler_xzy_to_quaternion(euler: Vector3) -> Quaternion {
    let ((sx, cx), (sy, cy), (sz, cz)) = (euler.x.sin_cos(), euler.y.sin_cos(), euler.z.sin_cos());
    let mut m = Matrix4x4::IDENTITY;
    (m.m11, m.m12, m.m13) = (cz * cy, sz, -cz * sy);
    (m.m21, m.m22, m.m23) = (sx * sy - sz * cx * cy, cx * cz, cx * sz * sy + cy * sx);
    (m.m31, m.m32, m.m33) = (cy * sx * sz + cx * sy, -cz * sx, cx * cy - sx * sz * sy);
    Quaternion::from_rotation_matrix(&m)
}

fn full_turn_from(angle: f32) -> f32 {
    use std::f32::consts::PI;
    const DEGREE: f32 = PI / 180.0;
    if angle <= -180.0 * DEGREE {
        angle + 360.0 * DEGREE
    } else {
        angle
    }
}

pub(crate) fn matrix_to_euler_xzy(m: &Matrix4x4) -> Vector3 {
    let z = (-(-m.m12).clamp(-1.0, 1.0)).asin();
    let (x, y) = if f64::from(m.m12.abs()) < 0.999_999_9 {
        ((-m.m32).atan2(m.m22), (-m.m13).atan2(m.m11))
    } else {
        (m.m23.atan2(m.m33), 0.0)
    };
    Vector3::new(full_turn_from(x), full_turn_from(y), full_turn_from(z))
}

/// `EulerToQuaternion`
fn euler_to_quaternion(euler: Vector3) -> Quaternion {
    Quaternion::from_axis_angle(Vector3::UNIT_Y, euler.y)
        * Quaternion::from_axis_angle(Vector3::UNIT_Z, euler.z)
        * Quaternion::from_axis_angle(Vector3::UNIT_X, euler.x)
}

/// `quaternion2Euler`, in the order Y, Z, X.
fn quaternion_to_euler(q: Quaternion) -> Vector3 {
    let Quaternion { x, y, z, w } = q;
    let atan2 = |a: f32, b: f32| f64::from(a).atan2(f64::from(b)) as f32;
    let test = w * z + x * y;
    let unit = x * x + y * y + z * z + w * w;
    let quarter = 90.0 * (std::f32::consts::PI / 180.0);
    let angles = if test > 0.4995 * unit {
        Vector3::new(0.0, 2.0 * atan2(y, z), quarter)
    } else if test < -0.4995 * unit {
        Vector3::new(0.0, -2.0 * atan2(y, z), -quarter)
    } else {
        Vector3::new(
            atan2(-2.0 * (y * z - w * x), w * w - x * x + y * y - z * z),
            atan2(-2.0 * (x * z - w * y), w * w + x * x - y * y - z * z),
            f64::from(2.0 * (x * y + w * z)).asin() as f32,
        )
    };
    Vector3::new(full_turn_from(angles.x), full_turn_from(angles.y), full_turn_from(angles.z))
}
