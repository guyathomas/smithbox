use std::ops::Range;
use std::sync::Arc;

use sb_io::Matrix4x4;
use sb_resources::material_definitions::Blending;
use sb_viewport::BoundingBox;
use wgpu::{
    BlendComponent, BlendFactor, BlendOperation, BlendState, CompareFunction, Face, IndexFormat, PrimitiveState,
    PrimitiveTopology,
};

use super::{Billboard, Material, ModelParticle};
use crate::flver_geometry::VertexFormat;
use crate::flver_model::ModelResource;
use crate::gpu_core::{Constants, GeometrySlot, OutOfMemory, RenderPipelineDesc, ShaderKey, VertexLayout};
use crate::mesh_proxies::MeshScene;
use crate::scene_core::{DrawOrder, RenderSet};
use crate::scene_pipeline::{depth_state, overlay_targets, scene_targets, LINEAR_OUTPUT};

/// Share one of these between all billboard batches on a card.
#[derive(Clone)]
pub struct Quad(Arc<GeometrySlot>);

impl Quad {
    pub fn new(scene: &MeshScene) -> Result<Self, OutOfMemory> {
        let vertices = [-0.5f32, -0.5, 0.5, -0.5, 0.5, 0.5, -0.5, 0.5].into_iter().flat_map(f32::to_le_bytes).collect();
        let indices = [0u16, 1, 2, 0, 2, 3].into_iter().flat_map(u16::to_le_bytes).collect();
        let geometry = &scene.resources.geometry;
        let slot = geometry.add(vertices, 8, indices)?;
        geometry.flush();
        Ok(Self(Arc::new(slot)))
    }
}

/// The first face set of one FLVER mesh with UV coordinates.
#[derive(Clone)]
pub struct Submesh {
    pub number: usize,
    pub geometry: Arc<GeometrySlot>,
    pub vertices: VertexLayout,
    pub indices: Range<u32>,
    pub index_format: IndexFormat,
    pub strip: bool,
    pub cull_back: bool,
    pub opaque: bool,
    pub uv_scale_1024: bool,
    pub local_transform: Matrix4x4,
    pub bounds: BoundingBox,
}

impl Submesh {
    pub fn of(model: &ModelResource) -> impl Iterator<Item = Self> + '_ {
        model.meshes.iter().enumerate().filter_map(|(number, mesh)| {
            if !matches!(
                mesh.format,
                VertexFormat::Standard | VertexFormat::Uv2 | VertexFormat::Uv3 | VertexFormat::Deform
            ) {
                return None;
            }
            let face = mesh.face_sets.first().filter(|f| f.index_count > 0)?;
            let material = model.materials.get(mesh.material)?.material();
            Some(Self {
                number,
                geometry: mesh.geometry.clone(),
                vertices: mesh.format.layout(),
                indices: face.first_index..face.first_index.checked_add(face.index_count)?,
                index_format: mesh.index_format,
                strip: face.is_triangle_strip,
                cull_back: face.culls_backfaces && !material.definition.as_ref().is_some_and(|d| d.cull_none),
                opaque: material.blending == Blending::Opaque,
                uv_scale_1024: material.constants.iter().any(|(id, v)| id == 51 && v != 0.),
                local_transform: mesh.local_transform,
                bounds: mesh.bounds,
            })
        })
    }
}

pub(super) struct Geometry {
    pub slot: Arc<GeometrySlot>,
    pub index_format: IndexFormat,
    pub indices: Range<u32>,
    pub vertices: VertexLayout,
    pub stride: u64,
    pub min_count: u64,
    primitive: PrimitiveState,
    model: bool,
    opaque: bool,
    uv_scale_1024: bool,
}

impl From<&Quad> for Geometry {
    fn from(quad: &Quad) -> Self {
        Self {
            slot: quad.0.clone(),
            index_format: IndexFormat::Uint16,
            indices: 0..6,
            vertices: VertexLayout {
                stride: 8,
                step: wgpu::VertexStepMode::Vertex,
                attributes: wgpu::vertex_attr_array![0=> Float32x2].to_vec(),
            },
            stride: Billboard::SIZE,
            min_count: 64,
            primitive: PrimitiveState::default(),
            model: false,
            opaque: false,
            uv_scale_1024: false,
        }
    }
}

impl From<&Submesh> for Geometry {
    fn from(part: &Submesh) -> Self {
        Self {
            slot: part.geometry.clone(),
            index_format: part.index_format,
            indices: part.indices.clone(),
            vertices: part.vertices.clone(),
            stride: ModelParticle::SIZE,
            min_count: 16,
            primitive: PrimitiveState {
                topology: if part.strip { PrimitiveTopology::TriangleStrip } else { PrimitiveTopology::TriangleList },
                strip_index_format: part.strip.then_some(part.index_format),
                cull_mode: part.cull_back.then_some(Face::Back),
                ..Default::default()
            },
            model: true,
            opaque: part.opaque,
            uv_scale_1024: part.uv_scale_1024,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Style {
    blend: u32,
    no_depth: bool,
    pub order: DrawOrder,
}

impl Geometry {
    pub fn style(&self, material: Material) -> Style {
        let screen = material.flags & (Material::DISTORTION | Material::RADIAL_BLUR) != 0;
        Style {
            blend: material.blend,
            no_depth: !self.model && material.flags & Material::LENS_FLARE != 0,
            order: if self.opaque && matches!(material.blend, 2 | 6) {
                DrawOrder::Opaque
            } else if !self.model && screen {
                DrawOrder::ScreenEffect
            } else {
                DrawOrder::Transparent
            },
        }
    }

    pub fn describe(&self, scene: &MeshScene, style: Style) -> RenderPipelineDesc {
        let mut depth = depth_state(style.order == DrawOrder::Opaque);
        if style.no_depth {
            depth.depth_compare = Some(CompareFunction::Always);
        }
        let blend = blend_for(style.blend);
        RenderPipelineDesc {
            shader: ShaderKey::new(if self.model { "FxModel" } else { "FxBillboard" }),
            vertex: "vs_main",
            fragment: Some("fs_main"),
            constants: Constants::new().with(LINEAR_OUTPUT, scene.set == RenderSet::Scene).with(51, self.uv_scale_1024),
            layouts: scene.layouts.clone(),
            vertices: Some(self.vertices.clone()),
            primitive: self.primitive,
            depth: Some(depth),
            targets: match scene.set {
                RenderSet::Scene => scene_targets(blend, false),
                RenderSet::Overlay => overlay_targets(blend),
            },
        }
    }
}

fn blend_for(mode: u32) -> Option<BlendState> {
    use BlendFactor::{Dst, One, OneMinusSrcAlpha, SrcAlpha, Zero};
    use BlendOperation::{Add, ReverseSubtract};
    let (src_factor, dst_factor, operation) = match mode {
        1 => return None,
        3 => (Dst, Zero, Add),
        0 | 4 | 7 => (SrcAlpha, One, Add),
        5 => (SrcAlpha, One, ReverseSubtract),
        _ => (SrcAlpha, OneMinusSrcAlpha, Add),
    };
    Some(BlendState {
        color: BlendComponent { src_factor, dst_factor, operation },
        alpha: BlendComponent { src_factor: Zero, dst_factor: One, operation: Add },
    })
}
