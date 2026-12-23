use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};

use super::{Frustum, Ray, ViewMode, ViewportRect};

/// The matrices of a camera at one moment, and what follows from them: where a point is on the screen, and what is
/// under a pixel. C#: `WorldToScreen` and `GetRay` of `VulkanViewport`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraView {
    pub mode: ViewMode,
    pub rect: ViewportRect,
    pub position: Vector3,
    /// The direction it looks along.
    pub forward: Vector3,
    /// C#: `CameraTransform.CameraViewMatrixLH`
    pub view: Matrix4x4,
    /// The view to draw the scene with: `view`, moved by [`ViewportCamera::shake`](super::ViewportCamera::shake).
    /// C#: `DrawnViewMatrix`.
    pub drawn_view: Matrix4x4,
    /// C#: `ProjectionMatrix`
    pub projection: Matrix4x4,
    /// `view` and then `projection`: from the world to clip space.
    pub view_projection: Matrix4x4,
    /// Only a slice of the depth is drawn. C#: `IsSlicing`.
    pub is_slicing: bool,
}

impl CameraView {
    /// For leaving out what isn't on the screen. It goes by `view`, not by `drawn_view`, as in C#.
    pub fn frustum(&self) -> Frustum {
        Frustum::new(&self.view_projection)
    }

    /// A point of the world in pixels from the top left corner of the viewport, and whether it is in front of the
    /// camera.
    ///
    /// A perspective view gives (-100000, -100000) for every point outside the image, also when it is in front.
    pub fn world_to_screen(&self, point: Vector3) -> (Vector2, bool) {
        const NOWHERE: Vector2 = Vector2::new(-100000.0, -100000.0);
        let clip = point.extend(1.0).transform(&self.view_projection);
        let on_screen = |x: f32, y: f32| {
            Vector2::new((x + 1.0) / 2.0 * self.rect.width as f32, (1.0 - y) / 2.0 * self.rect.height as f32)
        };
        if self.mode != ViewMode::Perspective {
            // Generous, so that what is close to the clip distances is found too. A slice is meant to cut
            let margin = if self.is_slicing { 0.001 } else { 0.5 };
            return (on_screen(clip.x, clip.y), clip.z >= -margin && clip.z <= 1.0 + margin);
        }
        if clip.w <= 0.001 || clip.w.is_nan() {
            return (NOWHERE, false);
        }
        let (x, y, z) = (clip.x / clip.w, clip.y / clip.w, clip.z / clip.w);
        let outside = x < -1.0 || x > 1.0 || y < -1.0 || y > 1.0 || z < 0.0 || z > 1.0;
        (if outside { NOWHERE } else { on_screen(x, y) }, true)
    }

    /// The ray under a position in pixels from the top left corner of the viewport. In an orthographic or oblique view
    /// it starts at the near clip distance, which is usually behind the camera.
    ///
    /// Where C# gets NaN, such as in a viewport without a size, this looks straight ahead.
    pub fn ray(&self, position: Vector2) -> Ray {
        let (x, y) = self.in_clip_space(position);
        let ray = if self.mode == ViewMode::Perspective { self.perspective_ray(x, y) } else { self.parallel_ray(x, y) };
        ray.filter(|ray| is_finite(ray.origin) && is_finite(ray.direction))
            .unwrap_or(Ray::new(self.position, self.forward.normalize()))
    }

    /// The point of the world under a pixel, from the depth that was drawn there. The position is in pixels from the top
    /// left corner of the viewport. `None` for depth 0, where nothing was drawn. C#: `Unproject` of the map tools.
    pub fn point_at(&self, position: Vector2, depth: f32) -> Option<Vector3> {
        let (x, y) = self.in_clip_space(position);
        let point = Vector4::new(x, y, depth, 1.0).transform(&self.view_projection.invert()?);
        let world = point.xyz() / point.w;
        (depth > 0.0 && is_finite(world)).then_some(world)
    }

    fn in_clip_space(&self, position: Vector2) -> (f32, f32) {
        (2.0 * position.x / self.rect.width as f32 - 1.0, 1.0 - 2.0 * position.y / self.rect.height as f32)
    }

    fn perspective_ray(&self, x: f32, y: f32) -> Option<Ray> {
        let in_view = Vector4::new(x, y, -1.0, 1.0).transform(&self.projection.invert()?);
        let in_world = Vector4::new(in_view.x, in_view.y, 1.0, 0.0).transform(&self.view.invert()?);
        Some(Ray::new(self.position, in_world.xyz().normalize()))
    }

    /// The rays of an oblique view aren't parallel to the camera's direction, so they go from the point on the near
    /// plane to the one on the far plane.
    fn parallel_ray(&self, x: f32, y: f32) -> Option<Ray> {
        let inverse = self.view_projection.invert()?;
        let at_depth = |z: f32| {
            let point = Vector4::new(x, y, z, 1.0).transform(&inverse);
            point.xyz() / if point.w.abs() > 1e-12 { point.w } else { 1.0 }
        };
        let near = at_depth(1.0);
        Some(Ray::new(near, (at_depth(0.0) - near).normalize()))
    }
}

pub(super) fn is_finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}
