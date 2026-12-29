//! Orthographic light cameras with reversed depth. In wgpu +Y is up in clip space but
//! down in a texture lookup. Only the lookup has the Y flip.
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_viewport::Frustum;

use super::super::{SceneParams, ShadowRequest};

const CASTER_REACH: f32 = 1000.0;
pub(super) const RAIN_SIZE: u32 = 2048;
const RAIN_EXTENT: f32 = 256.0;
const RAIN_HEIGHT: f32 = 1000.0;

#[derive(Debug, Clone, Copy)]
pub(super) struct Camera {
    pub view: Matrix4x4,
    pub projection: Matrix4x4,
    pub center: Vector3,
    pub texel: f32,
    pub depth_scale: f32,
}

impl Camera {
    fn new(center: Vector3, axes: [Vector3; 3], radius: f32, far: f32, depth_range: f32, resolution: u32) -> Self {
        let [x, y, z] = axes;
        let view = Matrix4x4::from_rows([
            Vector4::new(x.x, y.x, z.x, 0.0),
            Vector4::new(x.y, y.y, z.y, 0.0),
            Vector4::new(x.z, y.z, z.z, 0.0),
            Vector4::new(-x.dot(center), -y.dot(center), -z.dot(center), 1.0),
        ]);
        let mut projection = Matrix4x4::from_scale(Vector3::new(1.0 / radius, 1.0 / radius, -1.0 / depth_range));
        projection.m43 = far / depth_range;
        Self { view, projection, center, texel: 2.0 * radius / resolution as f32, depth_scale: 1.0 / depth_range }
    }

    pub fn rain(eye: Vector3) -> Self {
        let texel = RAIN_EXTENT / RAIN_SIZE as f32;
        let snap = |v: f32| (v / texel).round_ties_even() * texel;
        let center = Vector3::new(snap(eye.x), eye.y.round_ties_even(), snap(eye.z));
        let axes = [Vector3::UNIT_X, Vector3::UNIT_Z, -Vector3::UNIT_Y];
        Self::new(center, axes, RAIN_EXTENT * 0.5, RAIN_HEIGHT, 2.0 * RAIN_HEIGHT, RAIN_SIZE)
    }

    pub fn lookup(&self) -> Matrix4x4 {
        self.view * self.projection * Matrix4x4::from_scale(Vector3::new(1.0, -1.0, 1.0))
    }
    pub fn frustum(&self) -> Frustum {
        Frustum::new(&(self.view * self.projection))
    }

    fn align(&mut self, resolution: u32) {
        let origin = (self.view * self.projection).translation();
        let half = resolution as f32 * 0.5;
        let adjust = |v: f32| ((v * half).round_ties_even() - v * half) / half;
        self.projection.m41 += adjust(origin.x);
        self.projection.m42 += adjust(origin.y);
    }
}

pub(super) struct Cascades {
    pub cameras: Vec<Camera>,
    pub resolution: u32,
    ends: [f32; 4],
    fade: [f32; 2],
}

impl Cascades {
    pub fn new(
        view: &Matrix4x4,
        projection: &Matrix4x4,
        request: ShadowRequest,
        resolution: i32,
        limit: u32,
    ) -> Option<Self> {
        let settings = request.settings;
        let length = request.direction.length_squared();
        if settings.cascade_count <= 0 || !length.is_finite() || length < 1e-8 || limit < 512 {
            return None;
        }
        let world = view.invert()?;
        let resolution = (resolution.clamp(256, 8192) as u32).min(limit / 2);
        let forward = request.direction.normalize();
        let up = if forward.y.abs() > 0.99 { Vector3::UNIT_Z } else { Vector3::UNIT_Y };
        let right = up.cross(forward).normalize();
        let axes = [right, forward.cross(right), forward];
        let perspective = projection.m34.abs() > 0.5;
        let half_x = 1.0 / projection.m11.abs().max(1e-6);
        let half_y = 1.0 / projection.m22.abs().max(1e-6);
        let ortho_focus = request.focus_distance.filter(|_| !perspective);
        let mut ends = [0.0; 4];
        let mut start = settings.near;
        let mut far = settings.far_distance().max(start + 1.0);
        let mut count = settings.cascade_count.min(4) as usize;
        if let Some(focus) = ortho_focus {
            let half = half_x.max(half_y);
            count = 1;
            start = focus - half;
            far = focus + half;
            ends[0] = far;
        } else {
            let splits = settings.cascade_splits;
            ends = [splits.x, splits.y, splits.z, 0.0];
            ends[count - 1] = far;
            let min = start + 0.01;
            if !min.is_finite() || !far.is_finite() || far < min {
                return None;
            }
            for end in &mut ends[..count] {
                *end = end.clamp(min, far);
            }
            ends[count..].fill(0.0);
        }
        let mut cameras = Vec::with_capacity(count);
        for &end in &ends[..count] {
            let mut corners = [Vector3::ZERO; 8];
            let mut center = Vector3::ZERO;
            let mut i = 0;
            for depth in [start, end] {
                let factor = if perspective { depth } else { 1.0 };
                for y in [-1.0, 1.0] {
                    for x in [-1.0, 1.0] {
                        let point = Vector3::new(x * half_x * factor, y * half_y * factor, depth).transform(&world);
                        corners[i] = point;
                        center += point;
                        i += 1;
                    }
                }
            }
            center /= 8.0;
            let radius = corners.iter().map(|corner| corner.distance(center)).fold(0.0, f32::max);
            let radius = (radius * 16.0).ceil() / 16.0;
            if !radius.is_finite() || radius <= 0.0 || !center.length_squared().is_finite() {
                return None;
            }
            let mut camera = Camera::new(center, axes, radius, radius, 2.0 * radius + CASTER_REACH, resolution);
            if settings.align_texel {
                camera.align(resolution);
            }
            cameras.push(camera);
            start = end;
        }
        let fade_start = if ortho_focus.is_some() { far } else { settings.far_fade_start.min(far) };
        Some(Self { cameras, resolution, ends, fade: [fade_start, far.max(fade_start + 0.01)] })
    }

    pub fn write(&self, request: ShadowRequest, bias_scale: f32, params: &mut SceneParams) {
        let mut texels = [0.0; 4];
        let mut depths = [0.0; 4];
        let vector = |[x, y, z, w]: [f32; 4]| Vector4::new(x, y, z, w);
        for (i, camera) in self.cameras.iter().enumerate() {
            params.shadow_matrix[i] = camera.lookup();
            texels[i] = camera.texel;
            depths[i] = camera.depth_scale;
        }
        let settings = request.settings;
        params.shadow_texture = 1;
        params.shadow_cascade_count = self.cameras.len() as u32;
        params.shadow_splits = vector(self.ends);
        params.shadow_texel_sizes = vector(texels);
        params.shadow_depth_scales = vector(depths);
        [params.shadow_fade_start, params.shadow_fade_end] = self.fade;
        params.shadow_depth_bias = settings.depth_bias as f32 * bias_scale;
        params.shadow_slope_bias = settings.slope_scaled_depth_bias * bias_scale;
        params.shadow_cascade_fade = settings.cascade_fade_range_scale.clamp(0.0, 0.5);
        params.shadow_map_size = (self.resolution * 2) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_pipeline::ShadowSettings;

    #[test]
    fn rain_is_snapped_top_down_and_reversed() {
        let rain = Camera::rain(Vector3::new(3.15, 5.51, 4.98));
        assert_eq!(rain.center, Vector3::new(3.125, 6.0, 5.0));
        let lookup = rain.lookup();
        let high = (rain.center + Vector3::new(128.0, 1000.0, 128.0)).transform(&lookup);
        assert!(high.distance(Vector3::new(1.0, -1.0, 1.0)) < 1e-5);
        assert!((rain.center - Vector3::UNIT_Y * 1000.0).transform(&lookup).z.abs() < 1e-5);
    }

    #[test]
    fn perspective_splits_and_orthographic_focus() {
        let view = Matrix4x4::from_translation(Vector3::new(0.245, -3.76, 8.421));
        let proj = Matrix4x4::IDENTITY;
        let request = ShadowRequest {
            direction: -Vector3::UNIT_Y,
            settings: ShadowSettings::default(),
            focus_distance: Some(18.0),
        };
        let ortho = Cascades::new(&view, &proj, request, 128, 2048).unwrap();
        assert_eq!(ortho.resolution, 256);
        assert_eq!(ortho.ends, [19.0, 0.0, 0.0, 0.0]);
        assert_eq!(ortho.cameras.len(), 1);
        assert_eq!(ortho.fade[0], 19.0);
        let mut perspective = proj;
        perspective.m34 = 1.0;
        let all = Cascades::new(&view, &perspective, request, 8192, 4096).unwrap();
        assert_eq!(all.resolution, 2048);
        assert_eq!(all.ends, [32.0, 160.0, 900.0, 3010.0]);
        for camera in all.cameras {
            let origin = camera.lookup().translation() * 1024.0;
            for n in [origin.x, origin.y] {
                assert!((n - n.round()).abs() < 1e-4);
            }
            let z = camera.center.transform(&camera.lookup()).z;
            assert!(z > 0.0 && z < 0.5);
        }
        let disabled = ShadowRequest { direction: Vector3::ZERO, ..request };
        assert!(Cascades::new(&view, &proj, disabled, 512, 1024).is_none());
        assert!(Cascades::new(&Matrix4x4::ZERO, &proj, request, 512, 1024).is_none());
    }
}
