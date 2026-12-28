//! The triangles and boxes of an NVM. A number that leads out of the file makes the answer `None`.

use sb_io::{Matrix4x4, Vector3};
use sb_nav::nvm::{triangle_flags, Triangle};
use sb_nav::Nvm;

use crate::nav_rules::moving::placed_bounds;

/// The numbers of a triangle's vertices.
pub fn vertices_of(t: &Triangle) -> [i32; 3] {
    [t.vertex_index1, t.vertex_index2, t.vertex_index3]
}

/// The triangles across its edges, below 0 where there is none.
pub fn neighbours_of(t: &Triangle) -> [i32; 3] {
    [t.edge_index1, t.edge_index2, t.edge_index3]
}

pub(crate) fn neighbours_mut(t: &mut Triangle) -> [&mut i32; 3] {
    [&mut t.edge_index1, &mut t.edge_index2, &mut t.edge_index3]
}

/// The ends of its edges, in the order of its neighbours.
pub fn edges_of(t: &Triangle) -> [[i32; 2]; 3] {
    let [a, b, c] = vertices_of(t);
    [[a, b], [b, c], [a, c]]
}

/// The corners of a triangle, among an NVM's vertices or other places for them.
pub fn corners(t: &Triangle, vertices: &[Vector3]) -> Option<[Vector3; 3]> {
    let [a, b, c] = vertices_of(t).map(|v| vertices.get(usize::try_from(v).ok()?).copied());
    Some([a?, b?, c?])
}

pub fn centre(t: &Triangle, vertices: &[Vector3]) -> Option<Vector3> {
    let [a, b, c] = corners(t, vertices)?;
    Some((a + b + c) / 3.0)
}

pub fn is_gate(t: &Triangle) -> bool {
    t.flags & triangle_flags::GATE != 0
}

/// A triangle by its number.
pub(crate) fn triangle(nvm: &Nvm, index: i32) -> Option<&Triangle> {
    nvm.triangles.get(usize::try_from(index).ok()?)
}

/// The box around the vertices, with some space.
pub fn root_box(vertices: &[Vector3], padding: f32) -> (Vector3, Vector3) {
    let Some(&first) = vertices.first() else { return (Vector3::ZERO, Vector3::ZERO) };
    let (low, high) = vertices.iter().fold((first, first), |(low, high), &v| (low.min(v), high.max(v)));
    (low - Vector3::splat(padding), high + Vector3::splat(padding))
}

/// How much space a file's box has around its vertices. The games have half a metre or none.
pub fn root_padding(nvm: &Nvm) -> f32 {
    let Some(low) = nvm.vertices.iter().copied().reduce(Vector3::min) else { return 0.5 };
    if low.x - nvm.root_box.min_value_corner.x > 0.25 {
        0.5
    } else {
        0.0
    }
}

/// The bounds of an NVM's box where its part is.
pub fn placed_box(nvm: &Nvm, world: &Matrix4x4) -> (Vector3, Vector3) {
    placed_bounds((nvm.root_box.min_value_corner, nvm.root_box.max_value_corner), world)
}

/// The box that a room of the MCP has: that of its NVM, with some space below and above.
pub fn room_box(nvm: &Nvm, world: &Matrix4x4, below: f32, above: f32) -> (Vector3, Vector3) {
    let (low, high) = placed_box(nvm, world);
    (low - Vector3::new(0.0, below, 0.0), high + Vector3::new(0.0, above, 0.0))
}
