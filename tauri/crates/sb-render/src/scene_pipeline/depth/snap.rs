//! Snap to floor uses one orthographic depth map for the selection. Each rectangle is
//! reduced on the GPU using its own centre plane. Only one float per group comes back.
use sb_contract::{AppError, Result};
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_settings::RenderFilter;
use sb_viewport::{BoundingBox, Frustum};
use std::collections::HashSet;
use wgpu::TextureUsages;

use super::super::{
    record,
    target::{depth_attachment, texture},
    Frame, LightingBuffer, Record, ViewGroup, ViewLayout, DEPTH_FORMAT,
};
use super::reduce::Reduction;
use crate::gpu_core::read_buffer;
use crate::scene_core::{DrawList, Part, RenderScene, SceneResources, SelectableId};

const SIZE: u32 = 512;
pub const MAX_SNAP_GROUPS: usize = 256;

#[derive(Debug, Clone)]
pub struct SnapDepthRequest {
    /// Unit direction from the object towards the surface, such as -Y.
    pub direction: Vector3,
    pub max_distance: f32,
    /// In scene coordinates. The selection can move as one box or in smaller groups.
    pub groups: Vec<BoundingBox>,
    pub excluded: HashSet<SelectableId>,
    pub target_meshes: bool,
    /// Includes collision surfaces even when hidden by the viewport filter.
    pub target_collision: bool,
}

impl Default for SnapDepthRequest {
    fn default() -> Self {
        Self {
            direction: -Vector3::UNIT_Y,
            max_distance: 1000.0,
            groups: Vec::new(),
            excluded: HashSet::new(),
            target_meshes: true,
            target_collision: false,
        }
    }
}

/// Distance from a box's centre to its leading face along the given unit direction.
pub fn face_distance(bounds: BoundingBox, direction: Vector3) -> f32 {
    ((bounds.max - bounds.min) * 0.5).dot(direction.abs())
}

record! {
    /// One rectangle for `Group` in SnapDepth.wgsl. The end coordinates are exclusive.
    pub struct SnapGroup {
        rect: [u32; 4],
        limit: Vector4,
    }
}

pub(super) struct Projection {
    pub view: Matrix4x4,
    pub projection: Matrix4x4,
    pub near: f32,
    pub range: f32,
    pub rectangles: Vec<u8>,
}

impl SnapDepthRequest {
    pub fn validate(&self) -> Result<()> {
        let len = self.direction.length_squared();
        if len < 1e-8 || !len.is_finite() || self.max_distance < 0.0 || !self.max_distance.is_finite() {
            return Err(AppError::invalid("Invalid snap direction or distance"));
        }
        if self.groups.iter().any(|b| {
            !b.min.length_squared().is_finite()
                || !b.max.length_squared().is_finite()
                || b.min.x > b.max.x
                || b.min.y > b.max.y
                || b.min.z > b.max.z
        }) {
            return Err(AppError::invalid("Invalid bounds for snap to floor"));
        }
        Ok(())
    }

    fn filter(&self, visible: RenderFilter) -> RenderFilter {
        let meshes = if self.target_meshes { visible.0 & !RenderFilter::Collision.0 } else { 0 };
        let collision = if self.target_collision { RenderFilter::Collision.0 } else { 0 };
        RenderFilter(meshes | collision)
    }

    pub(super) fn projection(&self) -> Result<Option<Projection>> {
        self.validate()?;
        if self.groups.is_empty() {
            return Ok(None);
        }
        let travel = self.direction.normalize();
        let helper = if travel.y.abs() > 0.9 { Vector3::UNIT_Z } else { Vector3::UNIT_Y };
        let right = helper.cross(travel).normalize();
        let up = travel.cross(right);
        let mut min_r = f32::MAX;
        let mut min_u = f32::MAX;
        let mut max_r = f32::MIN;
        let mut max_u = f32::MIN;
        let mut near = f32::MAX;
        let mut far = f32::MIN;
        let groups = &self.groups[..self.groups.len().min(MAX_SNAP_GROUPS)];
        for &bounds in groups {
            for corner in bounds.corners() {
                let r = right.dot(corner);
                let u = up.dot(corner);
                min_r = min_r.min(r);
                max_r = max_r.max(r);
                min_u = min_u.min(u);
                max_u = max_u.max(u);
            }
            let plane = travel.dot(bounds.center());
            near = near.min(plane);
            far = far.max(plane + face_distance(bounds, travel) + self.max_distance);
        }
        let range = (far - near).max(0.01);
        let half_r = ((max_r - min_r) * 0.5 * 1.02).max(0.01);
        let half_u = ((max_u - min_u) * 0.5 * 1.02).max(0.01);
        let center = right * ((min_r + max_r) * 0.5) + up * ((min_u + max_u) * 0.5) + travel * near;
        if !range.is_finite() || !center.length_squared().is_finite() {
            return Err(AppError::invalid("Snap bounds exceed the scene range"));
        }
        let view = Matrix4x4::from_rows([
            Vector4::new(right.x, up.x, travel.x, 0.0),
            Vector4::new(right.y, up.y, travel.y, 0.0),
            Vector4::new(right.z, up.z, travel.z, 0.0),
            Vector4::new(-right.dot(center), -up.dot(center), -travel.dot(center), 1.0),
        ]);
        let mut projection = Matrix4x4::from_scale(Vector3::new(1.0 / half_r, 1.0 / half_u, -1.0 / range));
        projection.m43 = 1.0;
        let lookup = view * projection * Matrix4x4::from_scale(Vector3::new(1.0, -1.0, 1.0));
        let mut rectangles = Vec::with_capacity(groups.len() * SnapGroup::SIZE as usize);
        for &bounds in groups {
            let mut low = Vector3::splat(f32::MAX);
            let mut high = Vector3::splat(f32::MIN);
            for corner in bounds.corners() {
                let texel = (corner.transform(&lookup) * 0.5 + Vector3::splat(0.5)) * SIZE as f32;
                low = low.min(texel);
                high = high.max(texel);
            }
            let start = |v: f32| (v.floor() as u32).min(SIZE - 1);
            let end = |v: f32, min: u32| (v.ceil() as u32).clamp(min + 1, SIZE);
            let (x, y) = (start(low.x), start(low.y));
            let limit = 1.0 - (travel.dot(bounds.center()) - near) / range;
            SnapGroup { rect: [x, y, end(high.x, x), end(high.y, y)], limit: Vector4::new(limit, 0.0, 0.0, 0.0) }
                .write(&mut rectangles);
        }
        Ok(Some(Projection { view, projection, near, range, rectangles }))
    }

    pub(in crate::scene_pipeline) fn draw(
        &self,
        resources: &SceneResources,
        layout: &ViewLayout,
        lighting: &LightingBuffer,
        scene: &RenderScene,
        frame: &Frame,
    ) -> Result<Vec<Option<f32>>> {
        let filter = self.filter(scene.filter);
        let no_hits = || vec![None; self.groups.len()];
        if filter.0 == 0 {
            self.validate()?;
            return Ok(no_hits());
        }
        let Some(map) = self.projection()? else { return Ok(no_hits()) };
        let count = self.groups.len().min(MAX_SNAP_GROUPS);
        let gpu = &resources.gpu;
        let mut list = DrawList::new(gpu);
        scene.list_depth_casters(&Frustum::new(&(map.view * map.projection)), filter, &self.excluded, &mut list);
        if list.is_empty(Part::All) {
            return Ok(no_hits());
        }
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let depth = texture(gpu, "snap depth", [SIZE; 2], DEPTH_FORMAT, usage)
            .ok_or_else(|| AppError::internal("Not enough graphics memory for snap to floor"))?;
        let view = ViewGroup::new(layout, lighting).map_err(|e| AppError::internal(e.to_string()))?;
        let groups = resources.update();
        let mut params = frame.params;
        params.view = map.view;
        params.projection = map.projection;
        params.camera_clip = Vector4::ZERO;
        params.shadow_texture = 0;
        params.rain_texture = 0;
        view.write(gpu, &params);
        lighting.write(gpu, &frame.lighting_sets);
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("snap") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("snap depth"),
                color_attachments: &[],
                depth_stencil_attachment: Some(depth_attachment(&depth, true)),
                ..Default::default()
            });
            pass.set_bind_group(0, view.group(), &[]);
            list.record(&mut pass, &groups, Part::All);
        }
        let reduction = Reduction::new(resources, "SnapDepth", count, map.rectangles.len())
            .map_err(|e| AppError::internal(e.to_string()))?;
        reduction.dispatch(resources, &mut encoder, &depth, &map.rectangles, [count as u32 * 16, 16, 1]);
        gpu.submit("drawing snap depth", encoder.finish())
            .ok_or_else(|| AppError::internal("The graphics card could not draw snap depth"))?;
        let bytes =
            read_buffer(gpu, &reduction.result, 0..count as u64 * 4).map_err(|e| AppError::internal(e.to_string()))?;
        Ok(self.planes(&map, &bytes))
    }

    pub(super) fn planes(&self, map: &Projection, bytes: &[u8]) -> Vec<Option<f32>> {
        let mut planes = vec![None; self.groups.len()];
        let direction = self.direction.normalize();
        for ((slot, bounds), bytes) in planes.iter_mut().zip(&self.groups).zip(bytes.as_chunks::<4>().0) {
            let value = f32::from_le_bytes(*bytes);
            if value > 0.0 {
                // The shared projection may extend past this particular group's reach.
                let plane = map.near + (1.0 - value) * map.range;
                let distance = plane - direction.dot(bounds.center()) - face_distance(*bounds, direction);
                if distance <= self.max_distance {
                    *slot = Some(plane);
                }
            }
        }
        planes
    }
}
