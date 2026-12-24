//! Questions about a navmesh that every edit asks.

use sb_hkgeom::nav::{NavFace, NavMesh};
use sb_io::{Error, Result, Vector3};

/// The opposite face and edge of an edge that has none.
pub const NO_FACE: u32 = 0xFFFF_FFFF;

/// The indices in a navmesh come from its file, so everything that follows them can fail.
pub trait NavMeshExt {
    fn vertex(&self, index: i32) -> Result<Vector3>;

    /// The corners of a face, in order.
    fn face_corners(&self, face: usize) -> Result<Vec<Vector3>>;

    fn face_centre(&self, face: usize) -> Result<Vector3>;

    /// The face that an edge's `opposite_face` points at in its own navmesh: the low 22 bits are the face, the high 10 the
    /// section. `None` if it points nowhere, or at another section.
    fn opposite_face(&self, packed: u32) -> Option<usize>;
}

impl NavMeshExt for NavMesh {
    fn vertex(&self, index: i32) -> Result<Vector3> {
        let vertex = usize::try_from(index).ok().and_then(|i| self.vertices.get(i));
        let vertex = vertex.ok_or_else(|| Error::invalid_data(format!("The navmesh has no vertex {index}.")))?;
        Ok(Vector3::new(vertex.x, vertex.y, vertex.z))
    }

    fn face_corners(&self, face: usize) -> Result<Vec<Vector3>> {
        let face =
            self.faces.get(face).ok_or_else(|| Error::invalid_data(format!("The navmesh has no face {face}.")))?;
        if face.num_edges < 0 {
            return Err(Error::invalid_data(format!("A face of the navmesh has {} edges.", face.num_edges)));
        }
        edges_of(face).map(|k| self.vertex(edge(self, k)?.a)).collect()
    }

    fn face_centre(&self, face: usize) -> Result<Vector3> {
        let corners = self.face_corners(face)?;
        let sum = corners.iter().fold(Vector3::ZERO, |sum, &corner| sum + corner);
        Ok(if corners.is_empty() { sum } else { sum / corners.len() as f32 })
    }

    fn opposite_face(&self, packed: u32) -> Option<usize> {
        if packed == NO_FACE {
            return None;
        }
        let (section, face) = (packed >> 22, (packed & 0x3F_FFFF) as usize);
        (matches!(section, 0 | 0x3FF) && face < self.faces.len()).then_some(face)
    }
}

/// The edges of a face.
pub(crate) fn edges_of(face: &NavFace) -> std::ops::Range<i32> {
    range(face.start_edge_index, face.num_edges)
}

/// The user edges of a face.
pub(crate) fn user_edges_of(face: &NavFace) -> std::ops::Range<i32> {
    range(face.start_user_edge_index, face.num_user_edges)
}

/// A range past the last index is empty.
fn range(start: i32, count: i16) -> std::ops::Range<i32> {
    start..start.wrapping_add(i32::from(count))
}

pub(crate) fn edge(mesh: &NavMesh, index: i32) -> Result<&sb_hkgeom::nav::NavEdge> {
    let edge = usize::try_from(index).ok().and_then(|i| mesh.edges.get(i));
    edge.ok_or_else(|| Error::invalid_data(format!("The navmesh has no edge {index}.")))
}
