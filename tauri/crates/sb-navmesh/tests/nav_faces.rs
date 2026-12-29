//! Insertion in front of user edges and removal of their owning face, compared with C# for each Havok version.
mod common;
use common::*;
use sb_havok::HavokDocument;
use sb_io::Vector3;
use sb_navmesh::nav_faces::{add, add_nvm, remove, remove_nvm, Change, Corner::*};
use sb_navmesh::nav_model::{edit, EditError, EditResult};
use sb_navmesh::nav_rules::user_edges::{self, MeshState, UserLink};
use serde_json::{json, Value};

fn expected() -> Value {
    serde_json::from_str(&text("nav_nvm/faces.json")).unwrap()
}

fn describe(result: EditResult<(String, Option<String>, Change)>, faces: usize, edges: usize) -> Value {
    let (hash, graph, c) = match result {
        Ok(value) => value,
        Err(EditError::Refused(label)) => return json!(label),
        Err(other) => panic!("{other:?}"),
    };
    let indices = |count: usize, map: &dyn Fn(i32) -> i32| {
        let bytes: Vec<_> = (-1..count as i32 + 3).map(map).flat_map(i32::to_le_bytes).collect();
        Hash::of(&bytes)
    };
    let clearance = c.clearance;
    json!({
        "Face":c.face, "Joined":c.joined, "NewVertices":c.new_vertices, "DataFrom":c.data_from.map_or(-1,|v|v as i32),
        "GraphRebuilt":c.graph_rebuilt, "Clearance": { "Caches":clearance.caches, "Vertices":clearance.vertices, "Edges":clearance.edges, "Pairs":clearance.pairs, "Skipped":clearance.skipped },
        "FirstEdge":c.first_edge.map_or(-1,|v|v as i32), "LinksRemoved":c.links_removed(),
        "VerticesRemoved":c.vertices_removed, "Opened":c.opened, "Hash":hash, "Mcg":graph,
        "Edges":indices(edges,&|i| c.edge_map(i)), "Faces":indices(faces,&|i| c.face_map(i))
    })
}

#[test]
fn legacy_faces_preserve_gates_entities_neighbours_and_room_graph() {
    for item in expected()["Nvm"].as_array().unwrap() {
        let map = legacy_map(item["Big"].as_bool().unwrap());
        let mesh = map.nvm(0).unwrap();
        let corners = [Existing(0), Existing(1), New(Vector3::new(1., 0., -4.))];
        let (after, change) = add_nvm(mesh, corners).unwrap();
        let count = mesh.triangles.len();
        assert_eq!(item["Joined"], describe(Ok((hash_file(&after), None, change)), count, 0));
        let taken = add_nvm(&after, corners).map(|(n, c)| (hash_file(&n), None, c));
        assert_eq!(item["Taken"], describe(taken, count, 0));
        for (i, t) in [0, 1, 3, 5, 32, 33, 38, 39].into_iter().enumerate() {
            let removed = remove_nvm(&map, 0, t).map(|(n, mcg, c)| (hash_file(&n), mcg.as_ref().map(hash_file), c));
            assert_eq!(item["Removed"][i], describe(removed, count, 0), "triangle {t}");
        }
    }
}

fn with_links(name: &str, file: &str) -> HavokDocument {
    let mut document = if file == "cached" {
        HavokDocument::read(&std::fs::read(path("nav_rules/cached.hkx")).unwrap(), havok_profile("ER"), None).unwrap()
    } else {
        edit::reload(&world(name).files[file].document).unwrap()
    };
    let mut state = MeshState::read(&document).unwrap();
    for to in [0, 2, 3] {
        let link = UserLink {
            from_face: 1,
            from_point: Vector3::new(1., 2., 3.),
            to_face: to,
            to_point: Vector3::new(3., 2., to as f32),
            bidirectional: to != 2,
            edge_data: 2,
            clearance: 103,
        };
        user_edges::add(&mut state, &link).unwrap();
    }
    state.write(&mut document).unwrap();
    document
}

#[test]
fn havok_edges_caches_trees_and_clusters_survive_face_edits() {
    for item in expected()["Cases"].as_array().unwrap() {
        let name = item["Name"].as_str().unwrap();
        let file = item["File"].as_str().unwrap();
        let document = with_links(name, file);
        assert_eq!(item["Initial"], document_hash(&document), "{name} {file}");
        let state = MeshState::read(&document).unwrap();
        let count = state.mesh.faces.len();
        let check = |result: EditResult<(HavokDocument, Change)>| {
            describe(
                result.map(|(doc, c)| {
                    let after = MeshState::read(&doc).unwrap();
                    assert_eq!(after.mismatched_blocks().unwrap(), 0);
                    (document_hash(&doc), None, c)
                }),
                count,
                state.mesh.edges.len(),
            )
        };
        let corners = [
            Existing(item["A"].as_u64().unwrap() as usize),
            Existing(item["B"].as_u64().unwrap() as usize),
            New(point(&item["Next"])),
        ];
        assert_eq!(item["Joined"], check(add(&document, corners, |_| false)), "join {name} {file}");
        assert_eq!(item["Connected"], check(add(&document, corners, |_| true)), "connected {name} {file}");
        let detached =
            [New(Vector3::new(31., 4., 17.)), New(Vector3::new(32., 5., 18.)), New(Vector3::new(34., 3., 16.))];
        assert_eq!(item["Detached"], check(add(&document, detached, |_| false)), "detached {name} {file}");
        for (i, f) in [0, 1, count / 2, count - 1].into_iter().enumerate() {
            assert_eq!(item["Removed"][i], check(remove(&document, f)), "remove {name} {file} face {f}");
        }
        assert_eq!(item["Initial"], document_hash(&document), "{name} {file} mutated");
    }
}

#[test]
fn degenerate_triangles_and_corrupt_cache_arrays_are_rejected() {
    let mut doc = with_links("er", "cached");
    let bad = [Existing(0), Existing(0), New(Vector3::ONE)];
    assert!(matches!(add(&doc, bad, |_| false), Err(EditError::Refused("MAP_Navigation_Face_Error_Degenerate"))));
    let mut state = MeshState::read(&doc).unwrap();
    state.caches[0].mcp_data.pop();
    state.write(&mut doc).unwrap();
    let before = document_hash(&doc);
    assert!(matches!(remove(&doc, 0), Err(EditError::Refused("MAP_Navigation_Face_Error_Cache"))));
    assert_eq!(document_hash(&doc), before);
}
