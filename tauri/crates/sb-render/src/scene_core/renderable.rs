use std::ops::Range;
use std::sync::Arc;

use sb_settings::RenderFilter;
use sb_viewport::{BoundingBox, DrawGroups};
use wgpu::util::DrawIndexedIndirectArgs;
use wgpu::{IndexFormat, RenderPipeline};

use super::InstanceData;
use crate::gpu_core::{BufferSlot, GeometryBuffers, GeometrySlot, RenderPipelineDesc};

/// One draw of a scene: a mesh or a part of it, a marker of the editor, a volume of fog, or the particles of an effect
#[derive(Debug, Clone)]
pub struct Renderable {
    pub bounds: BoundingBox,
    pub mesh: MeshDraw,
    /// In place of `mesh` for the pipeline of the wireframe view, where that needs a copy whose triangles share no vertices
    pub wireframe_mesh: Option<MeshDraw>,
    pub pipelines: MeshPipelines,
    pub order: DrawOrder,
    /// It is drawn if the scene's filter shares a kind with it
    pub filter: RenderFilter,
    /// `None` is always drawn. The meshes of one object share theirs.
    pub groups: Option<Arc<DrawGroups>>,
    pub visible: bool,
    /// Whether its material can write to the target of the glow, see [`DrawList::can_glow`](super::DrawList::can_glow)
    pub can_glow: bool,
    /// For what would cover the lines: the outline of the selection, and a depth prepass
    pub hidden_in_wireframe: bool,
    /// What a click on it selects
    pub selects: Option<SelectableId>,
}

impl Renderable {
    /// Opaque, visible, of every filter and in no draw group
    pub fn new(bounds: BoundingBox, mesh: MeshDraw, pipelines: MeshPipelines) -> Self {
        Self {
            bounds,
            mesh,
            wireframe_mesh: None,
            pipelines,
            order: DrawOrder::default(),
            filter: RenderFilter::All,
            groups: None,
            visible: true,
            can_glow: false,
            hidden_in_wireframe: false,
            selects: None,
        }
    }
}

/// When something is drawn, from first to last
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DrawOrder {
    /// Only the depth of a mesh that is `Opaque` as well, so that its slow shader runs once for each pixel. It is left out
    /// unless [`View::depth_prepass`](super::View::depth_prepass) is set.
    DepthPrepass,
    /// In whatever order is fastest
    #[default]
    Opaque,
    /// On what is opaque and under all that is transparent, such as the grid
    BeforeTransparent,
    /// The farthest first, by the middle of the bounds
    Transparent,
    /// Reads the colour of all that was drawn before it, such as distortion
    ScreenEffect,
    /// Over everything
    OnTop,
}

/// Something that can be selected. The editor gives it its number and knows what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SelectableId(pub u64);

/// What a renderable is drawn with. All have the groups of [`SceneResources::layouts`](super::SceneResources::layouts).
#[derive(Debug, Clone)]
pub struct MeshPipelines {
    pub main: RenderPipeline,
    /// Draws which entity it is, see [`picking_targets`](crate::scene_pipeline::picking_targets). Without it a click goes
    /// through to what is behind.
    pub picking: Option<RenderPipeline>,
    /// Only for what casts a shadow of the sun
    pub shadow: Option<RenderPipeline>,
    /// Only writes depth, for other views of the scene such as the one that objects are snapped to. It is there whether
    /// or not the mesh casts a shadow.
    pub depth: Option<RenderPipeline>,
    /// Made when the wireframe view is first shown, see
    /// [`RenderScene::request_wireframes`](super::RenderScene::request_wireframes). Without it that view shows `main`.
    pub wireframe: Option<Arc<RenderPipelineDesc>>,
}

impl From<RenderPipeline> for MeshPipelines {
    fn from(main: RenderPipeline) -> Self {
        Self { main, picking: None, shadow: None, depth: None, wireframe: None }
    }
}

/// Which pool the instances are in
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstancePool {
    /// [`SceneResources::instances`](super::SceneResources::instances)
    Meshes,
    /// [`SceneResources::grass`](super::SceneResources::grass)
    Grass,
}

/// The instances that are drawn at once
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instances {
    pub pool: InstancePool,
    pub first: u32,
    pub count: u32,
}

impl Instances {
    /// All that fit in a slot of `pool`. It must have been allocated with [`InstanceData::SIZE`] as its alignment.
    pub fn all_in(pool: InstancePool, slot: &BufferSlot) -> Self {
        let count = (slot.size() / InstanceData::SIZE) as u32;
        Self { pool, first: slot.index(InstanceData::SIZE), count }
    }
}

/// What is drawn: indices of a mesh, and instances. It keeps the buffers of the mesh, but not the slot of the instances.
#[derive(Debug, Clone)]
pub struct MeshDraw {
    pub(super) buffers: GeometryBuffers,
    /// Meshes with the same number have the same buffers
    pub(super) geometry: u32,
    pub(crate) format: IndexFormat,
    pub(crate) pool: InstancePool,
    pub(crate) arguments: DrawIndexedIndirectArgs,
}

impl MeshDraw {
    /// Draws `indices` of a mesh with vertices of `stride` bytes. `None` while the mesh isn't on the graphics card
    /// ([`GeometrySlot::when_uploaded`] tells when it is).
    ///
    /// Indices past the end are left out, because wgpu would refuse the whole frame for them.
    pub fn new(
        mesh: &GeometrySlot,
        stride: u64,
        format: IndexFormat,
        indices: Range<u32>,
        instances: Instances,
    ) -> Option<Self> {
        let count = (mesh.index_size() / format.byte_size() as u64) as u32;
        let indices = indices.start.min(count)..indices.end.min(count);
        Some(Self {
            buffers: mesh.buffers()?,
            geometry: mesh.batch(),
            format,
            pool: instances.pool,
            arguments: DrawIndexedIndirectArgs {
                index_count: indices.len() as u32,
                instance_count: instances.count,
                first_index: mesh.first_index(format) + indices.start,
                base_vertex: mesh.base_vertex(stride),
                first_instance: instances.first,
            },
        })
    }

    /// Changes how many instances are drawn, for particles
    pub fn set_instances(&mut self, instances: Instances) {
        self.pool = instances.pool;
        self.arguments.first_instance = instances.first;
        self.arguments.instance_count = instances.count;
    }
}
