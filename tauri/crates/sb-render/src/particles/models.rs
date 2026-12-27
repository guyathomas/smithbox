use std::sync::Arc;

use sb_io::{Matrix4x4, Vector2, Vector4};
use wgpu::{BindGroupLayout, IndexFormat, PrimitiveState, PrimitiveTopology, VertexFormat};

use super::{ParticleBlend, ParticleShape, Particles};
use crate::gpu_core::{Constants, GeometrySlot, RenderPipelineDesc, ShaderKey};
use crate::mesh_proxies::MeshPart;
use crate::resources::Handle;
use crate::scene_core::{DrawOrder, Instances, MeshDraw, RenderSet};
use crate::scene_pipeline::{depth_state, record, scene_targets, Record, LINEAR_OUTPUT};
use crate::textures::{number_of, TextureResource};

/// Particles that are a mesh of a model
pub type ModelParticles = Particles<ModelShape>;

/// The mesh of a model
#[derive(Clone)]
pub struct ModelShape(Arc<MeshPart>);

impl ModelShape {
    /// `None` for a mesh without UVs, as those of a sky are, and for one without triangles
    pub fn new(part: Arc<MeshPart>) -> Option<Self> {
        let has_uvs = part.vertices.attributes.get(1).is_some_and(|uv| uv.format == VertexFormat::Sint16x2);
        (has_uvs && !part.indices.is_empty()).then_some(Self(part))
    }

    pub fn part(&self) -> &Arc<MeshPart> {
        &self.0
    }

    /// Nothing shows through the material of the mesh, so with [`ParticleBlend::Alpha`] it is drawn like one of the map
    fn is_opaque(&self, blend: ParticleBlend) -> bool {
        blend == ParticleBlend::Alpha && !self.0.is_transparent
    }
}

/// How all particles of a batch look
#[derive(Debug, Clone, PartialEq)]
pub struct ModelMaterial {
    pub blend: ParticleBlend,
    /// White without one, or while it isn't loaded
    pub albedo: Option<Handle<TextureResource>>,
    /// The texture has so many frames, in rows of `columns`
    pub columns: u32,
    pub frames: u32,
    /// What faces away from the eye is darker
    pub is_shaded: bool,
    pub brightness: f32,
}

impl Default for ModelMaterial {
    fn default() -> Self {
        Self { blend: ParticleBlend::Alpha, albedo: None, columns: 1, frames: 1, is_shaded: false, brightness: 1.0 }
    }
}

record! {
    /// As `fxModelMaterial` in `FxModel.wgsl`
    pub struct ModelRecord {
        pub(super) sheet: [u32; 4],
        tuning: Vector4,
    }
}

const IS_SHADED: u32 = 1;
const MULTIPLIES: u32 = 2;

impl ModelMaterial {
    pub(super) fn record(&self) -> ModelRecord {
        let shaded = if self.is_shaded { IS_SHADED } else { 0 };
        let multiplies = if self.blend == ParticleBlend::Multiply { MULTIPLIES } else { 0 };
        ModelRecord {
            sheet: [number_of(&self.albedo), self.columns.max(1), self.frames.max(1), shaded | multiplies],
            tuning: Vector4::new(self.brightness, 0.0, 0.0, 0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelParticle {
    /// Where the model is. The mesh has its own place in that.
    pub world: Matrix4x4,
    pub color: Vector4,
    pub uv_offset: Vector2,
    pub frame: f32,
}

impl ParticleShape for ModelShape {
    type Material = ModelMaterial;
    type Particle = ModelParticle;
    type Pipelines = ParticleBlend;
    const PARTICLE_SIZE: u64 = 96;
    const MATERIAL_SIZE: u64 = ModelRecord::SIZE;
    const FIRST_ROOM: usize = 16;

    fn geometry(&self) -> &GeometrySlot {
        &self.0.geometry
    }

    fn mesh(&self, instances: Instances) -> Option<MeshDraw> {
        let part = &self.0;
        MeshDraw::new(&part.geometry, part.vertices.stride, part.index_format, part.indices.clone(), instances)
    }

    fn textures(material: &ModelMaterial) -> [Option<Handle<TextureResource>>; 3] {
        [material.albedo.clone(), None, None]
    }

    fn record(material: &ModelMaterial) -> Vec<u8> {
        material.record().to_bytes()
    }

    fn write(&self, particle: &ModelParticle, number: u32, bytes: &mut Vec<u8>) {
        (self.0.local_transform * particle.world).write(bytes);
        particle.color.write(bytes);
        [particle.uv_offset.x, particle.uv_offset.y, particle.frame].write(bytes);
        number.write(bytes);
    }

    fn pipelines(&self, material: &ModelMaterial) -> ParticleBlend {
        material.blend
    }

    fn order(&self, material: &ModelMaterial) -> DrawOrder {
        if self.is_opaque(material.blend) {
            DrawOrder::Opaque
        } else {
            DrawOrder::Transparent
        }
    }

    fn describe(&self, blend: ParticleBlend, set: RenderSet, layouts: &[BindGroupLayout]) -> RenderPipelineDesc {
        let part = &self.0;
        let has_uv_scale = part.constants.iter().find(|(id, _)| *id == UV_SCALE_1024);
        let is_strip = part.topology == PrimitiveTopology::TriangleStrip;
        let strip_index_format: Option<IndexFormat> = is_strip.then_some(part.index_format);
        RenderPipelineDesc {
            shader: ShaderKey::new("FxModel"),
            vertex: "vs_main",
            fragment: Some("fs_main"),
            constants: Constants::new()
                .with(LINEAR_OUTPUT, set == RenderSet::Scene)
                .with(UV_SCALE_1024, has_uv_scale.map_or(0.0, |(_, value)| value)),
            layouts: layouts.to_vec(),
            vertices: Some(part.vertices.clone()),
            primitive: PrimitiveState {
                topology: part.topology,
                strip_index_format,
                cull_mode: part.cull,
                ..Default::default()
            },
            depth: Some(depth_state(self.is_opaque(blend))),
            targets: scene_targets(blend.state(), false),
        }
    }
}

/// The constant of the shaders of models that says how their UVs are stored
const UV_SCALE_1024: u16 = 51;
