//! Preserve the Havok class set and metadata of a game-specific template, replacing just its navigation data.

use crate::nav_model::{edit::reload, tree, NavigationMap, NavmeshFile};
use crate::nav_rules::cost_graph;
use sb_havok::HavokDocument;
use sb_hkgeom::nav::{self, NavMesh};
use sb_io::Result;

pub fn find_template(map: &NavigationMap) -> Option<&HavokDocument> {
    template_file(map).map(|f| f.document.as_ref())
}

pub(super) fn template_file(map: &NavigationMap) -> Option<&NavmeshFile> {
    map.files.values().find(|f| f.face_count() > 0 && (f.has_mediator || cost_graph::graph_of(&f.document).is_some()))
}

/// None when the template has no mesh or lacks both a face tree and a supported cost graph.
pub fn build_file(template: &HavokDocument, generated: &NavMesh) -> Result<Option<HavokDocument>> {
    let mut copy = reload(template)?;
    let Some(id) = tree::meshes(&copy.objects).next() else { return Ok(None) };
    let mediator = nav::query_mediators(&copy.objects).first().copied();
    let trees = tree::trees_of(&copy, id)?;
    let graph = cost_graph::graph_of(&copy);
    if trees.is_empty() && graph.is_none() {
        return Ok(None);
    }
    let root = tree::root_container(&copy);
    let objects = &mut copy.objects;
    let original = NavMesh::read(objects, id)?;
    let mut mesh = generated.clone();
    mesh.flags = original.flags;
    mesh.user_data = original.user_data;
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
            object == Some(id)
                || object == mediator
                || object == graph
                || (!trees.is_empty()
                    && object.and_then(|v| objects.get(v)).is_some_and(|v| v.ty().is_a("hkcdStaticAabbTree")))
        })?;
    }
    reload(&copy).map(Some)
}
