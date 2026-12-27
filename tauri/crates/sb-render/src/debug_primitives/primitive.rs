use std::sync::Arc;

use sb_viewport::BoundingBox;
use wgpu::{vertex_attr_array, IndexFormat, PrimitiveTopology, VertexStepMode};

use super::{Shape, ShapeKind};
use crate::gpu_core::{GeometrySlot, OutOfMemory, ShaderKey, VertexLayout};
use crate::scene_core::{Instances, MeshDraw, SceneResources};

/// A [`Shape`] on the graphics card. Any number of [`PrimitiveProxy`](super::PrimitiveProxy) can show it.
pub struct Primitive {
    pub(super) geometry: GeometrySlot,
    pub(super) kind: ShapeKind,
    pub(super) index_format: IndexFormat,
    pub(super) index_count: u32,
    pub bounds: BoundingBox,
    /// See [`Shape::framing`]
    pub framing: BoundingBox,
}

const STRIDE: u64 = 12;

impl Primitive {
    /// It is drawn after the next [flush](crate::gpu_core::GeometryPool::flush)
    pub fn new(scene: &SceneResources, shape: &Shape) -> Result<Arc<Self>, OutOfMemory> {
        let vertices = shape.points.iter().flat_map(|point| [point.x, point.y, point.z]).flat_map(f32::to_le_bytes);
        let index_count = shape.points.len() as u32;
        let (index_format, indices) = match u16::try_from(index_count) {
            Ok(count) => (IndexFormat::Uint16, (0..count).flat_map(u16::to_le_bytes).collect()),
            Err(_) => (IndexFormat::Uint32, (0..index_count).flat_map(u32::to_le_bytes).collect()),
        };
        Ok(Arc::new(Self {
            geometry: scene.geometry.add(vertices.collect(), STRIDE, indices)?,
            kind: shape.kind,
            index_format,
            index_count,
            bounds: shape.bounds(),
            framing: shape.framing,
        }))
    }

    pub(crate) fn geometry(&self) -> &GeometrySlot {
        &self.geometry
    }

    /// Draws it so many times. `None` while it isn't on the card.
    pub(crate) fn mesh(&self, instances: Instances) -> Option<MeshDraw> {
        MeshDraw::new(&self.geometry, STRIDE, self.index_format, 0..self.index_count, instances)
    }

    pub(crate) fn vertices() -> VertexLayout {
        let attributes = vertex_attr_array![0 => Float32x3].to_vec();
        VertexLayout { stride: STRIDE, step: VertexStepMode::Vertex, attributes }
    }

    pub(super) fn shader(&self) -> ShaderKey {
        ShaderKey::new(if self.kind == ShapeKind::Grid { "ViewportGrid" } else { "DebugWire" })
    }

    pub(crate) fn topology(&self) -> PrimitiveTopology {
        match self.kind {
            ShapeKind::Lines => PrimitiveTopology::LineList,
            ShapeKind::Triangles | ShapeKind::Grid => PrimitiveTopology::TriangleList,
        }
    }
}
