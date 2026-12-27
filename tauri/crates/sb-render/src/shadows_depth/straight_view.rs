use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_viewport::Frustum;
use wgpu::{RenderPass, TextureUsages, TextureView};

use crate::gpu_core::Gpu;
use crate::scene_pipeline::{create_texture, depth_attachment, SceneParams, DEPTH_FORMAT};

/// Looks along a direction without perspective
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct StraightView {
    pub view: Matrix4x4,
    pub projection: Matrix4x4,
}

/// The way to the right, up, and ahead
pub(super) type Axes = [Vector3; 3];

/// `up` is only roughly that
pub(super) fn axes(ahead: Vector3, up: Vector3) -> Axes {
    let right = up.cross(ahead).normalize();
    [right, ahead.cross(right), ahead]
}

impl StraightView {
    /// Shows `half` metres to each side of `center`, and from `near` to `far` metres ahead of it
    pub fn new(axes: Axes, center: Vector3, half: [f32; 2], near: f32, far: f32) -> Self {
        let [x, y, z] = axes;
        let view = Matrix4x4::from_rows([
            Vector4::new(x.x, y.x, z.x, 0.0),
            Vector4::new(x.y, y.y, z.y, 0.0),
            Vector4::new(x.z, y.z, z.z, 0.0),
            Vector4::new(-x.dot(center), -y.dot(center), -z.dot(center), 1.0),
        ]);
        let range = far - near;
        let projection = Matrix4x4::from_rows([
            Vector4::new(1.0 / half[0], 0.0, 0.0, 0.0),
            Vector4::new(0.0, 1.0 / half[1], 0.0, 0.0),
            Vector4::new(0.0, 0.0, -1.0 / range, 0.0),
            Vector4::new(0.0, 0.0, far / range, 1.0),
        ]);
        Self { view, projection }
    }

    /// Moves it by less than a texel, so that the middle of the world is on a corner of one
    pub fn align(&mut self, texels: u32) {
        let origin = Vector4::UNIT_W.transform(&(self.view * self.projection));
        let half = texels as f32 * 0.5;
        let off = |at: f32| ((at * half).round_ties_even() - at * half) / half;
        self.projection.m41 += off(origin.x);
        self.projection.m42 += off(origin.y);
    }

    pub fn frustum(&self) -> Frustum {
        Frustum::new(&(self.view * self.projection))
    }

    /// From the world to the map: x to the right and y down, both from -1 to 1
    pub fn lookup(&self) -> Matrix4x4 {
        self.view * self.projection * Matrix4x4::from_scale(Vector3::new(1.0, -1.0, 1.0))
    }

    /// What shaders are told that draw it, by what they are told of the frame
    pub fn params(&self, frame: &SceneParams) -> SceneParams {
        let mut params = *frame;
        (params.view, params.projection) = (self.view, self.projection);
        (params.shadow_texture, params.rain_texture, params.light_clusters_built) = (0, 0, 0);
        params.camera_clip = Vector4::ZERO;
        params
    }
}

/// `None` without memory for it, which the card then reports
pub(super) fn make_map(gpu: &Gpu, label: &str, size: u32) -> Option<TextureView> {
    let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC;
    let map = create_texture(gpu, label, [size; 2], DEPTH_FORMAT, usage);
    if map.is_none() {
        gpu.report(format!("There is no memory for the {label}, {size} texels wide"));
    }
    map
}

pub(super) fn begin<'e>(encoder: &'e mut wgpu::CommandEncoder, label: &str, map: &TextureView) -> RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        depth_stencil_attachment: Some(depth_attachment(map, true)),
        ..Default::default()
    })
}
