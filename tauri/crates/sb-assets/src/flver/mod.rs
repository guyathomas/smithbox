//! Models: [`flver0`] for games before Dark Souls and [`flver2`] since, and what the two share.

mod dummy;
pub mod edge_geom;
mod fields;
pub mod flver0;
pub mod flver2;
mod layout;
mod node;
mod vertex;

pub use dummy::Dummy;
pub use layout::{BufferLayout, LayoutMember, LayoutSemantic, LayoutType};
pub use node::{compute_bone_world_matrix, Matrix4x4, Node};
use sb_io::{Error, Reader, Result};
pub use vertex::{Vertex, VertexColor, WriteQueue};

/// What FLVER0 and FLVER2 have in common.
pub trait Flver {
    /// Joints available for vertices and dummy points to be attached to.
    fn nodes(&self) -> &[Node];

    /// Dummy points used to determine hitboxes, particle effects, etc.
    fn dummies(&self) -> &[Dummy];

    fn materials(&self) -> Vec<&dyn FlverMaterial>;

    fn meshes(&self) -> Vec<&dyn FlverMesh>;

    fn is_speedtree(&self) -> bool;
}

/// Determines rendering properties of a mesh.
pub trait FlverMaterial {
    fn name(&self) -> &str;

    /// The MTD (or, since Elden Ring, matxml) file that configures the shader.
    fn mtd(&self) -> &str;

    fn textures(&self) -> Vec<FlverTexture<'_>>;
}

/// A single texture map used by a material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlverTexture<'a> {
    /// Matches a parameter of the material file. Missing in the oldest models.
    pub param_name: Option<&'a str>,
    /// Only the file name without its extension is used.
    pub path: &'a str,
}

/// A segment of model geometry.
pub trait FlverMesh {
    /// Whether the mesh is already in bind pose, among other things (probably).
    fn dynamic(&self) -> u8;
    fn material_index(&self) -> i32;
    fn node_index(&self) -> i32;
    fn vertices(&self) -> &[Vertex];
}

/// Fails if so many vertices don't fit between the start of their data and the end of the file. A damaged count would
/// otherwise take up all memory.
fn check_vertices_fit(br: &Reader, vertex_count: i32, start: i64, vertex_size: i32) -> Result<()> {
    if vertex_size <= 0 {
        return check_vertex_memory(br, vertex_count, 0);
    }
    if i64::from(vertex_count) * i64::from(vertex_size) > (br.length() - start).max(0) {
        return Err(too_many_vertices(vertex_count));
    }
    Ok(())
}

/// The same for vertices whose size isn't known: there can be as many as other data tells of, or as take no more memory
/// than the file.
fn check_vertex_memory(br: &Reader, vertex_count: i32, known_count: i64) -> Result<()> {
    let known_count = known_count.min(br.length());
    if i64::from(vertex_count) > known_count.max(br.length() / size_of::<Vertex>() as i64) {
        return Err(too_many_vertices(vertex_count));
    }
    Ok(())
}

fn too_many_vertices(vertex_count: i32) -> Error {
    Error::invalid_data(format!("The file is too short for {vertex_count} vertices"))
}
