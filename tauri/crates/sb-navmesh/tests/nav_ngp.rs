//! Gate graph IDs, half-edges, split planes and overlay buffers compared with both versions of the DS2 tools.
mod common;
use common::*;
use sb_io::{Matrix4x4, SoulsFile, Vector3};
use sb_nav::ngp::{ids, Mesh, SplitNode};
use sb_nav::Ngp;
use sb_navmesh::nav_model::overlay::OverlayLayers;
use sb_navmesh::nav_ngp::{flags::ColorBy, *};
use serde_json::{json, Value};

fn tile(index: usize) -> Mesh {
    let mut polygons = Vec::new();
    let v = |x: usize, z: usize| {
        let x = (x + index % 3 * 4) as f32;
        let z = (z + index / 3 * 5) as f32;
        Vector3::new(x, x * 0.125 + z * 0.25, z)
    };
    for z in 0..5 {
        for x in 0..4 {
            if index == 1 && x == 0 && z == 2 {
                continue;
            }
            polygons.push(vec![v(x, z), v(x, z + 1), v(x + 1, z + 1), v(x + 1, z)]);
        }
    }
    from_polygons(&polygons, 3789 + 7300 * index as i32).unwrap()
}

fn map(game: &str) -> NgpMap {
    let version = profile(game).unwrap();
    let initial = Ngp { version, map_id: ids::map(18), meshes: (0..5).map(tile).collect(), ..Default::default() };
    let mut ngp = rebuild(&initial, &[0, 1, 2, 3, 4], false).unwrap();
    ngp.gates.last_mut().unwrap().position += Vector3::new(0.01, 0.01, -0.02);
    let parts = (0..5)
        .map(|i| Part {
            name: format!("mesh{i}"),
            model: format!("n{}_{i:02}05", if i == 0 { 17 } else { 12 }),
            object: None,
        })
        .collect();
    NgpMap {
        map_id: "m12_01_00_00".to_owned(),
        profile: version,
        ngp,
        parts,
        world: Matrix4x4::from_translation(Vector3::new(11., -3., 5.)),
    }
}

fn cases() -> Vec<(NgpMap, Value)> {
    let data: Vec<Value> = serde_json::from_str(&text("nav_ngp/edits.json")).unwrap();
    data.into_iter().map(|c| (map(c["Game"].as_str().unwrap()), c)).collect()
}

fn changed_vertices(ngp: &Ngp) -> Vec<Vector3> {
    ngp.meshes[1]
        .vertices
        .iter()
        .enumerate()
        .map(|(i, &p)| p + Vector3::new((i % 2) as f32 * 0.07, 0.21, (i % 3) as f32 * 0.25))
        .collect()
}

fn modified(ngp: &Ngp) -> Ngp {
    with_flags(ngp, [((0, 2), 0x27), ((1, 3), 0x47), ((2, 11), 0x877), ((4, 18), 0x512), ((usize::MAX, 7), 55)])
}

#[test]
fn rebuild_matches_each_byte_and_untouched_meshes_keep_their_topology() {
    for (map, c) in cases() {
        let game = c["Game"].as_str().unwrap();
        let expected = std::fs::read(path(&format!("nav_ngp/{game}.ngp"))).unwrap();
        let ngp = &map.ngp;
        let reference = Ngp::from_bytes(&expected).unwrap();
        assert_eq!(ngp.gates, reference.gates);
        assert_eq!(ngp.gate_links, reference.gate_links);
        assert_eq!(ngp.gate_edge_refs, reference.gate_edge_refs);
        for (mesh, other) in ngp.meshes.iter().zip(reference.meshes) {
            assert_eq!(mesh.edges, other.edges);
            assert_eq!(mesh.split_tree_root, other.split_tree_root);
            assert_eq!(*mesh, other);
        }
        assert_eq!(ngp.to_bytes().unwrap(), expected);
        let moved = with_vertices(ngp, [(1, changed_vertices(ngp).as_slice())]).unwrap();
        assert_eq!(c["Moved"], hash_file(&moved));
        assert_eq!(moved.meshes[1].edges, ngp.meshes[1].edges);
        assert_eq!(moved.meshes[2].split_tree_root, ngp.meshes[2].split_tree_root);
        let expanded = with_mesh_added(ngp, tile(5)).unwrap();
        assert_eq!(c["Added"], hash_file(&expanded));
        let new_mesh = sb_navmesh::nav_ngp::moved(&ngp.meshes[0], Vector3::new(8., 1., 0.));
        let replaced = with_mesh_replaced(ngp, 2, new_mesh).unwrap();
        assert_eq!(c["Replaced"], hash_file(&replaced));
        let removed = with_mesh_removed(ngp, 1).unwrap();
        assert_eq!(c["Removed"], hash_file(&removed));
        let rebuilt = rebuild(ngp, &[1, 3], false).unwrap();
        assert_eq!(c["Rebuilt"], hash_file(&rebuilt));
        let (model, part) = new_names(&map, &["n12_0500_0000".into()]).unwrap();
        assert_eq!(c["Model"], model);
        assert_eq!(c["Part"], part);
    }
}

#[test]
fn flag_and_gate_diagnostics_match_the_tool_in_order() {
    for (mut map, c) in cases() {
        assert_eq!(c["issues"], issues(&validate(&map)));
        map.ngp = modified(&map.ngp);
        assert_eq!(c["flags"], hash_file(&map.ngp));
        assert_eq!(c["warnings"], issues(&validate(&map)));
        let ngp = &mut map.ngp;
        ngp.map_id ^= 32;
        ngp.meshes[2].id ^= 512;
        ngp.meshes[0].faces[4].half_edge2 = 64537;
        ngp.meshes[0].faces[6].half_edge3 ^= 1;
        ngp.meshes[1].faces[10].v2 = -7;
        ngp.meshes[3].bounding_box_min -= Vector3::ONE;
        ngp.meshes[4].split_tree_root = SplitNode { face_indices: Some(vec![99, 15]), ..Default::default() };
        ngp.gates[0].id ^= 8;
        ngp.gates[1].mesh_a_id ^= 23;
        ngp.gate_links[0].target_gate = 90;
        *ngp.gate_edge_refs.last_mut().unwrap() = 0;
        let problems = validate(&map);
        assert_eq!(c["damaged"], issues(&problems), "{problems:?}");
    }
}

#[test]
fn live_overlay_gate_highlights_and_picking_follow_the_map_offset() {
    for (mut map, c) in cases() {
        let hit = overlay::pick(&map, Vector3::new(16.125, 25., 8.7), -Vector3::UNIT_Y, None, None).unwrap();
        assert_eq!(c["Hit"], points([hit.point]));
        assert_eq!(c["Mesh"], hit.entry);
        assert_eq!(c["Face"], hit.face);
        assert_eq!(c["Highlight"], batches(&overlay::highlight(&map, hit, None)));
        let origin = map.ngp.gates[0].position.transform(&map.world) + Vector3::new(0., 12., 0.);
        assert_eq!(c["gate"], overlay::pick_gate(&map, origin, -Vector3::UNIT_Y, 0.3).unwrap());
        let world = Matrix4x4::from_scale(Vector3::new(2., 3., 4.)) * map.world;
        let boxes = faces_in_boxes(&map, [(world, Vector3::new(1., 0., 0.5), Vector3::new(3., 1., 1.))], 0.2);
        assert_eq!(c["kept"], json!(boxes));
        let positions = changed_vertices(&map.ngp);
        map.ngp = modified(&map.ngp);
        for (i, by) in [ColorBy::Flags, ColorBy::Type, ColorBy::Level, ColorBy::Attributes].into_iter().enumerate() {
            let overlay = overlay::build(
                &map,
                OverlayLayers::ALL,
                by,
                Some(&|m| m != 3),
                Some(1),
                Some(&|m| (m == 1).then_some(positions.as_slice())),
            );
            assert_eq!(c["overlays"][i], batches(&overlay));
        }
    }
}

#[test]
fn reader_pairs_parts_and_map_offset_with_both_file_versions() {
    for (map, c) in cases() {
        let game = c["Game"].as_str().unwrap();
        let data = std::fs::read(path(&format!("nav_ngp/{game}.ngp"))).unwrap();
        let read_file = |name: &str| {
            Ok(if name == ngp_path(&map.map_id) {
                Some(data.clone())
            } else if name == msb_path(&map.map_id) {
                Some(vec![2, 7])
            } else {
                None
            })
        };
        let loaded = read(&map.map_id, map.profile, &Default::default(), read_file, |bytes| {
            assert_eq!(bytes, [2, 7]);
            Ok((map.parts.clone(), map.world.translation()))
        })
        .unwrap()
        .unwrap();
        assert_eq!(map, loaded);
        assert!(loaded.vertex_edit(0).is_some());
        assert!(loaded.vertex_edit(99).is_none());
        assert_eq!(steep_faces(&loaded, 10., 0, |m| m == 0).len(), loaded.ngp.meshes[0].faces.len());
        assert!(steep_faces(&loaded, 30., 0, |_| true).is_empty());
    }
}

#[test]
fn limits_groups_and_invalid_indices_are_checked() {
    assert_eq!(new_group_bit(&[[0; 4], group_of(97)], &[], &[]), Some((97, true)));
    assert_eq!(new_group_bit(&[], &[group_of(1)], &[group_of(2)]), Some((3, false)));
    assert_eq!(new_group_bit(&[], &[[u32::MAX; 4]], &[]), None);
    assert_eq!(flags::weight_types_admitted(0).count(), 0);
    assert_eq!(flags::weight_types_admitted(7).count(), 8);
    let mut data = map("DS2S");
    data.ngp.gates[0].edge_count = i32::MAX;
    data.ngp.gates[1].side_a_edge_start = -32768;
    data.ngp.gates[2].link_count = -1;
    assert!(!validate(&data).is_empty());
    assert!(with_mesh_removed(&data.ngp, usize::MAX).is_err());
    data.ngp.meshes[0].faces[0].v1 = -1;
    assert!(rebuild(&data.ngp, &[0], false).is_err());
    assert!(with_vertices(&data.ngp, [(0, &[Vector3::splat(f32::NAN)][..])]).is_err());
}

#[test]
fn stale_vertex_counts_and_nonmanifold_sides_never_replace_topology() {
    let ngp = map("DS2S").ngp;
    let before = hash_file(&ngp);
    let mut points = ngp.meshes[0].vertices.clone();
    points.push(Vector3::ZERO);
    assert!(with_vertices(&ngp, [(0, points.as_slice())]).is_err());
    points.truncate(points.len() - 2);
    assert!(with_vertices(&ngp, [(0, points.as_slice())]).is_err());
    assert!(rebuild(&ngp, &[ngp.meshes.len()], false).is_err());
    let mut mesh = ngp.meshes[0].clone();
    let edges = mesh.edges.clone();
    mesh.faces.push(mesh.faces[0].clone());
    assert!(build_edges(&mut mesh).is_err());
    assert_eq!(mesh.edges, edges);
    mesh.faces.pop();
    mesh.faces[0].v1 = mesh.faces[0].v2;
    assert!(build_edges(&mut mesh).is_err());
    assert_eq!(mesh.edges, edges);
    assert_eq!(hash_file(&ngp), before);
}
