//! Putting a generated navmesh into a Havok file.

use std::sync::Arc;

use sb_havok::HavokDocument;
use sb_hkgeom::nav::{self, NavMesh};
use sb_io::Result;

use crate::nav_model::edit::{cost_graphs, reload};
use crate::nav_model::{tree, NavigationMap};
use crate::nav_rules::cost_graph;

/// A copy of a file of the map with a generated navmesh in place of its own. Its face trees and its cost graph are made anew,
/// and its user edge setups go. `None` if the file has neither trees nor a graph.
pub fn build(template: &HavokDocument, generated: &NavMesh) -> Result<Option<HavokDocument>> {
    let mut copy = reload(template)?;
    let Some(id) = tree::meshes(&copy.objects).next() else { return Ok(None) };
    let trees = tree::trees_of(&copy, id)?;
    let mediator = nav::query_mediators(&copy.objects).first().copied();
    let graph = cost_graphs(&copy).first().copied();
    if trees.is_empty() && graph.is_none() {
        return Ok(None);
    }
    let root = tree::root_container(&copy);
    let objects = &mut copy.objects;

    let old = NavMesh::read(objects, id)?;
    let mut mesh = NavMesh { flags: old.flags, user_data: old.user_data, ..generated.clone() };
    nav::clear_streaming_sets(objects, id)?;
    nav::drop_clearance_seeding(objects, id)?;
    if let Some(mediator) = mediator {
        nav::set_mediator_nav_mesh(objects, mediator, Some(id))?;
    }
    if !trees.is_empty() {
        let built = tree::build(&mesh)?;
        for &tree in &trees {
            built.write(objects, tree)?;
        }
    }
    if let Some(graph) = graph {
        cost_graph::rebuild(&mut mesh, cost_graph::CLUSTER_FACES)?.write(objects, graph)?;
    }
    mesh.write(objects, id)?;
    if let Some(root) = root {
        nav::keep_only_variants(objects, root, |objects, object| {
            let is_tree = || {
                let object = object.and_then(|object| objects.get(object));
                object.is_some_and(|object| &*object.ty().name == "hkcdStaticAabbTree")
            };
            object == Some(id) || object == mediator || object == graph || (!trees.is_empty() && is_tree())
        })?;
    }
    reload(&copy).map(Some)
}

/// A file of the map that generated navmeshes can be put into: one with faces and a face tree or a cost graph.
pub fn find_template(map: &NavigationMap) -> Result<Option<Arc<HavokDocument>>> {
    for file in map.files.values().filter(|file| file.face_count() > 0) {
        let document = &file.document;
        let objects = &document.objects;
        let mut fits = !nav::query_mediators(objects).is_empty() || !cost_graphs(document).is_empty();
        for mesh in tree::meshes(objects) {
            fits =
                fits || nav::cached_face_tree(objects, mesh)?.is_some() || !tree::trees_of(document, mesh)?.is_empty();
        }
        if fits {
            return Ok(Some(document.clone()));
        }
    }
    Ok(None)
}
