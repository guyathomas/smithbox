//! DeS and DS1R navigation edits on adjoining rooms, compared with the linked Navigation tool.
mod common;

use std::collections::HashMap;

use common::*;
use sb_containers::binder::Bnd3;
use sb_io::{Matrix4x4, SoulsFile, Vector3};
use sb_nav::{Mcg, Mcp, Nvm};
use sb_navmesh::nav_model::overlay::OverlayLayers;
use sb_navmesh::nav_nvm::*;
use serde_json::{json, Value};

fn cases() -> Vec<(bool, Value)> {
    let cases: Vec<Value> = serde_json::from_str(&text("nav_nvm/edits.json")).unwrap();
    cases.into_iter().map(|c| (c["big"].as_bool().unwrap(), c)).collect()
}

fn edited(mesh: &Nvm) -> Nvm {
    let vertices: Vec<_> = mesh
        .vertices
        .iter()
        .enumerate()
        .map(|(i, &v)| v + Vector3::new((i % 3) as f32 * 0.37, i as f32 * 0.05, -1.75))
        .collect();
    with_vertices(mesh, &vertices).unwrap()
}

#[test]
fn quadtree_and_files_are_byte_identical() {
    for (big, c) in cases() {
        let expected = std::fs::read(path(if big { "nav_nvm/DES.nvm" } else { "nav_nvm/DS1R.nvm" })).unwrap();
        let mesh = legacy_mesh(big, 0.5);
        let original = Nvm::from_bytes(&expected).unwrap();
        assert_eq!(mesh.vertices, original.vertices);
        assert_eq!(mesh.triangles, original.triangles);
        assert_eq!(boxes::leaves(&mesh.root_box).len(), 64);
        for (i, (a, b)) in boxes::leaves(&mesh.root_box).into_iter().zip(boxes::leaves(&original.root_box)).enumerate()
        {
            assert_eq!(a, b, "leaf {i}");
        }
        assert_eq!(mesh.to_bytes().unwrap(), expected);
        let map = legacy_map(big);
        let mesh = map.nvm(0).unwrap();
        assert_eq!(c["marked"], hash_file(mesh));
        assert_eq!(c["other"], hash_file(map.nvm(1).unwrap()));
        assert_eq!(c["graph"], hash_file(map.mcg.as_ref().unwrap()));
        assert_eq!(c["rooms"], hash_file(map.mcp.as_ref().unwrap()));
        assert_eq!(c["Edited"], hash_file(&edited(mesh)));
        assert_eq!(c["entity"], hash_file(&with_entity(mesh, Some(0), 100, None).unwrap()));
        assert_eq!(mark_gates(&map, 0, 0.02).unwrap().1, 0);
        let (model, file) = new_names(&map, &["n9999B3".to_owned()]).unwrap();
        assert_eq!(c["Model"], model);
        assert_eq!(c["FileName"], file);
    }
}

#[test]
fn stale_entity_or_room_commands_cannot_produce_a_write() {
    let map = legacy_map(false);
    let nvm = map.nvm(0).unwrap();
    let stale = Some(nvm.entities.len());
    assert!(with_entity(nvm, stale, 92, Some(&[0])).is_err());
    assert!(with_entity(nvm, stale, 92, None).is_err());
    assert!(with_entity(nvm, None, 92, None).is_err());
    assert!(with_entity(nvm, Some(0), 92, Some(&[-1])).is_err());
    assert!(with_entity(nvm, None, 92, Some(&[nvm.triangles.len() as i32])).is_err());
    assert!(with_room_removed(&map, map.rooms.len()).is_err());
    assert_eq!(map, legacy_map(false));
}

#[test]
fn shared_gate_nodes_follow_their_placed_triangles_and_reindex_together() {
    for (big, c) in cases() {
        let map = legacy_map(big);
        let mesh = map.nvm(0).unwrap();
        let edited = edited(mesh);
        let mcg = map.mcg.as_ref().unwrap();
        let mcp = map.mcp.as_ref().unwrap();
        let (moved, count) = with_nodes_following(&map, mcg, &HashMap::from([(0, &edited)])).unwrap();
        assert_eq!(c["movedNodes"], count);
        assert_eq!(c["Moved"], hash_file(&moved));
        let ratio = with_node_position(mcg, 0, Vector3::new(1., 2., 3.)).unwrap();
        assert_eq!(c["Ratio"], hash_file(&ratio));
        assert_eq!(c["Adjusted"], hash_file(&with_room_boxes(&map, mcp, [(0, mesh, &edited)])));
        let pair = |mcp: Option<Mcp>, mcg: Option<Mcg>| json!([hash_file(&mcp.unwrap()), hash_file(&mcg.unwrap())]);
        let (a, b, added) = with_room_linked(&map, 0, 1.75).unwrap();
        assert_eq!(c["Added"], added);
        assert_eq!(c["Linked"], pair(a, b));
        let (a, b) = with_room_added(&map, &edited, &Matrix4x4::from_translation(Vector3::new(1., 2., 3.)));
        assert_eq!(c["Inserted"], pair(a, b));
        let (a, b) = with_room_removed(&map, 0).unwrap();
        assert_eq!(c["Removed"], pair(a, b));
        assert_eq!(c["withoutNode"], hash_file(&without_node(mcg, 0).unwrap()));
        assert_eq!(c["restored"], hash_file(&with_edge_gates_found(&map, &ratio, 0).unwrap()));
        assert_eq!(c["withCost"], hash_file(&with_edge_cost(mcg, 0, 7.25).unwrap()));
        assert_eq!(c["deleted"], hash_file(&without_edge(mcg, 1).unwrap()));
        assert!(with_edge(&map, mcg, 0, 117, 0, 1.).is_err());
        assert!(with_node_position(mcg, 2, Vector3::splat(f32::INFINITY)).is_err());
    }
}

#[test]
fn overlay_picking_and_live_brush_match_every_batch() {
    for (big, c) in cases() {
        let map = legacy_map(big);
        let edited = edited(map.nvm(0).unwrap());
        let selected = overlay::Selection { entity: Some((0, 0)), node: Some(1), edge: Some(2) };
        let vertices = |i| (i == 0).then_some(edited.vertices.as_slice());
        let shown = overlay::build(&map, OverlayLayers::ALL, Some(&vertices), None, selected);
        assert_eq!(c["overlay"], batches(&shown));
        let limited = overlay::build(&map, OverlayLayers::ALL, None, Some(&|i| i == 1), Default::default());
        assert_eq!(c["limited"], batches(&limited));
        let origin = Vector3::new(3.15, 10., 1.5);
        let hit = overlay::pick(&map, origin, -Vector3::UNIT_Y, None, None).unwrap();
        assert_eq!(c["Triangle"], hit.face);
        assert_eq!(c["Hit"], points([hit.point]));
        assert_eq!(c["highlight"], batches(&overlay::highlight(&map, hit, None)));
        let pick = |z| overlay::pick_node(&map, Vector3::new(6.56, 9., z), -Vector3::UNIT_Y, 0.1);
        assert_eq!(c["node"], pick(2.24).map_or(-1, |i| i as i32));
        assert_eq!(pick(1.12), Some(1));
    }
}

#[test]
fn validator_finds_damaged_topology_entities_boxes_and_graph() {
    for (big, c) in cases() {
        let mut map = legacy_map(big);
        assert_eq!(c["issues"], issues(&validate(&map)));
        let mesh = &mut map.files[0];
        mesh.triangles[2].edge_index1 = 1000;
        mesh.triangles[3].edge_index2 = 29;
        mesh.entities[0].triangle_indices.push(-1);
        mesh.vertices[4] += Vector3::new(5., 8., 7.);
        map.files[1].triangles[14].vertex_index1 = -331;
        let mcp = map.mcp.as_mut().unwrap();
        mcp.rooms[0].connected_room_indices = vec![1, 99];
        mcp.rooms[0].bounding_box_min += Vector3::ONE;
        let mcg = map.mcg.as_mut().unwrap();
        mcg.edges[1].unk_indices_b.push(-2);
        mcg.edges[0].node_index_a = 12;
        mcg.edges[2].mcp_room_index = 35;
        mcg.nodes[3].position += Vector3::new(50., 3., 8.);
        let problems = validate(&map);
        assert_eq!(c["damaged"], issues(&problems), "{problems:?}");
        assert!(with_node_position(map.mcg.as_ref().unwrap(), 1, Vector3::ZERO).is_err());
    }
}

#[test]
fn binder_changes_only_nvm_entries_even_when_another_file_has_the_same_stem() {
    let map = legacy_map(false);
    let mut binder = Bnd3::default();
    let names: Vec<_> = map.files.keys().take(1).cloned().collect();
    binder.files.push(sb_containers::BinderFile::new(
        Default::default(),
        0,
        Some(format!("{}.aux", names[0])),
        vec![1, 2],
    ));
    update_binder(&mut binder, &map, &[], &names, &[]).unwrap();
    assert_eq!(binder.files.len(), 2);
    update_binder(&mut binder, &map, &names, &[], &[]).unwrap();
    update_binder(&mut binder, &map, &[], &[], &names).unwrap();
    assert_eq!(binder.files.len(), 1);
    assert_eq!(binder.files[0].bytes, [1, 2]);
}

#[test]
fn binder_update_and_vfs_read_preserve_unedited_payloads() {
    let map = legacy_map(false);
    let mut binder = Bnd3::default();
    let names: Vec<_> = map.files.keys().cloned().collect();
    update_binder(&mut binder, &map, &[], &names, &[]).unwrap();
    assert_eq!(binder.files.len(), 2);
    let files = HashMap::from([
        (Profile::Ds1.binder_path(&map.map_id), binder.to_bytes().unwrap()),
        (Profile::Ds1.msb_path(&map.map_id), vec![5]),
        (map.profile.mcg_path(&map.map_id), map.mcg.as_ref().unwrap().to_bytes().unwrap()),
        (map.profile.mcp_path(&map.map_id), map.mcp.as_ref().unwrap().to_bytes().unwrap()),
    ]);
    let loaded = read(
        &map.map_id,
        map.profile,
        &Default::default(),
        |file| Ok(files.get(file).cloned()),
        |bytes| {
            assert_eq!(bytes, [5]);
            Ok(map.rooms.iter().map(|r| r.part.clone()).collect())
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(loaded, map);
    binder.files[1].bytes = vec![0x55; 100];
    update_binder(&mut binder, &map, &names[..1], &[], &[]).unwrap();
    assert_eq!(binder.files[1].bytes, vec![0x55; 100]);
    update_binder(&mut binder, &map, &[], &[], &names[..1]).unwrap();
    assert_eq!(binder.files[0].id, 0);
    assert_eq!(binder.files[0].bytes, vec![0x55; 100]);
    assert!(read(&map.map_id, map.profile, &Default::default(), |_| Ok(None), |_| unreachable!()).unwrap().is_none());
}
