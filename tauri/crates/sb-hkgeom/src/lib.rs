//! The geometry in Havok files, for every SDK alike: what collision shapes look like as triangles, and navigation
//! meshes as plain structs to edit and write back.
//!
//! - [`shapes`] reads a shape object into a [`Shape`](shapes::Shape), whatever SDK it is from.
//! - [`collision`] finds the bodies of a file and turns their shapes into triangles.
//! - [`hull`] makes the convex hull of points.
//! - [`builders`] makes collision shapes.
//! - [`nav`] reads and writes navigation meshes, their face trees, clearance caches, user edges and cost graphs.
//! - [`nav_volume`] reads the volumes that AC6 can be flown through.
//!
//! ```
//! use sb_havok::{profile, HavokDocument};
//!
//! fn triangle_count(data: &[u8]) -> sb_io::Result<usize> {
//!     let document = HavokDocument::read(data, &profile::ER, None)?;
//!     let collision = sb_hkgeom::collision::submeshes(&document.objects);
//!     Ok(collision.meshes.iter().map(|mesh| mesh.len() / 3).sum())
//! }
//! ```

pub mod builders;
pub mod collision;
pub mod hull;
pub mod nav;
pub mod nav_volume;
pub mod shapes;

use sb_havok::{ObjectGraph, ObjectId, Record};
use sb_io::{Error, Result};

/// The object an id refers to, or an error if there is none.
fn object(graph: &ObjectGraph, id: ObjectId) -> Result<&Record> {
    graph.get(id).ok_or_else(|| Error::invalid_operation(format!("The file has no object {}.", id.0)))
}

/// The most points made of a file, far more than files have. A small file could ask for any number, by using a shape or
/// a list over and over, and fill the memory.
const POINT_LIMIT: usize = if cfg!(test) { 300 } else { 3 << 24 };

fn within(count: usize, limit: usize) -> Result<()> {
    if count > limit {
        return Err(Error::invalid_data("The file has too many shapes or triangles."));
    }
    Ok(())
}

fn object_mut(graph: &mut ObjectGraph, id: ObjectId) -> Result<&mut Record> {
    graph.get_mut(id).ok_or_else(|| Error::invalid_operation(format!("The file has no object {}.", id.0)))
}

#[cfg(test)]
mod tests {
    use sb_havok::{profile, ObjectGraph, Record, Value};
    use sb_io::{Matrix4x4, Vector4};

    use crate::collision::{append_triangles, graph_segments, nav_mesh_triangles, submeshes};
    use crate::nav::{DirectedGraph, GraphEdge, GraphNode, NavEdge, NavFace, NavMesh};
    use crate::shapes::Shape;

    /// Shapes and lists that are used so often that the triangles are over the limit, which is low in tests.
    #[test]
    fn too_many_triangles_are_an_error() {
        let mut graph = ObjectGraph::new(profile::DS2S.registry());
        let storage = graph.create("hkpStorageExtendedMeshShapeMeshSubpartStorage").unwrap();
        *graph[storage].list_mut("vertices").unwrap() = vec![Vector4::ONE];
        *graph[storage].list_mut("indices16").unwrap() = vec![0u16; 4 * 40];
        let mesh = graph.create("hkpStorageExtendedMeshShape").unwrap();
        let list = graph.create("hkpListShape").unwrap();
        let mut child = graph.new_record("hkpListShapeChildInfo").unwrap();
        child.set("shape", mesh).unwrap();

        let mut place = |storages: usize, children: usize| {
            *graph[mesh].list_mut::<Value>("meshstorage").unwrap() = vec![storage.into(); storages];
            *graph[list].list_mut::<Record>("childInfo").unwrap() = vec![child.clone(); children];
            let placed = append_triangles(&graph, list, &Matrix4x4::IDENTITY, &mut Vec::new());
            (Shape::read(&graph, mesh).is_ok(), submeshes(&graph).errors.len(), placed.is_ok())
        };
        assert_eq!(place(2, 1), (true, 0, true));
        assert_eq!(place(2, 2), (true, 0, false));
        assert_eq!(place(3, 1), (false, 1, false));

        let (vertices, edges) = (vec![Vector4::ONE], vec![NavEdge::default(); 42]);
        let mut mesh = NavMesh { vertices, edges, ..NavMesh::default() };
        mesh.faces = vec![NavFace { num_edges: 42, ..NavFace::default() }; 2];
        assert_eq!(nav_mesh_triangles(&mesh).unwrap().len(), 240);
        mesh.faces.resize(9, mesh.faces[0].clone());
        assert!(nav_mesh_triangles(&mesh).is_err());

        let (positions, edges) = (vec![Vector4::ONE], vec![GraphEdge::default(); 40]);
        let mut costs = DirectedGraph { positions, edges, ..DirectedGraph::default() };
        costs.nodes = vec![GraphNode { start_edge_index: 0, num_edges: 40 }];
        assert_eq!(graph_segments(&costs).unwrap().len(), 80);
        costs.nodes.resize(9, costs.nodes[0].clone());
        costs.positions = vec![Vector4::ONE; 9];
        assert!(graph_segments(&costs).is_err());
    }
}
