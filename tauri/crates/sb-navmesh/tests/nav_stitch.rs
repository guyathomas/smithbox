//! Compares joining navmeshes with the Navigation tool's (tauri/parity, MaptoolsNavRules.cs).

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use common::*;
use sb_containers::{write_file, DcxType};
use sb_io::Vector3;
use sb_navmesh::nav_model::NavigationMap;
use sb_navmesh::nav_stitch::plan::{self, StitchRequest};
use sb_navmesh::nav_stitch::StitchParameters;
use serde_json::{json, Value};

fn strings(value: &Value) -> Vec<&str> {
    value.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect()
}

fn state(map: &NavigationMap) -> String {
    let hash = Hash::new().bytes(&write_file(&map.nva, DcxType::None).unwrap());
    let nvcs = map.nvcs.iter();
    nvcs.fold(hash, |hash, nvc| hash.bytes(nvc.name.as_bytes()).bytes(&write_file(&nvc.nvc, DcxType::None).unwrap()))
        .to_string()
}

/// The map as one next to it, whose navmeshes begin where the map's end.
fn other(world: &str, id: &str) -> NavigationMap {
    let mut map = read_world(world);
    let offset = plan::tile_offset(&map.map_id, id).unwrap_or_default();
    let side = if offset.z != 0.0 && offset.x == 0.0 {
        Vector3::new(0.0, 0.0, 24.0 * offset.z.signum())
    } else {
        Vector3::new(if offset.x < 0.0 { -24.0 } else { 24.0 }, 0.0, 0.0)
    };
    for entry in &mut map.nva.navmeshes.as_mut().unwrap().entries {
        entry.position += side - offset;
    }
    map.nva.entries11.iter_mut().flat_map(|section| section.entries.first_mut()).for_each(|entry| entry.unk00 += 7);
    let files = map.files.into_iter().map(|(name, file)| (format!("{}{}{}", &name[..1], &id[1..], &name[12..]), file));
    NavigationMap::new(id, map.nva, files.collect(), Vec::new(), map.profile)
}

fn check(world: &str) {
    let lines = lines(&format!("nav_stitch/{world}.jsonl"));
    let ids = strings(&lines[0]["Ids"]);
    let pairs = || ids.iter().flat_map(|a| ids.iter().map(move |b| (*a, *b)));
    let offsets = pairs().map(|(a, b)| plan::tile_offset(a, b).map_or(json!([]), |at| json!([at.x, at.y, at.z])));
    let expected = lines[0]["Offsets"].as_array().unwrap();
    assert!(offsets.zip(expected).all(|(a, b)| a
        .as_array()
        .unwrap()
        .iter()
        .zip(b.as_array().unwrap())
        .all(|(a, b)| a.as_f64() == b.as_f64())));
    assert_eq!(json!(ids.iter().map(|id| plan::grid_neighbours(id)).collect::<Vec<_>>()), lines[0]["Neighbours"]);
    assert_eq!(json!(pairs().map(|(a, b)| plan::nvc_name(a, b)).collect::<Vec<_>>()), lines[0]["Names"]);

    let mut map = read_world(world);
    let mut others = BTreeMap::new();
    for (i, line) in lines.iter().enumerate().skip(1) {
        if line["Op"] == "Reset" {
            map = read_world(world);
            assert_eq!(json!(state(&map)), line["State"]);
            continue;
        }
        line["Changes"].as_array().unwrap().iter().for_each(|change| spoil(&mut map, change));
        let known = strings(&line["Known"]);
        for id in &known {
            others.entry((*id).to_owned()).or_insert_with(|| other(world, id));
        }
        let request = StitchRequest {
            set: set(&line["Set"]),
            parameters: StitchParameters {
                max_separation: number(&line["MaxSeparation"]),
                max_step_height: number(&line["MaxStepHeight"]),
                min_overlap: number(&line["MinOverlap"]),
                min_alignment: number(&line["MinAlignment"]),
            },
            only: line["Only"].as_i64().map(|only| only as i32),
            is_open_edges_only: line["Open"] == true,
            creates_nvcs: line["Creates"] == true,
        };
        let plan = plan::plan(&map, &|id| others.get(id).filter(|_| known.contains(&id)), &request).unwrap();

        let mut broken = String::new();
        for (b, gap) in &plan.broken {
            let c = &b.connection;
            writeln!(
                broken,
                "{} {} {} {} {} {} {} {} {} {}",
                b.nvc.map_or(-1, |nvc| nvc as i32),
                b.map_a,
                b.main_name_id,
                b.map_b,
                b.target_name_id,
                c.face_index,
                c.edge_index,
                c.opposite_face_index,
                c.opposite_edge_index,
                gap.to_bits() as i32
            )
            .unwrap();
        }
        let mut added = String::new();
        for [a, b] in &plan.added {
            let end = |end: &sb_navmesh::nav_stitch::StitchEnd<String>| {
                format!("{} {} {} {}", end.map, end.name_id, end.face, end.edge)
            };
            writeln!(added, "{} {}", end(a), end(b)).unwrap();
        }
        let [in_map, across] = plan.added_counts();
        let actual = json!({
            "Checked": plan.checked, "Broken": plan.broken.len(), "BrokenHash": Hash::of(broken.as_bytes()),
            "Added": plan.added.len(), "AddedHash": Hash::of(added.as_bytes()), "AddedInMap": in_map,
            "AddedCrossMap": across, "MissingReverse": plan.missing_reverse, "Neighbours": plan.neighbours,
            "NewNvcs": plan.new_nvcs, "IsEmpty": plan.is_empty(),
        });
        assert_eq!(actual, line["Plan"], "{world} {i}: {line}\n{broken}\n{added}");

        for name in &plan.new_nvcs {
            let id = others.keys().find(|id| plan::nvc_name(&map.map_id, id) == *name).unwrap();
            let file = plan::new_nvc(name, &map, &others[id]);
            map.nvcs.push(file);
        }
        let result = plan::apply(&mut map, &plan, line["Removes"] == true, line["Adds"] == true);
        let result = json!({
            "Dropped": result.dropped, "Changed": result.changed, "Nva": result.is_nva_changed, "Nvcs": result.nvcs_changed,
        });
        assert_eq!(result, line["Result"], "{world} {i}: {line}");
        assert_eq!(json!(state(&map)), line["State"], "{world} {i}: {line}");
    }
}

macro_rules! worlds {
    ($($world:ident),*) => { $(#[test] fn $world() { check(stringify!($world)) })* };
}
worlds!(er, er_tile, nr, db_nt, ac6, ds3, bb, sdt);
