//! Models: [`flver0`] for games before Dark Souls and [`flver2`] since, and what the two share.

mod dummy;
pub mod edge_geom;
pub mod flver0;
pub mod flver2;
mod layout;
mod node;
mod vertex;

pub use dummy::Dummy;
pub use layout::{BufferLayout, LayoutMember, LayoutSemantic, LayoutType};
pub use node::{compute_bone_world_matrix, Matrix4x4, Node};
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
