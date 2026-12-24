//! The shaders of what isn't drawn with its own materials: collision, navmeshes, markers, grids, models without textures
//! and the outline of the selection. The files beside them are also for other shaders of the scene.
//!
//! | File | Draws | Vertices | Variants | Material |
//! |---|---|---|---|---|
//! | `Collision` | map collision | [`corner_vertices`] | [`SELECTED`], [`FOCUS`] | |
//! | `NavSolid` | navmeshes and navigation volumes | [`corner_vertices`] | [`SELECTED`], [`FOCUS`] | |
//! | `NavWire` | the lines of navmeshes, which can't be clicked | [`line_vertices`] | [`FOCUS`] | |
//! | `DebugWire` | markers, as lines or surfaces | any with a position first | | [`DebugMaterial`] |
//! | `ViewportGrid` | a grid, which can't be clicked | any with a position first | | [`DebugMaterial`] |
//! | `SimpleFlver` | models by their normals | a position, then the normal as `Sint8x4` | [`SELECTED`], [`FOCUS`], [`WIREFRAME`] | |
//!
//! Their entry points are `vs_main`, `fs_main` and, for those that can be clicked, `fs_pick`. `SimpleFlver` also has
//! `vs_outline` and `fs_outline`. For a pass that only takes the depth, such as shadows, leave out the fragment shader. All
//! give one colour, so their targets are [`scene_targets(blend, false)`](crate::scene_pipeline::scene_targets) with
//! [`LINEAR_OUTPUT`](crate::scene_pipeline::LINEAR_OUTPUT), or [`overlay_targets`](crate::scene_pipeline::overlay_targets).
//!
//! Outlines are the faces that point away: cull the front ones.

mod debug_material;

use wgpu::{vertex_attr_array, Features, VertexStepMode};

use crate::gpu_core::{Gpu, ShaderFile, VertexLayout};

pub use debug_material::DebugMaterial;

/// Defined for the look of what is selected. Of this and [`FOCUS`] only one can be.
pub const SELECTED: &str = "SELECTED";
/// Defined for what is in a map that is out of focus
pub const FOCUS: &str = "FOCUS";
/// Defined for the wireframe view. The card tells the shader where the edges of a triangle are, if it
/// [can](has_triangle_edges).
pub const WIREFRAME: &str = "WIREFRAME";
/// Defined with [`WIREFRAME`] for cards that can't. Then the mesh has to be one whose triangles share no vertices, and its
/// [first vertex](crate::gpu_core::GeometrySlot::base_vertex) a multiple of 3.
pub const WIREFRAME_CORNERS: &str = "WIREFRAME_CORNERS";

/// The constant of shaders that skin: whether the vertices of static meshes have a bone in the last number of their normal
pub const NORMAL_W_BONE: u16 = 50;

/// Whether the card tells shaders where the edges of a triangle are. If not, see [`WIREFRAME_CORNERS`]. The C# has a geometry
/// shader for that, which wgpu doesn't have.
pub fn has_triangle_edges(gpu: &Gpu) -> bool {
    gpu.has(Features::SHADER_BARYCENTRICS)
}

/// A vertex of collision or of a navmesh, 24 bytes: the position, the normal as signed bytes, the colour, and which corner of
/// its triangle it is: (1, 0), (0, 1) or (0, 0). The third number of the corner has the flags of navigation volumes.
pub fn corner_vertices() -> VertexLayout {
    let attributes = vertex_attr_array![0 => Float32x3, 1 => Sint8x4, 2 => Unorm8x4, 3 => Uint8x4];
    VertexLayout { stride: 24, step: VertexStepMode::Vertex, attributes: attributes.to_vec() }
}

/// A vertex of a line, 16 bytes: the position and the colour
pub fn line_vertices() -> VertexLayout {
    let attributes = vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
    VertexLayout { stride: 16, step: VertexStepMode::Vertex, attributes: attributes.to_vec() }
}

/// The shader files of this package, for [`SceneResources::new`](crate::scene_core::SceneResources::new). They need those of
/// [`scene_pipeline`](crate::scene_pipeline).
pub const SHADERS: &[ShaderFile] = &[
    ("SceneOutput.wgsl", include_str!("shaders/SceneOutput.wgsl")),
    ("Skinning.wgsl", include_str!("shaders/Skinning.wgsl")),
    ("Wireframe.wgsl", include_str!("shaders/Wireframe.wgsl")),
    ("TriangleEdges.wgsl", include_str!("shaders/TriangleEdges.wgsl")),
    ("DebugMaterial.wgsl", include_str!("shaders/DebugMaterial.wgsl")),
    ("Collision.wgsl", include_str!("shaders/Collision.wgsl")),
    ("NavSolid.wgsl", include_str!("shaders/NavSolid.wgsl")),
    ("NavWire.wgsl", include_str!("shaders/NavWire.wgsl")),
    ("DebugWire.wgsl", include_str!("shaders/DebugWire.wgsl")),
    ("SimpleFlver.wgsl", include_str!("shaders/SimpleFlver.wgsl")),
    ("ViewportGrid.wgsl", include_str!("shaders/ViewportGrid.wgsl")),
];
