//! The vertices and triangles of models, as the shaders read them.
//!
//! There are two ways in, and both end in a [`ModelGeometry`]:
//!
//! - [`ModelFile`] makes it from the bytes of a file, without making the lists of a `Flver2` on the way. It is what maps load
//!   with. The games it is for are those with `has_optimized_flver_load` in
//!   [`RenderProfile`](crate::scene_pipeline::RenderProfile).
//! - [`from_flver2`] and [`from_flver0`] make it from a model that was read already, such as one that is being edited.
//!
//! What a mesh needs depends on its material, so the materials come first: they say with [`MeshNeeds`] how their vertices have to
//! be. A mesh then goes to the graphics card with [`GeometryPool::add`](crate::gpu_core::GeometryPool::add).
//!
//! The two ways differ a little, as they do in the C# program. See `docs/formats/renderer-flver-geometry.md`.

mod format;
mod from_file;
mod from_model;
mod indices;
mod vertex;

pub use format::VertexFormat;
pub use from_file::ModelFile;
pub use from_model::{fading_materials, from_flver0, from_flver2};

use indices::Detail;
use sb_assets::flver::{compute_bone_world_matrix, LayoutMember, LayoutSemantic, LayoutType, Node};
use sb_io::{Error, Matrix4x4, Result, Vector3};
use sb_viewport::BoundingBox;
use vertex::PackedVertex;

/// How the material of a mesh needs its vertices
#[derive(Debug, Clone, PartialEq)]
pub struct MeshNeeds {
    /// [`Sky`](VertexFormat::Sky), [`Standard`](VertexFormat::Standard), [`Uv2`](VertexFormat::Uv2),
    /// [`Uv3`](VertexFormat::Uv3) or [`Deform`](VertexFormat::Deform)
    pub format: VertexFormat,
    /// Of how many UV sets the last goes into the second slot, if the mesh has that many: 2, or 3 for some fur
    pub max_uv_sets: usize,
    /// The UV set for the third slot. A mesh with fewer has its last one there.
    pub third_uv: usize,
    /// The UV set whose U is the vertex alpha. Only for [`VertexFormat::Uv3`].
    pub fade_uv: Option<usize>,
    /// The TEXCOORDs that hold blend weights, which go where TEXCOORD1 and TEXCOORD2 are otherwise. 0 for none. Only for
    /// [`VertexFormat::Deform`].
    pub blend_tex_coords: [i32; 2],
    /// Whether [`VertexFormat::Standard`] gets the vertex color, or white if there is none. The other formats always get it.
    pub reads_vertex_color: bool,
    /// Whether the highest of TEXCOORD1 to 3 says which column of a cutscene's vertex animation a vertex is. Only for
    /// [`VertexFormat::Deform`].
    pub has_animation_column: bool,
    /// Whether TEXCOORD4 says how far a vertex of an energy effect swells. It takes the place of the second UV set. Only for
    /// [`VertexFormat::Deform`].
    pub is_laser: bool,
    /// How far the shader may move a vertex, which the bounds leave room for
    pub reach: f32,
}

impl Default for MeshNeeds {
    fn default() -> Self {
        Self {
            format: VertexFormat::Standard,
            max_uv_sets: 2,
            third_uv: 0,
            fade_uv: None,
            blend_tex_coords: [1, 0],
            reads_vertex_color: false,
            has_animation_column: false,
            is_laser: false,
            reach: 0.0,
        }
    }
}

/// What the game and the settings say about models
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GeometryOptions {
    /// `has_speed_tree_vertices` in [`RenderProfile`](crate::scene_pipeline::RenderProfile)
    pub has_speed_tree_vertices: bool,
    /// Whether to take the face sets for lower detail and motion blur too: `Viewport_Enable_LOD_Facesets`
    pub all_face_sets: bool,
}

/// The meshes of a model, in its order
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelGeometry {
    pub meshes: Vec<MeshGeometry>,
    pub bounds: BoundingBox,
    /// The transform from each node's space to the model's, for the meshes with
    /// [`has_node_in_normal`](MeshGeometry::has_node_in_normal)
    pub nodes: Vec<Matrix4x4>,
    /// The triangles of full detail
    pub triangle_count: u32,
    /// Their area
    pub surface_area: f32,
    /// How many triangles and strip indices were left out because they named vertices that their mesh doesn't have. The file is
    /// damaged if there are any.
    pub bad_triangles: usize,
}

impl ModelGeometry {
    fn new(nodes: Vec<Matrix4x4>) -> Self {
        Self { nodes, ..Self::default() }
    }

    fn add(&mut self, mesh: MeshGeometry, detail: Detail) {
        self.bounds = if self.meshes.is_empty() { mesh.bounds } else { self.bounds.combine(mesh.bounds) };
        self.meshes.push(mesh);
        self.triangle_count += detail.triangle_count;
        self.surface_area += detail.surface_area;
        self.bad_triangles += detail.bad_triangles;
    }
}

/// One mesh
#[derive(Debug, Clone, PartialEq)]
pub struct MeshGeometry {
    pub format: VertexFormat,
    /// Vertices of [`VertexFormat::size`] bytes
    pub vertices: Vec<u8>,
    pub index_format: wgpu::IndexFormat,
    /// The indices of all face sets. A strip starts again after the highest number.
    pub indices: Vec<u8>,
    pub face_sets: Vec<FaceRange>,
    /// Where the vertices are, with room for how the shader moves them. Before [`local_transform`](Self::local_transform).
    pub bounds: BoundingBox,
    /// From the space of the node of a mesh that isn't skinned to the model's
    pub local_transform: Matrix4x4,
    /// Whether the fourth number of the normals is the node each vertex belongs to
    pub has_node_in_normal: bool,
    /// Whether the mesh isn't skinned
    pub is_static: bool,
}

impl MeshGeometry {
    pub fn vertex_count(&self) -> usize {
        self.vertices.len() / self.format.size()
    }
}

/// Some of the indices of a mesh, which are drawn together
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceRange {
    pub first_index: u32,
    pub index_count: u32,
    pub is_triangle_strip: bool,
    pub culls_backfaces: bool,
    /// 0 for full detail, up to 3
    pub lod: u8,
    pub is_motion_blur: bool,
}

/// What the whole numbers in the UVs of a FLVER2 of this version are divided by. The packed UVs keep this scale, as it holds all
/// of their range: 1024 reaches to 32, and 2048 to 16. The shaders have to know which it is.
pub fn uv_scale(version: i32) -> f32 {
    if version >= 0x2000E {
        2048.0
    } else {
        1024.0
    }
}

/// The scale of the packed UVs of a FLVER0
pub const FLVER0_UV_SCALE: f32 = 2048.0;

fn node_transforms(nodes: &[Node]) -> Vec<Matrix4x4> {
    // The parents of a damaged model can form a loop
    (0..nodes.len()).map(|i| compute_bone_world_matrix(nodes, i).unwrap_or(Matrix4x4::IDENTITY)).collect()
}

fn needs_of(needs: &[MeshNeeds], material: i32) -> Result<&MeshNeeds> {
    let found = usize::try_from(material).ok().and_then(|i| needs.get(i));
    found.ok_or_else(|| Error::invalid_data(format!("A mesh has material {material} of {}", needs.len())))
}

/// How many UV sets a member holds
fn uv_sets(member: &LayoutMember) -> usize {
    match member.r#type {
        LayoutType::Float4 | LayoutType::UByte4Norm | LayoutType::Short4 | LayoutType::Half4 => 2,
        _ => 1,
    }
}

fn is_byte_tex_coord(member: &LayoutMember) -> bool {
    member.semantic == LayoutSemantic::UV && member.r#type == LayoutType::UByte4Norm
}

/// Whether the member can say which column of a cutscene's vertex animation a vertex is
fn can_be_animation_column(member: &LayoutMember) -> bool {
    is_byte_tex_coord(member) && (1..=3).contains(&member.index)
}

fn is_tex_coord4(member: &LayoutMember) -> bool {
    is_byte_tex_coord(member) && member.index == 4
}

/// Which of the three TEXCOORDs of [`VertexFormat::Deform`] a member holds, from 0. Its place in the layout says nothing.
fn tex_coord_slot(member: &LayoutMember, [first, second]: [i32; 2]) -> Option<usize> {
    if member.semantic != LayoutSemantic::UV {
        return None;
    }
    let index = member.index;
    if member.r#type == LayoutType::UByte4Norm && [first, second] != [1, 0] {
        if second != 0 && index == second {
            return Some(1);
        }
        if index == first {
            return Some(0);
        }
        // What the blend weights are in the place of
        if (index == 1 && first != 1) || (index == 2 && second != 0) {
            return None;
        }
    }
    match (member.r#type, index) {
        (LayoutType::UByte4Norm, 1..=3) => Some(index as usize - 1),
        // Meshes of lower detail have the pivot of TEXCOORD3 one earlier, and no TEXCOORD3
        (LayoutType::Half4, 2 | 3) => Some(2),
        _ => None,
    }
}

/// What the vertices and indices of a mesh are put together with
struct Parts<'a> {
    needs: &'a MeshNeeds,
    vertices: Vec<PackedVertex>,
    indices: indices::IndexList,
    is_static: bool,
    has_node_in_normal: bool,
    /// The node of a mesh that isn't skinned
    node: i32,
}

impl Parts<'_> {
    fn build(mut self, nodes: &[Matrix4x4]) -> (MeshGeometry, Detail) {
        let format = self.needs.format;
        let mut positions: Vec<Vector3> = self.vertices.iter().map(|v| v.position).collect();
        // The shader moves these vertices by their nodes. The plants of AEG099_720 are stored at about 80 times their size, under
        // nodes that scale them down.
        if self.is_static && self.has_node_in_normal && nodes.iter().any(|node| *node != Matrix4x4::IDENTITY) {
            for (position, vertex) in positions.iter_mut().zip(&self.vertices) {
                if let Some(node) = nodes.get(usize::from(vertex.normal[3] as u8)) {
                    *position = position.transform(node);
                }
            }
        }

        let bad_triangles = self.indices.repair(positions.len());
        let detail = Detail { bad_triangles, ..self.indices.detail(&positions) };

        let room = Vector3::splat(self.needs.reach);
        let bounds = BoundingBox::from_points(positions).unwrap_or_default();
        let mut vertices = Vec::with_capacity(self.vertices.len() * format.size());
        for vertex in &self.vertices {
            vertex.write(format, &mut vertices);
        }

        let node = usize::try_from(self.node).ok().and_then(|node| nodes.get(node));
        let local_transform = match node {
            Some(node) if self.is_static && !self.has_node_in_normal => *node,
            _ => Matrix4x4::IDENTITY,
        };
        let (index_format, indices, face_sets) = self.indices.finish();
        let mesh = MeshGeometry {
            format,
            vertices,
            index_format,
            indices,
            face_sets,
            bounds: BoundingBox::new(bounds.min - room, bounds.max + room),
            local_transform,
            has_node_in_normal: self.has_node_in_normal,
            is_static: self.is_static,
        };
        (mesh, detail)
    }
}
