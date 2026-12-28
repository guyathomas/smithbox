//! Whole-set regeneration. Check reachability order as well as the resulting NVA, NVCs, HKX and model reports.

mod common;
use common::*;
use sb_io::Vector3;
use sb_navmesh::nav_generate::regenerate::*;
use sb_navmesh::nav_model::{edit, entry_to_map, gates, EditError, NavFaceShape, NavigationMap};
use sb_navmesh::nav_rules::user_edges::{self, MeshState, UserLink};
use serde_json::{json, Value};
use std::sync::Arc;

fn input(map: &mut NavigationMap, name: &str, mode: usize) -> Input {
    let mut input = Input {
        keep_models: mode == 0,
        keep_face_data: mode == 0,
        seed_from_current: mode == 0,
        reach_over_links: mode == 2,
        snap_borders: mode == 0,
        ..Default::default()
    };
    let first = map.navmeshes()[0].model_id;
    let v = Vector3::new;
    if name == "er" {
        let entry = map.navmeshes().iter().find(|e| map.file_of(e).is_some_and(|file| file.face_count() >= 4)).unwrap();
        let offset = entry.position;
        let file = map.file_name_of(entry);
        let file = map.files.get_mut(&file).unwrap();
        let mut state = MeshState::read(&file.document).unwrap();
        for end in [v(17., 1.5, 4.), v(5., 0., 3.), v(3.6, 0., 4.), v(999., 1., 3.)] {
            let link = UserLink {
                from_face: 0,
                from_point: v(3.4, 0., 4.) - offset,
                to_face: 1,
                to_point: end - offset,
                bidirectional: end.x < 6.,
                edge_data: 0x312,
                clearance: 90,
            };
            user_edges::add(&mut state, &link).unwrap();
        }
        let mut doc = edit::reload(&file.document).unwrap();
        state.write(&mut doc).unwrap();
        file.document = Arc::new(doc);
        file.mesh = Some(state.mesh);
    }
    if mode == 2 {
        input.n = input.n.with_shape(NavFaceShape::Triangles);
        input.n.triangle_edge = 4.
    }
    if mode != 3 {
        input.seeds.push(v(3., 0.3, 3.))
    }
    if mode == 0 {
        input.seeds.push(v(16., 2., 3.))
    }
    for x in 0..22 {
        if matches!(x, 12 | 13) {
            continue;
        }
        for z in 0..11 {
            let v = |a: i32, b: i32| v(a as f32, if x >= 14 { 1.5 } else { b as f32 * 0.03125 }, b as f32);
            let source = match x {
                0..=3 => first,
                4 | 5 => -1,
                6..=13 => first + 10,
                _ => first + 230,
            };
            let material = match z {
                0..=2 => 107,
                3..=5 => 343,
                6 | 7 => 46,
                _ => 0,
            };
            input.add(
                &[v(x, z), v(x, z + 1), v(x + 1, z + 1), v(x, z), v(x + 1, z + 1), v(x + 1, z)],
                source,
                &[material, material],
            );
        }
    }
    input
}

fn report(s: &SetReport) -> Value {
    json!({
        "Generated":s.generated,"Kept":s.kept,"SeedsPlaced":s.seeds_placed,"Seeds":s.seeds,"Models":s.models,
        "UnderAssetsOnly":s.under_assets_only,"Links":s.links,"LinksAcrossModels":s.links_across_models,
        "LandingFacesMoved":s.landing_faces_moved,"LinksKept":s.links_kept,"LinksGenerated":s.links_generated,
        "LinkErrors":s.link_errors,"LinksNoFace":s.links_no_face,"LinksSameFace":s.links_same_face,
        "LinksPruned":s.links_pruned,"CutEdges":s.cut_edges,"FaceDataKept":s.face_data_kept,
        "FaceDataDerived":s.face_data_derived,"Borders":s.borders,"BorderVertices":s.border_vertices
    })
}

#[test]
fn reachable_faces_model_cuts_links_and_bank_remaps_match_whole_map_edits() {
    let cases: Vec<Value> = serde_json::from_str(&text("nav_generate/regenerate.json")).unwrap();
    for expected in cases {
        let name = expected["name"].as_str().unwrap();
        let mode = expected["mode"].as_u64().unwrap() as usize;
        let mut map = world(name);
        let input = input(&mut map, name, mode);
        let before = hash_file(&map.nva);
        let prepared = match prepare(&map, &input) {
            Ok(p) => p,
            Err(EditError::Refused(reason)) => {
                assert_eq!(expected["Error"], reason);
                continue;
            }
            Err(e) => panic!("{name} {mode}: {e:?}"),
        };
        assert!(prepared.matches(&map));
        for (i, (&set, s)) in prepared.sets().iter().enumerate() {
            assert_eq!(expected["Sets"][i]["Set"], format!("{set:?}"));
            assert_eq!(expected["Sets"][i]["Report"], report(s), "{name} {mode} {set:?}");
            let kept = prepared.whole()[&set].kept.iter().fold(Hash::new(), |h, &v| h.bytes(&(v as i32).to_le_bytes()));
            assert_eq!(expected["Sets"][i]["Kept"], kept.to_string(), "{name} {mode} {set:?}");
        }
        let mut r = apply(prepared, None).unwrap();
        // C# applies each original transform twice. Compare its exact NVA on a copy with those transforms restored.
        // The map-space result itself is checked against settled C# maps in nav_generate_scripts.
        let mut originals = map.navmeshes().iter().peekable();
        let entries = &mut r.map.nva.navmeshes.as_mut().unwrap().entries;
        for entry in entries {
            let set = sb_navmesh::nav_model::set_of(entry, map.profile);
            let prior = originals.next_if(|old| old.name_id == entry.name_id && old.model_id == entry.model_id);
            if let Some(old) = prior.or_else(|| map.entries_of(set).next().map(|(_, e)| e)) {
                if entry.face_count > 0 && !r.skipped.contains(&entry.model_id) {
                    assert_eq!(
                        (entry.position, entry.rotation, entry.scale),
                        (Vector3::ZERO, Vector3::ZERO, Vector3::ONE)
                    );
                }
                (entry.position, entry.rotation, entry.scale) = (old.position, old.rotation, old.scale);
            }
            entry.gate_nodes.clear();
        }
        let owners: Vec<_> =
            r.map.navmeshes().iter().enumerate().filter_map(|(i, e)| (e.face_count > 0).then_some(i)).collect();
        r.gates = gates::rebuild(&mut r.map, &owners, &|_, e| entry_to_map(e), gates::DEFAULT_RUN_JOIN).unwrap().added;
        (r.node_bank_faces_kept, r.node_bank_faces_dropped) =
            NodeBankPlacements::capture(&map).unwrap().remap(&mut r.map, input.current_face_height).unwrap();
        let mut changed: Vec<_> = r.changes.nvcs_changed.iter().map(|&i| r.map.nvcs[i].name.clone()).collect();
        changed.sort();
        let actual = json!({
            "Replaced":r.replaced,"Added":r.added,"Removed":r.removed,"Skipped":r.skipped,"Connections":r.connections,
            "Gates":r.gates,"NodeBankFacesKept":r.node_bank_faces_kept,"NodeBankFacesDropped":r.node_bank_faces_dropped,
            "CrossMapConnections":r.cross_map_connections,"NeighboursNotLoaded":r.neighbours_not_loaded,
            "Files":r.files.iter().map(|f|json!({"Name":f.name,"After":f.after.as_deref().map(document_hash)})).collect::<Vec<_>>(),
            "Nva":hash_file(&r.map.nva),"Nvc":r.map.nvcs.iter().map(|f|hash_file(&f.nvc)).collect::<Vec<_>>(),
            "Changed":changed
        });
        for (key, value) in actual.as_object().unwrap() {
            assert_eq!(expected[key], *value, "{name} {mode} {key}");
        }
        assert_eq!(hash_file(&map.nva), before);
    }
}

#[test]
fn stale_preview_and_mismatched_sources_cannot_write() {
    let mut map = world("er");
    let mut input = input(&mut map, "er", 1);
    let prepared = prepare(&map, &input).unwrap();
    let mut changed = map.clone();
    changed.name_base.push_str("_unused");
    assert!(!prepared.matches(&changed));
    changed = map.clone();
    changed.profile = &sb_navmesh::nav_model::profile::NR;
    assert!(!prepared.matches(&changed));
    changed = map.clone();
    changed.files.swap_indices(0, 1);
    assert!(!prepared.matches(&changed));
    changed = map.clone();
    changed.files[0].name.push('x');
    assert!(!prepared.matches(&changed));
    changed = map.clone();
    changed.files[0].binder_id = Some(i32::MAX);
    assert!(!prepared.matches(&changed));
    map.nva.navmeshes.as_mut().unwrap().entries[0].face_count += 1;
    assert!(!prepared.matches(&map));
    input.sources.pop();
    assert!(matches!(prepare(&map, &input), Err(EditError::Refused("MAP_Navigation_Regenerate_Error_Input"))));
}
