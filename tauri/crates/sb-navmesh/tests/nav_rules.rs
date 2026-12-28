//! Cross-check topology, cache edits, gate diagnostics, AC6 envelopes and saved bytes against the linked C# tools.
mod common;

use std::collections::HashSet;

use common::*;
use sb_havok::HavokDocument;
use sb_hkgeom::nav::DirectedGraph;
use sb_io::{Matrix4x4, Vector3};
use sb_navmesh::nav_model::{edit, tree};
use sb_navmesh::nav_rules::user_edges::{self, MeshState, UserLink};
use sb_navmesh::nav_rules::{self, clearance, cost_graph, vertex, volume, NavBlocker};
use serde_json::{json, Value};

fn expected() -> Value {
    serde_json::from_str(&text("nav_rules/rules.json")).unwrap()
}

#[test]
fn validation_and_inheritance_match_the_map_editor() {
    for item in expected()["Worlds"].as_array().unwrap() {
        let name = item["Name"].as_str().unwrap();
        let mut map = world(name);
        let original = nav_rules::validate(&map, |_| None).unwrap();
        assert_eq!(item["Issues"], issues(&original), "{name}: {original:#?}");
        let list = &mut map.nva.navmeshes.as_mut().unwrap().entries;
        list[0].face_count += 7;
        list[0].face_data_index = -14;
        list[0].unk4c |= 1;
        list[1].name_id = list[0].name_id;
        map.files[item["File"].as_str().unwrap()].binder_id = Some(57);
        if let Some(g) = list[0].gate_nodes.first_mut() {
            g.connected_navmesh_index = -3
        }
        if let Some(c) = map.nva.connectors.as_mut().and_then(|s| s.entries.first_mut()) {
            c.target_name_id = -235;
            if let Some(x) = c.nav_mesh_connections.first_mut() {
                x.face_index = -16
            }
        }
        let mut result = nav_rules::validate(&map, |_| None).unwrap();
        assert_eq!(item["Edited"], issues(&result), "{name}: {result:#?}");
        nav_rules::mark_inherited(&mut result, &original);
        assert!(result.iter().all(|issue| issue.is_inherited == original.iter().any(|other| other.is_same(issue))));
    }
}

#[test]
fn moving_vertices_and_reclustering_matches_saved_havok_files() {
    for item in expected()["Worlds"].as_array().unwrap() {
        let name = item["Name"].as_str().unwrap();
        let map = world(name);
        let file = &map.files[item["File"].as_str().unwrap()];
        let mesh = file.mesh.as_ref().unwrap();
        let mut edit = vertex::VertexEdit::new(mesh, Matrix4x4::from_translation(Vector3::new(8., 4., -2.))).unwrap();
        let weights = edit.falloff(edit.world_vertex(0).unwrap(), 1.5, 4.);
        edit.move_world(&weights, Vector3::new(1.25, 2., -0.125)).unwrap();
        edit.offset_world(&[(2, Vector3::new(1., 0., 0.)), (0, Vector3::new(0., 0.5, 1.))]).unwrap();
        assert_eq!(item["MovedCount"], edit.moved_count(), "{name}");
        assert_eq!(item["Vertices"], points(edit.vertices().iter().copied()), "{name}");
        let (moved, _) = vertex::build(&file.document, edit.vertices()).unwrap().unwrap();
        assert_eq!(item["Moved"], document_hash(&moved), "{name}");
        edit.reset();
        assert_eq!(edit.moved_count(), 0);
        assert_eq!(mesh, &edit.preview(mesh).unwrap());
        let mut copy = edit::reload(&file.document).unwrap();
        if let Some(graph) = cost_graph::graph_of(&copy) {
            let mesh_id = tree::meshes(&copy.objects).next().unwrap();
            let mut mesh = mesh.clone();
            let new = cost_graph::rebuild(&mut mesh, 3).unwrap();
            assert_eq!(cost_graph::check(&new, &mesh).unwrap(), None);
            new.write(&mut copy.objects, graph).unwrap();
            mesh.write(&mut copy.objects, mesh_id).unwrap();
            assert_eq!(item["Graph"], document_hash(&copy), "{name}");
            let graph = DirectedGraph::read(&copy.objects, graph).unwrap();
            assert!(cost_graph::node_faces(&graph, &mesh, None).unwrap().iter().all(Option::is_some));
        } else {
            assert!(item["Graph"].is_null())
        }
    }
}

fn cached() -> HavokDocument {
    HavokDocument::read(&std::fs::read(path("nav_rules/cached.hkx")).unwrap(), havok_profile("ER"), None).unwrap()
}

#[test]
fn clearance_follows_only_the_moved_area() {
    let document = cached();
    let state = MeshState::read(&document).unwrap();
    let mut vertices: Vec<_> = state.mesh.vertices.iter().map(|v| v.xyz()).collect();
    vertices[0] += Vector3::new(1.75, 1., -0.25);
    vertices[3] += Vector3::new(0., 0.5, 1.);
    let (after, result) = vertex::build(&document, &vertices).unwrap().unwrap();
    let item = &expected()["Worlds"][0]["Cache"];
    assert_eq!(
        item["Summary"],
        json!({"Caches":result.caches,"Vertices":result.vertices,"Edges":result.edges,"Pairs":result.pairs,"Skipped":result.skipped})
    );
    assert_eq!(item["Hash"], document_hash(&after));
    let mut bad = state.caches.clone();
    bad[0].mcp_data.pop();
    bad[1].face_offsets.pop();
    bad[2].clearance_ceiling = 0.;
    let old = bad.clone();
    let result = clearance::recalculate(&state.mesh, &mut bad, &vertices, &HashSet::from([0, 3])).unwrap();
    assert_eq!(result.skipped, 3);
    assert_eq!(old, bad);
}

fn links() -> Vec<UserLink> {
    [1, 3, 2, 0, 3, 2]
        .into_iter()
        .zip([3, 1, 1, 1, 0, 3])
        .enumerate()
        .map(|(i, (a, b))| UserLink {
            from_face: a,
            from_point: Vector3::new(a as f32, i as f32, 3.),
            to_face: b,
            to_point: Vector3::new(b as f32, 0., i as f32),
            bidirectional: i % 2 == 0,
            edge_data: 2 + i as i32,
            clearance: 121 + i as u8,
        })
        .collect()
}

fn link_steps(document: &HavokDocument, item: &Value, name: &str) {
    let mut copy = edit::reload(document).unwrap();
    let mut state = MeshState::read(&copy).unwrap();
    let original = state.clone();
    let links = links();
    let mut step = 0;
    let mut compare = |state: &MeshState| {
        state.write(&mut copy).unwrap();
        assert_eq!(item["Steps"][step]["Hash"], document_hash(&copy), "{name}, step {step}");
        assert_eq!(json!(user_edges::check(state)), item["Steps"][step]["Problem"]);
        assert_eq!(item["Steps"][step]["Mismatched"], state.mismatched_blocks().unwrap());
        step += 1;
    };
    for link in &links {
        let result = user_edges::add(&mut state, link).unwrap();
        assert_eq!(result.edges.len(), 2);
        compare(&state);
    }
    for i in 0..links.len() {
        let k = state.mesh.edges.len() - 1 - i % 2;
        let result = user_edges::remove(&mut state, k).unwrap();
        assert_eq!(result.edge_map(k as i32), -1);
        compare(&state);
    }
    let mut state = original.clone();
    let result = user_edges::add_all(&mut state, &links);
    if item["Batch"].is_null() {
        assert!(result.is_err());
        assert_eq!(state, original);
    } else {
        assert_eq!(result.unwrap().len(), 2 * links.len());
        state.write(&mut copy).unwrap();
        assert_eq!(item["Batch"], document_hash(&copy), "{name}, batch");
    }
}

#[test]
fn one_way_and_paired_links_repack_edges_and_caches() {
    for item in expected()["Worlds"].as_array().unwrap() {
        let name = item["Name"].as_str().unwrap();
        let map = world(name);
        let file = &map.files[item["File"].as_str().unwrap()];
        link_steps(&file.document, &item["Links"], name);
        if !item["Cache"].is_null() {
            link_steps(&cached(), &item["Cache"]["Links"], "cached")
        }
    }
}

#[test]
fn malformed_links_are_refused_before_any_edits() {
    let mut state = MeshState::read(&cached()).unwrap();
    let mut link = links()[0];
    let old = state.clone();
    link.to_face = link.from_face;
    assert!(user_edges::add(&mut state, &link).is_err());
    assert!(user_edges::remove(&mut state, 0).is_err());
    assert_eq!(old, state);
    state.caches[0].face_offsets[1] = u32::MAX;
    let old = state.clone();
    assert!(user_edges::add(&mut state, &links()[0]).is_err());
    assert_eq!(old, state);
}

#[test]
fn ac6_flight_shell_and_blocker_clipping() {
    let mut cells = Vec::new();
    for x in 0..13 {
        for z in 0..11 {
            if (x + z) % 7 != 0 {
                cells.push(volume::Cell { min: [x, (x * z) % 4, z], max: [x + 1, 8 - (x + z) % 4, z + 1] });
            }
        }
    }
    let v = volume::Volume {
        resolution: [13, 8, 11],
        scale: Vector3::new(1.5, 2., 3.),
        offset: Vector3::new(-17., 1., 7.),
        cells,
    };
    let reference = expected();
    for (i, n) in [1, 2, 5, 7, 13, 128].into_iter().enumerate() {
        assert_eq!(reference["Volumes"][i], points(v.envelope(n).unwrap().into_iter().flatten()));
    }
    let p = Vector3::new;
    let blocker =
        NavBlocker { origin: p(0., 2., 0.), axes: [p(3., 0., 1.), p(0., -2., 0.), p(-1., 0., 3.)] }.widened(0.25, 1.);
    assert_eq!(reference["Blockers"]["Corners"], points(blocker.corners()));
    assert_eq!(reference["Blockers"]["Triangles"], points(blocker.triangles()));
    let pieces = blocker.outside(&[p(-4., 1., -4.), p(-4., 1., 5.), p(5., 1., 5.), p(5., 1., -4.)]);
    assert_eq!(reference["Blockers"]["Outside"], json!(pieces.into_iter().map(points).collect::<Vec<_>>()));
}

#[test]
fn brush_uses_world_units_and_picks_the_edited_triangle() {
    let p = Vector3::new;
    let world = Matrix4x4::from_scale(p(3., 1., 0.5));
    let mut edit =
        vertex::VertexEdit::triangles(&[p(0., 0., 0.), p(1., 0., 0.), p(0., 0., 1.)], [[0, 1, 2], [4, 5, 6]], world)
            .unwrap();
    let weights = edit.falloff(Vector3::ZERO, 0.5, 0.);
    assert_eq!(weights, vec![(0, 1.), (2, 1.)]);
    edit.move_world(&weights, p(0., 3., 0.)).unwrap();
    let hit = edit.ray_cast(p(1., 8., 0.1), p(0., -2., 0.)).unwrap();
    assert_eq!(hit.distance, 6.);
    assert_eq!(edit.nearest_corner(0, hit.point), Some(0));
    assert!(!edit.set_world(Matrix4x4::from_scale(Vector3::ZERO)));
    assert_eq!(edit.world(), world);
    let before = edit.vertices().to_vec();
    assert!(edit.move_world(&[(0, 1.), (9, 1.)], p(2., 2., 2.)).is_err());
    assert_eq!(before, edit.vertices());
}

#[test]
fn invalid_placements_and_non_finite_brush_moves_leave_no_partial_edits() {
    let state = MeshState::read(&cached()).unwrap();
    let mut edit = vertex::VertexEdit::new(&state.mesh, Matrix4x4::IDENTITY).unwrap();
    for scale in [0., f32::INFINITY, f32::NAN] {
        let world = Matrix4x4::from_scale(Vector3::new(1., scale, 1.));
        assert!(!edit.set_world(world));
        assert!(vertex::VertexEdit::new(&state.mesh, world).is_err());
        assert!(vertex::VertexEdit::triangles(&[Vector3::ZERO], [], world).is_err());
    }
    assert_eq!(edit.world(), Matrix4x4::IDENTITY);
    assert!(edit.move_world(&[(0, 1.), (1, f32::NAN)], Vector3::ONE).is_err());
    let huge = Vector3::splat(f32::MAX);
    assert!(edit.offset_world(&[(0, Vector3::ONE), (1, huge), (1, huge)]).is_err());
    assert_eq!(edit.revision(), 0);
    assert_eq!(edit.vertices(), edit.original());
    assert!(!edit.is_edited());
    let axes = [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y];
    let widened = NavBlocker { origin: Vector3::ZERO, axes }.widened(1., 4.);
    assert_eq!(widened.axes, [Vector3::ZERO, Vector3::UNIT_X * 3., Vector3::UNIT_Y * 5.]);
    assert_eq!(widened.origin, Vector3::new(-1., -4., 0.));
}
