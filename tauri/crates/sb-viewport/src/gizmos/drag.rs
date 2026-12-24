//! What a drag comes to. C#: `GizmoHelper` and the middle of `Gizmos.Update`.

use sb_io::{Quaternion, Vector3};
use sb_settings::GizmosMode;

use super::Axis;
use crate::math_camera::{Ray, Transform};

/// Where a drag began
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Grip {
    pub mode: GizmosMode,
    pub axis: Axis,
    pub from: Transform,
    /// Where the pointer held it
    held: Vector3,
    /// The place of the grid, and the size of its squares
    pub grid: Option<(Transform, f32)>,
}

/// While a key is held
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Snapping {
    /// In degrees. 0 for none.
    pub rotation_step: f32,
}

impl Grip {
    pub fn new(mode: GizmosMode, axis: Axis, from: Transform, ray: &Ray, grid: Option<(Transform, f32)>) -> Self {
        let held = pointed_at(mode, axis, &from, ray);
        Self { mode, axis, from, held, grid }
    }

    /// Where the object is now. `None` where that can't be said, such as with a pointer that looks along the axis.
    pub fn drag(&self, ray: &Ray, snapping: Option<Snapping>) -> Option<Transform> {
        let at = pointed_at(self.mode, self.axis, &self.from, ray);
        let from = &self.from;
        let to = match self.mode {
            GizmosMode::Rotate => {
                let axis = turned(self.axis.directions()[0], from.rotation).normalize();
                let (before, now) = ((self.held - from.position).normalize(), (at - from.position).normalize());
                let side = axis.cross(before);
                let mut angle = now.dot(side).clamp(-1.0, 1.0).atan2(now.dot(before).clamp(-1.0, 1.0));
                if let Some(step) = snapping.map(|snapping| snapping.rotation_step.to_radians()) {
                    if step > 0.0 {
                        angle = snap(angle, step);
                    }
                }
                let rotation = (Quaternion::from_axis_angle(axis, angle) * from.rotation).normalize();
                Transform::new(from.position, rotation, from.scale)
            }
            GizmosMode::Scale => {
                let axis = turned(self.axis.directions()[0], from.rotation);
                let along = |point: Vector3| (point - from.position).dot(axis);
                let ratio = along(at) / along(self.held);
                let mut scale = from.scale;
                match self.axis.main() {
                    Axis::X => scale.x *= ratio,
                    Axis::Y => scale.y *= ratio,
                    _ => scale.z *= ratio,
                }
                Transform::new(from.position, from.rotation, scale)
            }
            _ => {
                let mut position = from.position + (at - self.held);
                if let (Some(_), Some((grid, size))) = (snapping, &self.grid) {
                    position = self.snap_to_grid(position, grid, *size);
                }
                Transform::new(position, from.rotation, from.scale)
            }
        };
        let is_finite = |v: Vector3| v.x.is_finite() && v.y.is_finite() && v.z.is_finite();
        let r = to.rotation;
        let is_turned = [r.x, r.y, r.z, r.w].iter().all(|part| part.is_finite());
        (is_turned && is_finite(to.position) && is_finite(to.scale)).then_some(to)
    }

    /// To the corners of the squares, in the space of the grid. Only the axes of the grid that the drag goes along are snapped, so that a
    /// drag along one axis doesn't move it along the others.
    fn snap_to_grid(&self, position: Vector3, grid: &Transform, size: f32) -> Vector3 {
        let to_grid = grid.rotation.inverse();
        let mut local = turned(position - grid.position, to_grid);
        let directions = self.axis.directions().iter();
        let directions: Vec<_> = directions.map(|axis| turned(turned(*axis, self.from.rotation), to_grid)).collect();
        let goes_along = |part: fn(&Vector3) -> f32| directions.iter().any(|direction| part(direction).abs() > 0.01);
        if goes_along(|v| v.x) {
            local.x = snap(local.x, size);
        }
        if goes_along(|v| v.y) {
            local.y = snap(local.y, size);
        }
        if goes_along(|v| v.z) {
            local.z = snap(local.z, size);
        }
        grid.position + turned(local, grid.rotation)
    }
}

fn turned(v: Vector3, rotation: Quaternion) -> Vector3 {
    v.rotate(rotation)
}

fn snap(value: f32, step: f32) -> f32 {
    (value / step).round_ties_even() * step
}

/// The point on the axis or the plane of a handle that the pointer is at
fn pointed_at(mode: GizmosMode, axis: Axis, place: &Transform, ray: &Ray) -> Vector3 {
    if mode == GizmosMode::Rotate || axis.is_plane() {
        let normal = turned(axis.main().directions()[0], place.rotation);
        let distance = Ray::new(ray.origin - place.position, ray.direction).hit_plane(Vector3::ZERO, normal);
        // Without a point on the plane C# takes the camera
        distance.map_or(Vector3::splat(f32::NAN), |distance| ray.origin + ray.direction * distance)
    } else {
        let axis = turned(axis.directions()[0], place.rotation);
        let normal = ray.direction.cross(axis).cross(ray.direction);
        place.position + axis * ((ray.origin - place.position).dot(normal) / axis.dot(normal))
    }
}
