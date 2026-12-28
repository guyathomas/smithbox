//! A navmesh file that is being edited: a copy of its document, with the parts that an edit changes.

use sb_havok::{HavokDocument, ObjectId};
use sb_hkgeom::nav::{self, ClearanceCache, DirectedGraph, NavMesh};
use sb_io::Result;

use crate::nav_model::edit::{cost_graphs, reload};
use crate::nav_model::tree;

pub(crate) struct OpenMesh {
    document: HavokDocument,
    id: ObjectId,
    pub mesh: NavMesh,
    /// The clearance caches of the mesh. Not every file has some
    pub caches: Vec<ClearanceCache>,
    /// The cost graph, in the files of Bloodborne, Dark Souls III and Sekiro
    pub graph: Option<DirectedGraph>,
}

impl OpenMesh {
    /// `None` for a file without a navmesh.
    pub fn new(document: &HavokDocument) -> Result<Option<Self>> {
        let document = reload(document)?;
        let objects = &document.objects;
        let Some(id) = tree::meshes(objects).next() else { return Ok(None) };
        let caches = nav::clearance_caches(objects, id)?;
        let caches = caches.into_iter().map(|cache| ClearanceCache::read(objects, cache)).collect::<Result<_>>()?;
        let graph = cost_graphs(&document).first().map(|&graph| DirectedGraph::read(objects, graph)).transpose()?;
        Ok(Some(Self { mesh: NavMesh::read(objects, id)?, caches, graph, id, document }))
    }

    /// Whether every cache has an entry for each edge, vertex and face.
    pub fn has_whole_caches(&self) -> bool {
        self.caches.iter().all(|cache| {
            cache.mcp_data.len() == self.mesh.edges.len()
                && cache.vertex_clearances.len() == self.mesh.vertices.len()
                && cache.face_offsets.len() == self.mesh.faces.len()
        })
    }

    /// The document with everything written back, and new face trees.
    pub fn finish(self) -> Result<HavokDocument> {
        let Self { mut document, id, mesh, caches, graph } = self;
        if !mesh.faces.is_empty() {
            let trees = tree::trees_of(&document, id)?;
            if !trees.is_empty() {
                let built = tree::build(&mesh)?;
                for tree in trees {
                    built.write(&mut document.objects, tree)?;
                }
            }
        }
        let cache_ids = nav::clearance_caches(&document.objects, id)?;
        for (cache, id) in caches.iter().zip(cache_ids) {
            cache.write(&mut document.objects, id)?;
        }
        let graph_id = cost_graphs(&document).first().copied();
        if let (Some(graph), Some(id)) = (graph, graph_id) {
            graph.write(&mut document.objects, id)?;
        }
        mesh.write(&mut document.objects, id)?;
        Ok(document)
    }
}
