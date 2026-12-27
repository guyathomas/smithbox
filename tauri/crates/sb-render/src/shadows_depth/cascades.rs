use sb_io::{Matrix4x4, Vector3, Vector4};

use super::straight_view::{axes, StraightView};
use crate::scene_pipeline::{SceneParams, ShadowRequest};

pub(super) const MAX_CASCADES: usize = 4;

/// Up to 4 views from the sun, each for a range of distances from the camera
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cascades {
    pub views: Vec<StraightView>,
    /// Where each ends, how wide its texels are, and its depth for each metre
    ends: [f32; MAX_CASCADES],
    texel_sizes: [f32; MAX_CASCADES],
    depth_scales: [f32; MAX_CASCADES],
    fade: [f32; 2],
    depth_bias: f32,
    slope_bias: f32,
    cascade_fade: f32,
}

impl Cascades {
    /// What is so far from a cascade towards the sun can still cast into it
    const CASTER_REACH: f32 = 1000.0;

    /// `size` is that of each cascade in texels. `None` if there are no shadows: some GPARAMs ask for 0 cascades.
    pub fn new(
        request: &ShadowRequest,
        view: &Matrix4x4,
        projection: &Matrix4x4,
        size: u32,
        bias_scale: f32,
    ) -> Option<Self> {
        let ShadowRequest { direction, settings, focus_distance } = request;
        if settings.cascade_count <= 0 || direction.length_squared() < 1e-8 {
            return None;
        }
        let camera = view.invert()?;
        let ahead = direction.normalize();
        let mut count = (settings.cascade_count as usize).min(MAX_CASCADES);
        let mut far = settings.far_distance().max(settings.near + 1.0);
        // How much the camera sees to each side: with perspective one metre ahead, otherwise everywhere
        let has_perspective = projection.m34.abs() > 0.5;
        let half = [projection.m11, projection.m22].map(|scale| 1.0 / scale.abs().max(1e-6));

        let mut start = settings.near;
        let splits = settings.cascade_splits;
        let mut ends = [splits.x, splits.y, splits.z, 0.0];
        let around = focus_distance.filter(|_| !has_perspective);
        if let Some(focus) = around {
            let depth = half[0].max(half[1]);
            (count, start, far) = (1, focus - depth, focus + depth);
            ends[0] = far;
        } else {
            ends[count - 1] = far;
            ends[..count].iter_mut().for_each(|end| *end = end.max(settings.near + 0.01).min(far));
        }

        // Unless it shines straight down
        let axes = axes(ahead, if ahead.y.abs() > 0.99 { Vector3::UNIT_Z } else { Vector3::UNIT_Y });
        let fade_start = if around.is_some() { far } else { settings.far_fade_start.min(far) };
        let mut result = Self {
            views: Vec::with_capacity(count),
            ends: [0.0; MAX_CASCADES],
            texel_sizes: [0.0; MAX_CASCADES],
            depth_scales: [0.0; MAX_CASCADES],
            fade: [fade_start, far.max(fade_start + 0.01)],
            depth_bias: settings.depth_bias as f32 * bias_scale,
            slope_bias: settings.slope_scaled_depth_bias * bias_scale,
            cascade_fade: settings.cascade_fade_range_scale.clamp(0.0, 0.5),
        };
        for (number, &end) in ends[..count].iter().enumerate() {
            // A sphere has the same size however the camera turns, so its texels stay where they are
            let [x, y] = half;
            let widths = [start, end].map(|depth| (depth, if has_perspective { depth } else { 1.0 }));
            let corners = widths.map(|(depth, by)| {
                [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]]
                    .map(|[right, up]| Vector3::new(right * (x * by), up * (y * by), depth).transform(&camera))
            });
            let corners = corners.as_flattened();
            let center = corners.iter().fold(Vector3::ZERO, |sum, corner| sum + *corner) / 8.0;
            let radius = corners.iter().map(|corner| corner.distance(center)).fold(0.0, f32::max);
            // Otherwise rounding would change the size from frame to frame
            let radius = (radius * 16.0).ceil() / 16.0;
            let near = -(radius + Self::CASTER_REACH);
            let mut view = StraightView::new(axes, center, [radius; 2], near, radius);
            if settings.align_texel {
                view.align(size);
            }
            result.views.push(view);
            result.ends[number] = end;
            result.texel_sizes[number] = 2.0 * radius / size as f32;
            result.depth_scales[number] = 1.0 / (radius - near);
            start = end;
        }
        Some(result)
    }

    pub fn fill(&self, params: &mut SceneParams, size: u32) {
        let row = |[x, y, z, w]: [f32; 4]| Vector4::new(x, y, z, w);
        params.shadow_matrix.iter_mut().zip(&self.views).for_each(|(matrix, view)| *matrix = view.lookup());
        params.shadow_splits = row(self.ends);
        params.shadow_texel_sizes = row(self.texel_sizes);
        params.shadow_depth_scales = row(self.depth_scales);
        params.shadow_texture = 1;
        params.shadow_cascade_count = self.views.len() as u32;
        [params.shadow_fade_start, params.shadow_fade_end] = self.fade;
        params.shadow_depth_bias = self.depth_bias;
        params.shadow_slope_bias = self.slope_bias;
        params.shadow_cascade_fade = self.cascade_fade;
        params.shadow_map_size = size as f32 * 2.0;
    }
}
