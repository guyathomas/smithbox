use std::ops::Range;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_io::Matrix4x4;
use sb_resources::material_definitions::Blending;
use sb_viewport::BoundingBox;
use wgpu::{BlendComponent, BlendFactor, BlendOperation, BlendState, Face, IndexFormat, PrimitiveTopology};

use super::copies::Copy;
use crate::basic_shaders::NORMAL_W_BONE;
use crate::flver_materials::{FlverShader, LoadedMaterial};
use crate::flver_model::ModelResource;
use crate::gpu_core::{BufferSlot, Constants, GeometrySlot, ShaderKey, VertexLayout};

/// A mesh that can be drawn, and how. It doesn't change, and all objects that show it share it.
pub struct MeshPart {
    /// Its place in what it comes from
    pub number: usize,
    pub kind: PartKind,
    pub geometry: Arc<GeometrySlot>,
    pub vertices: VertexLayout,
    pub topology: PrimitiveTopology,
    pub index_format: IndexFormat,
    /// None for what is there but isn't drawn
    pub indices: Range<u32>,
    /// Before `local_transform`
    pub bounds: BoundingBox,
    pub local_transform: Matrix4x4,
    /// For shaders that skin
    pub bones: Option<Arc<BufferSlot>>,
    pub material: Option<Arc<LoadedMaterial>>,

    pub shader: ShaderKey,
    pub constants: Constants,
    /// `None` covers what is behind
    pub blend: Option<BlendState>,
    /// Something shows through, so it is drawn after what is opaque
    pub is_transparent: bool,
    pub depth_write: bool,
    /// Whether [`MeshOptions::see_through_collision`](super::MeshOptions::see_through_collision) is about it
    pub is_collision_like: bool,
    /// Which faces aren't drawn. The front is counterclockwise.
    pub cull: Option<Face>,
    /// It lies on another surface
    pub is_decal: bool,
    /// Whether the shader has the variant [`SELECTED`](crate::basic_shaders::SELECTED)
    pub has_selected_look: bool,
    /// Whether the shader has `fs_pick`. A click goes through others.
    pub can_be_clicked: bool,
    pub outline: Outline,

    pub(super) copy: Mutex<Copy>,
}

/// What else is drawn of a mesh besides its picture
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    /// Drawn by `FlverShader`: it casts shadows, has a prepass, and gives all targets of the scene
    Model {
        /// Whether pixels are left out for their opacity
        has_opacity_limit: bool,
    },
    /// A model without textures, by `SimpleFlver`
    PlainModel,
    /// It casts no shadow, but things can be put on it
    Collision,
    Other,
}

/// How something is drawn that is selected, if there are outlines
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outline {
    /// As always
    None,
    /// The faces that point away, a little larger
    BackFaces,
    /// All faces in the colour of the outline, and not the mesh itself
    Replaces,
}

impl MeshPart {
    /// Triangles without a material, for a mesh that a `shader` of [`basic_shaders`](crate::basic_shaders) draws
    pub fn new(
        shader: ShaderKey,
        geometry: Arc<GeometrySlot>,
        vertices: VertexLayout,
        index_format: IndexFormat,
        bounds: BoundingBox,
    ) -> Self {
        let count = (geometry.index_size() / index_format.byte_size() as u64) as u32;
        Self {
            number: 0,
            kind: PartKind::Other,
            geometry,
            vertices,
            topology: PrimitiveTopology::TriangleList,
            index_format,
            indices: 0..count,
            bounds,
            local_transform: Matrix4x4::IDENTITY,
            bones: None,
            material: None,
            shader,
            constants: Constants::new(),
            blend: None,
            is_transparent: false,
            depth_write: true,
            is_collision_like: false,
            cull: None,
            is_decal: false,
            has_selected_look: true,
            can_be_clicked: true,
            outline: Outline::BackFaces,
            copy: Mutex::default(),
        }
    }

    /// The meshes of a model that have triangles
    pub(crate) fn of_model(model: &ModelResource) -> Vec<Arc<Self>> {
        (0..model.meshes.len()).filter_map(|number| Self::of_mesh(model, number)).map(Arc::new).collect()
    }

    fn of_mesh(model: &ModelResource, number: usize) -> Option<Self> {
        let mesh = &model.meshes[number];
        let faces = mesh.face_sets.first()?;
        let loaded = model.materials.get(mesh.material)?;
        let material = loaded.material();
        // A model that is being edited shows all of its meshes
        let is_drawn = !material.has_only_placeholders || model.data.is_some();
        let culls =
            faces.culls_backfaces && !material.definition.as_ref().is_some_and(|definition| definition.cull_none);
        let kind = match material.shader {
            FlverShader::Simple => PartKind::PlainModel,
            _ => PartKind::Model { has_opacity_limit: material.diffuse[3] > 0.0 },
        };
        let bounds = mesh.bounds;
        Some(Self {
            number,
            kind,
            topology: match faces.is_triangle_strip {
                true => PrimitiveTopology::TriangleStrip,
                false => PrimitiveTopology::TriangleList,
            },
            indices: faces.first_index..faces.first_index + if is_drawn { faces.index_count } else { 0 },
            local_transform: mesh.local_transform,
            bones: model.nodes.clone(),
            material: Some(loaded.clone()),
            constants: material.constants.clone().with(NORMAL_W_BONE, mesh.has_node_in_normal),
            blend: blend_of(material.blending),
            is_transparent: material.blending != Blending::Opaque,
            depth_write: material.depth_write,
            cull: culls.then_some(Face::Back),
            is_decal: material.is_decal,
            ..Self::new(material.shader.key(), mesh.geometry.clone(), mesh.format.layout(), mesh.index_format, bounds)
        })
    }

    /// As it stands in its model
    pub fn local_bounds(&self) -> BoundingBox {
        self.bounds.transform(&self.local_transform)
    }

    pub fn is_model(&self) -> bool {
        matches!(self.kind, PartKind::Model { .. })
    }

    /// The place of its vertices, counted in vertices
    pub(super) fn first_vertex(&self) -> u32 {
        self.geometry.base_vertex(self.vertices.stride) as u32
    }
}

/// By its opacity, both the colour and the opacity itself
pub(crate) const ALPHA_BLEND: BlendState =
    blend(BlendFactor::SrcAlpha, BlendFactor::OneMinusSrcAlpha, BlendOperation::Add);

/// The opacity is blended as the colour is, as in the C#
const fn blend(src_factor: BlendFactor, dst_factor: BlendFactor, operation: BlendOperation) -> BlendState {
    let both = BlendComponent { src_factor, dst_factor, operation };
    BlendState { color: both, alpha: both }
}

fn blend_of(blending: Blending) -> Option<BlendState> {
    // The opacity of the target stays
    let kept =
        BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::One, operation: BlendOperation::Add };
    match blending {
        Blending::Opaque => None,
        Blending::Alpha => Some(ALPHA_BLEND),
        Blending::Add => Some(blend(BlendFactor::SrcAlpha, BlendFactor::One, BlendOperation::Add)),
        Blending::Subtract => {
            let subtract = blend(BlendFactor::SrcAlpha, BlendFactor::One, BlendOperation::ReverseSubtract);
            Some(BlendState { alpha: kept, ..subtract })
        }
        Blending::Multiply => {
            Some(BlendState { alpha: kept, ..blend(BlendFactor::Dst, BlendFactor::Zero, BlendOperation::Add) })
        }
    }
}
