//! Makes one mesh of the triangles of models.

use std::collections::HashMap;

use sb_io::{Matrix4x4, Vector3};

/// Vertices whose positions round to the same multiples of this are one.
const GRID: f32 = 0.001;

/// Triangles of one or more models, with their vertices joined where they meet. [`simplify`](crate::simplify) only
/// works on such a mesh.
#[derive(Debug, Clone, Default)]
pub struct WeldedMesh {
    pub vertices: Vec<Vector3>,
    pub triangles: Vec<[i32; 3]>,
    /// The collision material of each triangle.
    pub materials: Vec<u32>,
    index_of: HashMap<[i32; 3], i32>,
}

impl WeldedMesh {
    /// Adds triangles of three corners each with a material, placed by a matrix if there is one. A matrix that mirrors
    /// turns them inside out, so their winding is reversed. Triangles that become a line or a point are left out.
    pub fn add(&mut self, corners: &[Vector3], placement: Option<&Matrix4x4>, material: u32) {
        let is_mirrored = placement.is_some_and(|matrix| matrix.determinant() < 0.0);
        for triangle in corners.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|v| self.vertex(placement.map_or(v, |matrix| v.transform(matrix))));
            if a == b || b == c || c == a {
                continue;
            }
            self.triangles.push(if is_mirrored { [a, c, b] } else { [a, b, c] });
            self.materials.push(material);
        }
    }

    fn vertex(&mut self, position: Vector3) -> i32 {
        let key = [position.x, position.y, position.z].map(|value| (value / GRID).round_ties_even() as i32);
        *self.index_of.entry(key).or_insert_with(|| {
            self.vertices.push(position);
            self.vertices.len() as i32 - 1
        })
    }
}
