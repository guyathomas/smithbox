//! Geometry and order of proposals, atomic undo, incomplete NVA pairs, and a new cross-map NVC.
mod common;

use common::*;
use sb_containers::{write_file, DcxType};
use sb_io::Vector3;
use sb_navmesh::nav_model::{edit::ConnectionState, NavigationMap, NavmeshSet};
use sb_navmesh::nav_stitch::*;
use serde_json::Value;

#[test]
fn fits_plans_and_written_nv_as_match_the_navigation_tool() {
    let cases: Vec<Value> = serde_json::from_str(&text("nav_stitch/plans.json")).unwrap();
    let mut current = String::new();
    let mut pristine = None;
    for item in cases {
        let name = item["Name"].as_str().unwrap();
        if current != name {
            current = name.to_owned();
            pristine = Some(world(name));
        }
        let mut map = pristine.as_ref().unwrap().clone();
        let set = if item["Set"] == "N" { NavmeshSet::N } else { NavmeshSet::O };
        let parameters =
            Parameters { max_separation: 0.55, max_step_height: 1.25, min_overlap: 0.1, min_alignment: 0.8 };
        let meshes = meshes(&map, set, Vector3::ZERO);
        let fits = find_with_fit(&meshes, &parameters, |_, _| true).unwrap();
        let samples = fits
            .iter()
            .map(|(_, f)| Vector3::new(f.alignment, f.separation, f.step))
            .chain(fits.iter().map(|(pair, f)| Vector3::new(f.overlap, pair.face_a as f32, pair.edge_a as f32)));
        assert_eq!(item["Fits"], points(samples), "{name} {set:?}");
        let first = meshes[0].name_id;
        let index = map.find_navmesh(first).unwrap();
        let mode = item["Mode"].as_u64().unwrap();
        if mode == 1 || mode == 3 {
            map.nva.navmeshes.as_mut().unwrap().entries[index].position += Vector3::new(1., 13., -2.);
        }
        let list = &mut map.nva.connectors.as_mut().unwrap().entries;
        if mode == 2 {
            list.clear()
        }
        if mode == 3 && !list.is_empty() {
            if let Some(c) = list.last_mut().unwrap().nav_mesh_connections.first_mut() {
                c.edge_index = -1
            }
            list.remove(0);
        }
        let before = map.nva.clone();
        let save = ConnectionState::new(&map);
        let options = PlanOptions {
            parameters,
            only_name_id: (mode == 1).then_some(first),
            open_edges_only: mode != 2,
            create_nvcs: false,
        };
        let plan = plan(&map, set, |_| None, &options).unwrap();
        assert_eq!(item["Checked"], plan.checked, "{name} {set:?} {mode}");
        assert_eq!(item["MissingReverse"], plan.missing_reverse);
        let gaps = plan.broken.iter().map(|(s, d)| Vector3::new(*d, s.pair.edge_a as f32, s.pair.edge_b as f32));
        assert_eq!(item["Broken"], points(gaps), "{name} {set:?} {mode}");
        let result = apply(&mut map, &plan, true, true);
        assert_eq!(item["Dropped"], result.dropped);
        assert_eq!(item["Changed"], result.changed);
        assert_eq!(item["NvaChanged"], result.is_nva_changed);
        assert_eq!(item["State"], Hash::of(&write_file(&map.nva, DcxType::None).unwrap()), "{name} {set:?} {mode}");
        save.restore(&mut map);
        assert_eq!(before, map.nva);
    }
}

#[test]
fn adjoining_loaded_tiles_make_one_nvc_in_packed_order() {
    let mut a = world("er_tile");
    let mut b = a.clone();
    b.map_id = "m60_45_36_10".to_owned();
    a.nvcs.clear();
    b.nvcs.clear();
    for n in &mut b.nva.navmeshes.as_mut().unwrap().entries {
        n.position.x -= 256.;
    }
    let options = PlanOptions {
        create_nvcs: true,
        open_edges_only: false,
        parameters: Parameters {
            max_separation: 0.55,
            max_step_height: 1.25,
            min_alignment: 0.8,
            ..Default::default()
        },
        ..Default::default()
    };
    let check = |map: &NavigationMap, other: &NavigationMap| {
        plan(map, NavmeshSet::N, |id| (id == other.map_id).then_some(other), &options).unwrap()
    };
    let forward = check(&a, &b);
    let reverse = check(&b, &a);
    let name = nvc_name(&a.map_id, &b.map_id);
    assert_eq!(forward.new_nvcs, std::slice::from_ref(&name));
    assert_eq!(reverse.new_nvcs, forward.new_nvcs);
    assert!(forward.added_cross_map() > 0);
    let mut without = a.clone();
    let result = apply(&mut without, &forward, true, true);
    assert!(result.nvcs_changed.is_empty());
    assert_eq!(result.changed, forward.added_in_map());
    a.nvcs.push(new_nvc(&name, &a, &b));
    let result = apply(&mut a, &forward, true, true);
    assert!(result.nvcs_changed.contains(&0));
    let stored = stored(&a);
    assert_eq!(stored.iter().filter(|s| s.nvc == Some(0)).count(), forward.added_cross_map());
    assert!(stored.iter().all(|s| s.nvc.is_none() || (s.pair.map_a == a.map_id && s.pair.map_b == b.map_id)));
    assert_eq!(check(&a, &b).added_cross_map(), 0);
}

#[test]
fn tile_edges_scales_and_degenerate_segments() {
    assert_eq!(grid_neighbours("m60_00_99_10"), ["m60_00_98_10", "m60_01_98_10", "m60_01_99_10"]);
    assert!(grid_neighbours("m13_00_00_00").is_empty());
    assert_eq!(tile_offset("m60_44_36_00", "m60_22_18_01"), Some(Vector3::new(128., 0., 128.)));
    assert_eq!(tile_offset("m60_44_36_00", "m60_11_09_02"), Some(Vector3::new(384., 0., 384.)));
    assert_eq!(tile_offset("m60_44_36_10", "m61_44_36_00"), None);
    let (o, x, y) = (Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y);
    assert_eq!(segment_distance(o, o, x, x), 1.);
    assert_eq!(segment_distance(o, x, y, y), 1.);
    assert_eq!(segment_distance(o, x, y, -y), 0.);
    assert!(Parameters::default().accepts(&fit(o, x, x, o)));
    assert!(!Parameters::default().accepts(&fit(o, x, o, x)));
    assert!(!Parameters::default().accepts(&fit(o, y, y, o)));
}
